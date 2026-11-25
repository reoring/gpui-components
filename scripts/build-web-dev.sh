#!/usr/bin/env bash
# Build the browser viewer from the current tree into its own site directory, out/web-<name>, so
# several people or agents can each reload their own build while sharing one worktree.
# It rebuilds only the wasm module; icons and card thumbnails are the ones of the full site
# (out/web, built by scripts/build-web.sh), linked, not regenerated.
#
#   scripts/build-web-dev.sh <name>      # then open <server>/web-<name>/
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
root=$PWD
name=${1:?usage: scripts/build-web-dev.sh <name>}
[[ "$name" =~ ^[a-z0-9][a-z0-9-]*$ ]] || { printf 'name must be lower-case letters, digits and dashes\n' >&2; exit 2; }
site="$root/out/web-$name"
full="$root/out/web"
[[ -d "$full/assets/icons" ]] || { printf 'Build the full site first: scripts/build-web.sh\n' >&2; exit 1; }
# Assemble beside the live directory, then swap, so a reload never sees half a module.
staging="$site.staging.$$"
rm -rf -- "$staging"
mkdir -p "$staging/pkg"
trap 'rm -rf -- "$staging"' EXIT
if [[ "${GPC_WEB_BUILD:-local}" == remote ]]; then
    # Build and bind on the Mac build host (scripts/remote.sh): no VM lock, about 5 s warm.
    "$root/scripts/remote.sh" web crates/gc-viewer-web/Cargo.toml gc_viewer_web "$staging/pkg"
else
    bindgen=$(command -v wasm-bindgen || echo "$HOME/.cargo/bin/wasm-bindgen")
    [[ -x "$bindgen" ]] || { printf 'Missing wasm-bindgen (cargo install wasm-bindgen-cli)\n' >&2; exit 1; }
    "$root/scripts/cargo.sh" build -p gc-viewer-web --target wasm32-unknown-unknown --release
    "$bindgen" --target web --no-typescript --out-dir "$staging/pkg" \
        "$root/target/wasm32-unknown-unknown/release/gc_viewer_web.wasm"
fi
cp crates/gc-viewer-web/www/index.html "$staging/index.html"
ln -s "$full/assets" "$staging/assets"
rm -rf -- "$site.old"
[[ ! -e "$site" ]] || mv -- "$site" "$site.old"
mv -- "$staging" "$site"
rm -rf -- "$site.old"
printf 'Built %s (wasm %s bytes)\n' "$site" "$(stat -c %s "$site/pkg/gc_viewer_web_bg.wasm")"
