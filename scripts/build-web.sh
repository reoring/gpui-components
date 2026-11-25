#!/usr/bin/env bash
# Build the browser viewer and assemble a complete static site in the git-ignored out/web:
# index.html, pkg/ (wasm-bindgen output and the embedded fonts' licences), assets/icons/ (the
# Kit's icons, downloaded on demand, with their Lucide licence) and assets/thumbs/ (the card
# previews: the first showcase of every template and component, rendered off screen by
# gpc-render in both themes and reduced to card size).
# Serve out/ or out/web with any static file server. Rerunning replaces the site.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
root=$PWD
site="$root/out/web"
# Raw renders, kept between runs: a render is redone only when gpc-render is newer than it.
renders="$root/out/web-renders"
target=wasm32-unknown-unknown
target_dir="$root/target"

command -v cargo >/dev/null
command -v jq >/dev/null
python3 -c 'import PIL' 2>/dev/null || { printf 'Missing python3 with Pillow (thumbnail reduction)\n' >&2; exit 1; }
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

# Two invocations: the off-screen host and the browser host must not share one (DESIGN.md §7).
start=$(date +%s%N)
"$root/scripts/cargo.sh" build -p gc-viewer-web --target "$target" --release
end=$(date +%s%N)
wasm="$target_dir/$target/release/gc_viewer_web.wasm"
"$root/scripts/cargo.sh" build -p gpc-render
render="$target_dir/debug/gpc-render"

# The first showcase of every subject, in registry order: what a card shows.
mkdir -p "$renders"
"$render" --list --json |
    jq -e '.data.showcases | to_entries | group_by(.value.subject | tostring) | map(min_by(.key))
        | sort_by(.key) | map({id: .value.id, subject: (.value.subject | keys[0])})' \
        > "$renders/first.json"
thumbs_start=$(date +%s%N)
jq -r '.[].id' "$renders/first.json" | while IFS= read -r id; do
    for theme in light dark; do
        png="$renders/$id-$theme.png"
        [[ -f "$png" && "$png" -nt "$render" ]] || printf '%s %s\n' "$id" "$theme"
    done
done | RENDER="$render" RENDERS="$renders" xargs -r -P "$(( $(nproc) > 8 ? 4 : 2 ))" -n 2 sh -c \
    '"$RENDER" "$0" --theme "$1" --out "$RENDERS/$0-$1.png" > /dev/null 2>&1' || true
# xargs hides which render failed; check every file instead.
jq -r '.[].id' "$renders/first.json" | while IFS= read -r id; do
    for theme in light dark; do
        png="$renders/$id-$theme.png"
        [[ -f "$png" && "$png" -nt "$render" ]] || {
            printf 'gpc-render %s --theme %s failed:\n' "$id" "$theme" >&2
            "$render" "$id" --theme "$theme" --out "$png" >&2
            exit 1
        }
    done
done

# Assemble beside the live site, then swap, so a server never sees half a site.
staging="$root/out/web.staging"
rm -rf -- "$staging"
mkdir -p "$staging/pkg" "$staging/assets/thumbs"
"$bindgen" --target web --no-typescript --out-dir "$staging/pkg" "$wasm"
cp crates/gc-viewer-web/www/index.html "$staging/index.html"
cp -R "$icons" "$staging/assets/icons"
chmod -R u+w "$staging/assets/icons"
# Both licences require their notice in every copy: the icons beside them, the fonts (inside the
# wasm module) beside pkg/.
cp "$lucide_licence" "$staging/assets/icons/LICENSE-LUCIDE"
cp crates/gc-viewer-web/fonts/LICENSE "$staging/pkg/LICENSE-DEJAVU-FONTS"
cp crates/gc-viewer-web/fonts/LICENSE-IBM-PLEX "$staging/pkg/LICENSE-IBM-PLEX-FONTS"

# Card previews, `<showcase-id>-<light|dark>.png`, drawn by gc-viewer at half their pixel size.
# When a render's edges are the plain stage colour it is cut to its content: a template's page
# keeps its own background, a component's stage colour is made transparent from the edges
# inwards so the card's own tile shows around it. A render drawn as a scene (a dialog or sheet
# over a dimmed page) is kept whole. Templates are fitted into TEMPLATE_BOX logical pixels,
# components into COMPONENT_BOX at most COMPONENT_MAX of their real size. Palette PNGs: these are
# flat UI colours.
python3 - "$renders" "$staging/assets/thumbs" <<'PY'
import collections, json, sys
from multiprocessing import Pool
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw

