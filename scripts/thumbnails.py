import collections, json, sys
from concurrent.futures import ThreadPoolExecutor
from multiprocessing import Pool
import subprocess
import tempfile
from pathlib import Path
from PIL import Image, ImageChops, ImageDraw

RENDER_SCALE = 2  # gpc-render's pixels per logical pixel
TEMPLATE_BOX, COMPONENT_BOX, COMPONENT_MAX = (448, 280), (340, 200), 0.75
MARGIN = {"template": 4 * RENDER_SCALE, "component": 8 * RENDER_SCALE}  # kept around content
CUT = 12  # channel difference from the stage colour that still counts as stage
renders, out = Path(sys.argv[1]), Path(sys.argv[2])



def edge_colours(image):
    w, h = image.size
    strips = [(0, 0, w, 1), (0, h - 1, w, h), (0, 0, 1, h), (w - 1, 0, w, h)]
    return {colour for box in strips for _, colour in image.crop(box).getcolors(2 * (w + h))}


def stage_colour(pack, mode, first):
    """The colour of a plain showcase stage: the most common uniform edge among components."""
    counts = collections.Counter()
    for item in first:
        if item["subject"] == "component":
            image = Image.open(renders / pack / f"{item['id']}-{mode}.png").convert("RGBA")
            edges = edge_colours(image)
            if len(edges) == 1:
                counts.update(edges)
    return counts.most_common(1)[0][0] if counts else None


def reduce(job):
    item, pack, mode, stage = job
    image = Image.open(renders / pack / f"{item['id']}-{mode}.png").convert("RGBA")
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
    destination = out / pack / f"{item['id']}-{mode}.png"
    with tempfile.NamedTemporaryFile(dir=destination.parent, delete=False) as temp:
        palette.save(temp, format="PNG", optimize=True)
    Path(temp.name).replace(destination)


def native(renderer, pack, mode, *covers):
    global renders
    first = [dict(zip(("subject", "id"), cover.split(":", 1))) for cover in covers]
    (out / pack).mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as directory:
        renders = Path(directory)
        (renders / pack).mkdir()

        def render(item):
            path = renders / pack / f"{item['id']}-{mode}.png"
            subprocess.run([renderer, item["id"], "--pack", pack, "--theme", mode, "--out", path],
                           check=True, stdout=subprocess.DEVNULL)

        with ThreadPoolExecutor(max_workers=4) as pool:
            list(pool.map(render, first))
            stage = stage_colour(pack, mode, first)
            list(pool.map(reduce, ((item, pack, mode, stage) for item in first)))


if __name__ == "__main__":
    if len(sys.argv) > 3:
        native(sys.argv[1], *sys.argv[3:])
    else:
        first = json.loads((renders / "first.json").read_text())
        packs = (renders / "themes.txt").read_text().split()
        variants = [(pack, mode) for pack in packs for mode in ("light", "dark")]
        for pack in packs:
            (out / pack).mkdir()
        with Pool() as pool:
            stages = dict(zip(variants, pool.starmap(stage_colour, [(p, m, first) for p, m in variants])))
            pool.map(reduce, [(item, *variant, stages[variant]) for variant in variants for item in first])
