#!/usr/bin/env bash
# Prove that every copied template builds on its own, without any workspace crate dependency and
# without its siblings: each id becomes its own library crate whose only module is the file `gpc`
# writes, so a `crate::`/`super::` reference to another template or a missing import fails that
# crate alone. All crates share one standalone workspace, the root `target/` and a lockfile pruned
# from the root `Cargo.lock`, so the Kit and its dependencies compile at most once (DESIGN_SYSTEM
# §3). Output and build receipts stay in the git-ignored out/template-check directory.
#
# On the VM (the serialize-vm-tests wrapper is installed) builds go through scripts/cargo.sh, which
# adds `--locked` and the shared-slot guard. Without the wrapper (the Mac) Cargo runs directly with
# `--locked`; set GPC_CARGO_TOOLCHAIN=1.100.0 to match the VM's toolchain fingerprints.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
root=$PWD
scratch="$root/out/template-check"
runner="${CODEX_HOME:-$HOME/.codex}/skills/serialize-vm-tests/scripts/serialize-vm-tests"
export CARGO_TARGET_DIR="$root/target"
# RUSTC_BOOTSTRAP is part of the dependency fingerprints; never inherit a wasm build's value.
unset RUSTC_BOOTSTRAP

command -v cargo >/dev/null
command -v jq >/dev/null
command -v perl >/dev/null

toolchain=()
[[ -z "${GPC_CARGO_TOOLCHAIN:-}" ]] || toolchain=("+$GPC_CARGO_TOOLCHAIN")
if [[ -x "$runner" ]]; then
    host=vm
    build() { "$root/scripts/cargo.sh" ${toolchain[@]+"${toolchain[@]}"} build "$@"; }
else
    host=local
    build() { cargo ${toolchain[@]+"${toolchain[@]}"} build --locked "$@"; }
fi
now() { perl -MTime::HiRes=time -e 'printf "%.3f", time'; }
printf 'Template check: %s host\n' "$host"

build -p gc-cli
gpc="$root/target/debug/gpc"

kit_pin=$(awk '/^gpui-kit = / { print; count++ } END { if (count != 1) exit 1 }' Cargo.toml)
# The same GPUI patch as the root workspace, with paths made absolute, so the standalone crates
# resolve and reuse the artifacts the workspace already built.
patches=$(awk -v root="$root" '
    /^\[/ { inside = ($0 == "[patch.crates-io]"); next }
    inside && /^[[:space:]]*[^#[:space:]]/ { gsub(/path = "/, "path = \"" root "/"); print }
' Cargo.toml)

rm -rf -- "$scratch/crates" "$scratch/src"
mkdir -p "$scratch/crates"
cat > "$scratch/Cargo.toml" <<EOF
[workspace]
resolver = "3"
members = ["crates/*"]

[workspace.dependencies]
$kit_pin

[patch.crates-io]
$patches
EOF

"$gpc" template --json > "$scratch/templates.json"
jq -er '.data.templates | if length > 0 then .[].id else error("No templates registered") end' \
    "$scratch/templates.json" > "$scratch/ids.txt"
packages=()
while IFS= read -r id; do
    crate="$scratch/crates/$id"
    mkdir -p "$crate/src"
    "$gpc" template "$id" --out "$crate/src" --json > "$scratch/written.json"
    module=$(jq -er '.data.module' "$scratch/written.json")
    printf 'pub mod %s;\n' "$module" > "$crate/src/lib.rs"
    cat > "$crate/Cargo.toml" <<EOF
[package]
name = "template-$id"
version = "0.0.0"
edition = "2024"
publish = false

[dependencies]
gpui-kit.workspace = true
EOF
    packages+=(-p "template-$id")
done < "$scratch/ids.txt"
count=$((${#packages[@]} / 2))

# A lockfile the locked build accepts: the root lock pruned to this workspace's graph. Pruning
# keeps every locked version; the comparison proves no package was added or moved.
cp Cargo.lock "$scratch/Cargo.lock"
cargo ${toolchain[@]+"${toolchain[@]}"} metadata --offline --format-version 1 \
    --manifest-path "$scratch/Cargo.toml" > /dev/null
locked() {
    awk '/^\[\[package\]\]/ { name = ""; version = "" }
        /^name = / { name = $3 } /^version = / { version = $3; print name, version }' "$1" | sort -u
}
drift=$(comm -23 <(locked "$scratch/Cargo.lock" | grep -v '^"template-') <(locked Cargo.lock))
if [[ -n "$drift" ]]; then
    printf 'Standalone lock differs from Cargo.lock:\n%s\n' "$drift" >&2
    exit 1
fi

before_kib=$(du -sk "$CARGO_TARGET_DIR" | cut -f1)
start=$(now)
status=0
build --offline --manifest-path "$scratch/Cargo.toml" "${packages[@]}" \
    2>&1 | tee "$scratch/build.log" || status=$?
end=$(now)
after_kib=$(du -sk "$CARGO_TARGET_DIR" | cut -f1)
compiled=$(awk '/^[[:space:]]*Compiling / { count++ } END { print count+0 }' "$scratch/build.log")
wall=$(awk -v start="$start" -v end="$end" 'BEGIN { printf "%.2f", end - start }')
printf 'Template check: %s templates as separate crates; compiled %s crates; wall %ss; target size change %+d KiB\n' \
    "$count" "$compiled" "$wall" "$((after_kib-before_kib))"
if grep -Eq '^[[:space:]]*Compiling gpui-(pre|component|base|kit) ' "$scratch/build.log"; then
    printf 'GPUI artifacts were rebuilt; inspect %s for the rebuilt crates.\n' "$scratch/build.log"
fi
failed=$(grep -Eo 'could not compile `template-[^`]+`' "$scratch/build.log" \
    | sed -E 's/.*`template-([^`]+)`/\1/' | sort -u || true)
if [[ -n "$failed" ]]; then
    printf 'Templates that do not build alone:\n%s\n' "$failed" >&2
fi
exit "$status"
