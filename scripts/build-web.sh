#!/usr/bin/env bash
# Build the browser viewer and assemble a complete static site in the git-ignored out/web:
# index.html, pkg/ (wasm-bindgen output and the embedded fonts' licence) and assets/icons/ (the
# Kit's icons, downloaded on demand, with their Lucide licence).
# Serve out/ or out/web with any static file server. Rerunning replaces the site.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
root=$PWD
site="$root/out/web"
target=wasm32-unknown-unknown
runner="${CODEX_HOME:-$HOME/.codex}/skills/serialize-vm-tests/scripts/serialize-vm-tests"
export SERIALIZE_VM_TESTS_TARGET=local
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"

command -v cargo >/dev/null
command -v jq >/dev/null
bindgen=$(command -v wasm-bindgen || echo "$HOME/.cargo/bin/wasm-bindgen")
[[ -x "$bindgen" ]] || { printf 'Missing wasm-bindgen (cargo install wasm-bindgen-cli)\n' >&2; exit 1; }
# The CLI must match the wasm-bindgen crate the module was built against.
locked=$(awk '/^name = "wasm-bindgen"$/ { getline; gsub(/version = |"/, ""); print; exit }' Cargo.lock)
installed=$("$bindgen" --version | awk '{ print $2 }')
[[ "$installed" == "$locked" ]] || {
    printf 'wasm-bindgen CLI %s does not match the locked crate %s (cargo install wasm-bindgen-cli --version %s)\n' \
        "$installed" "$locked" "$locked" >&2
    exit 1
}
icons=$(cargo metadata --format-version 1 --locked --filter-platform "$target" |
    jq -er '.packages[] | select(.name == "gpui-kit-assets") | .manifest_path | sub("Cargo.toml$"; "assets/icons")')
[[ -d "$icons" ]] || { printf 'Icon directory not found: %s\n' "$icons" >&2; exit 1; }
lucide_licence="$icons/../../LICENSE-LUCIDE"
[[ -f "$lucide_licence" ]] || { printf 'Lucide licence not found: %s\n' "$lucide_licence" >&2; exit 1; }

# GPUI's web scheduler uses an unstable feature (through wasm_thread), hence RUSTC_BOOTSTRAP.
build=(env RUSTC_BOOTSTRAP=1 cargo build --locked -p gc-viewer-web --target "$target" --release)
start=$(date +%s%N)
# The dependency tree is normally compiled already, so this is a short incremental build.
if [[ -x "$runner" ]]; then
    "$runner" --class short --mem-budget 4096 -- "${build[@]}"
else
    "${build[@]}"
fi
end=$(date +%s%N)
wasm="$CARGO_TARGET_DIR/$target/release/gc_viewer_web.wasm"

# Assemble beside the live site, then swap, so a server never sees half a site.
staging="$root/out/web.staging"
rm -rf -- "$staging"
mkdir -p "$staging/pkg" "$staging/assets"
"$bindgen" --target web --no-typescript --out-dir "$staging/pkg" "$wasm"
cp crates/gc-viewer-web/www/index.html "$staging/index.html"
cp -R "$icons" "$staging/assets/icons"
chmod -R u+w "$staging/assets/icons"
# Both licences require their notice in every copy: the icons beside them, the fonts (inside the
# wasm module) beside pkg/.
cp "$lucide_licence" "$staging/assets/icons/LICENSE-LUCIDE"
cp crates/gc-viewer-web/fonts/LICENSE "$staging/pkg/LICENSE-DEJAVU-FONTS"
rm -rf -- "$site.old"
[[ ! -e "$site" ]] || mv -- "$site" "$site.old"
mv -- "$staging" "$site"
rm -rf -- "$site.old"

size=$(stat -c %s "$site/pkg/gc_viewer_web_bg.wasm")
printf 'Built %s: wasm %s bytes (%.1f MiB), cargo build %.1fs, %s icons\n' \
    "$site" "$size" "$(awk -v s="$size" 'BEGIN { print s / 1048576 }')" \
    "$(awk -v a="$start" -v b="$end" 'BEGIN { print (b - a) / 1e9 }')" \
    "$(find "$site/assets/icons" -name '*.svg' | wc -l)"
