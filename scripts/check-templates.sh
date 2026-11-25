#!/usr/bin/env bash
# Prove that every copied template builds without any workspace crate dependency.
# Output and build receipts stay in the git-ignored out/template-check directory.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
root=$PWD
scratch="$root/out/template-check"
runner="${CODEX_HOME:-$HOME/.codex}/skills/serialize-vm-tests/scripts/serialize-vm-tests"
export SERIALIZE_VM_TESTS_TARGET=local
export CARGO_TARGET_DIR="$root/target"

command -v cargo >/dev/null
command -v jq >/dev/null
[[ -x "$runner" ]] || { printf 'Missing VM lock wrapper: %s\n' "$runner" >&2; exit 1; }
"$runner" -- cargo build -p gc-cli

mkdir -p "$scratch/src"
libc_pin=$(awk '/^libc = / { print; count++ } END { if (count != 1) exit 1 }' crates/gc-showcase/Cargo.toml)
cat > "$scratch/Cargo.toml" <<EOF
[package]
name = "template-check"
version = "0.0.0"
edition = "2024"
publish = false

[workspace]

[dependencies]
gpui-kit = "=0.8.0"
$libc_pin
EOF
cp Cargo.lock "$scratch/Cargo.lock"
gpc="$root/target/debug/gpc"
"$gpc" template --json > "$scratch/templates.json"
jq -er '.data.templates | if length > 0 then .[].id else error("No templates registered") end' \
    "$scratch/templates.json" > "$scratch/ids.txt"
: > "$scratch/src/lib.rs"
while IFS= read -r id; do
    "$gpc" template "$id" --out "$scratch/src" --force --json > "$scratch/written.json"
    module=$(jq -er '.data.module' "$scratch/written.json")
    printf 'pub mod %s;\n' "$module" >> "$scratch/src/lib.rs"
done < "$scratch/ids.txt"

before_kib=$(du -sk "$CARGO_TARGET_DIR" | cut -f1)
start=$(date +%s%N)
status=0
"$runner" -- cargo build --offline --manifest-path "$scratch/Cargo.toml" -p template-check \
    2>&1 | tee "$scratch/build.log" || status=$?
end=$(date +%s%N)
after_kib=$(du -sk "$CARGO_TARGET_DIR" | cut -f1)
compiled=$(awk '/^[[:space:]]*Compiling / { count++ } END { print count+0 }' "$scratch/build.log")
wall=$(awk -v start="$start" -v end="$end" 'BEGIN { printf "%.2f", (end-start)/1000000000 }')
printf 'Template check: compiled %s crates; wall %ss; target size change %+d KiB\n' \
    "$compiled" "$wall" "$((after_kib-before_kib))"
if grep -Eq '^[[:space:]]*Compiling gpui-(pre|component|base|kit)' "$scratch/build.log"; then
    printf 'GPUI artifacts were rebuilt; inspect %s for the rebuilt crates.\n' "$scratch/build.log"
fi
exit "$status"