RENDER_SCALE = 2  # gpc-render's pixels per logical pixel
TEMPLATE_BOX, COMPONENT_BOX, COMPONENT_MAX = (448, 280), (340, 200), 0.75
MARGIN = {"template": 4 * RENDER_SCALE, "component": 8 * RENDER_SCALE}  # kept around content
CUT = 12  # channel difference from the stage colour that still counts as stage
renders, out = Path(sys.argv[1]), Path(sys.argv[2])
first = json.loads((renders / "first.json").read_text())


def edge_colours(image):
    w, h = image.size
    strips = [(0, 0, w, 1), (0, h - 1, w, h), (0, 0, 1, h), (w - 1, 0, w, h)]
    return {colour for box in strips for _, colour in image.crop(box).getcolors(2 * (w + h))}


def stage_colour(theme):
    """The colour of a plain showcase stage: the most common uniform edge among components."""
    counts = collections.Counter()
    for item in first:
        if item["subject"] == "component":
            edges = edge_colours(Image.open(renders / f"{item['id']}-{theme}.png").convert("RGBA"))
            if len(edges) == 1:
                counts.update(edges)
    return counts.most_common(1)[0][0]


def reduce(job):
    item, theme, stage = job
    image = Image.open(renders / f"{item['id']}-{theme}.png").convert("RGBA")
    kind = item["subject"]
    plain = edge_colours(image) == {stage}
    if kind == "template":
        box, largest = TEMPLATE_BOX, 1.0
    else:
        box, largest = COMPONENT_BOX, COMPONENT_MAX
    if plain:
        flat = Image.new("RGBA", image.size, stage)
        mask = ImageChops.difference(image, flat).convert("L").point(lambda v: 255 if v > CUT else 0)
        left, top, right, bottom = mask.getbbox() or (0, 0, image.width, image.height)
        margin = MARGIN[kind]
        image = image.crop((
            max(left - margin, 0), max(top - margin, 0),
            min(right + margin, image.width), min(bottom + margin, image.height),
        ))
    logical = (image.width / RENDER_SCALE, image.height / RENDER_SCALE)
    scale = min(largest, box[0] / logical[0], box[1] / logical[1])
    size = (max(round(image.width * scale), 1), max(round(image.height * scale), 1))
    image = image.resize(size, Image.LANCZOS)
    if plain and kind == "component":
        ImageDraw.floodfill(image, (0, 0), (0, 0, 0, 0), thresh=4 * CUT)
    palette = image.quantize(256, method=Image.Quantize.FASTOCTREE, dither=Image.Dither.NONE)
    palette.save(out / f"{item['id']}-{theme}.png", optimize=True)


stages = {theme: stage_colour(theme) for theme in ("light", "dark")}
jobs = [(item, theme, stages[theme]) for theme in stages for item in first]
with Pool() as pool:
    pool.map(reduce, jobs)
PY
thumbs_end=$(date +%s%N)

rm -rf -- "$site.old"
[[ ! -e "$site" ]] || mv -- "$site" "$site.old"
mv -- "$staging" "$site"
rm -rf -- "$site.old"

size=$(stat -c %s "$site/pkg/gc_viewer_web_bg.wasm")
thumbs=$(find "$site/assets/thumbs" -name '*.png' | wc -l)
thumb_bytes=$(du -sb "$site/assets/thumbs" | cut -f1)
printf 'Built %s: wasm %s bytes (%.1f MiB), cargo build %.1fs, %s icons, %s thumbnails %s bytes (%.1f MiB, %.1fs)\n' \
    "$site" "$size" "$(awk -v s="$size" 'BEGIN { print s / 1048576 }')" \
    "$(awk -v a="$start" -v b="$end" 'BEGIN { print (b - a) / 1e9 }')" \
    "$(find "$site/assets/icons" -name '*.svg' | wc -l)" \
    "$thumbs" "$thumb_bytes" "$(awk -v s="$thumb_bytes" 'BEGIN { print s / 1048576 }')" \
    "$(awk -v a="$thumbs_start" -v b="$thumbs_end" 'BEGIN { print (b - a) / 1e9 }')"
