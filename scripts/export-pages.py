"""Refresh the GitHub Pages gallery after scripts/build-web.sh has built the viewer."""
import json
import shutil
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SITE = ROOT / 'docs/site'
THUMBS = ROOT / 'out/web/assets/thumbs'


def query(*args):
    return json.loads(subprocess.check_output([ROOT / 'target/debug/gpc', *args, '--json']))['data']


def preview(pack, showcase):
    prefix = f'{pack}/{showcase}'
    for mode in ('light', 'dark'):
        image = f'{prefix}-{mode}.png'
        destination = SITE / 'previews' / image
        destination.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(THUMBS / image, destination)
    return prefix


def source(crate, module):
    path = f'crates/{crate}/{module.replace("-", "_")}.rs'
    if not (ROOT / path).is_file():
        raise FileNotFoundError(path)
    return path


# Use the same first showcase per subject as the native viewer.
components = {}
for show in query('render', '--list')['showcases']:
    name = show['subject'].get('component')
    if name and name not in components:
        key = show['id']
        components[name] = dict(title=name, kind='component', summary=show['title'],
                                preview=preview('slate', key), command=f'gpc render {key} --pack slate',
                                source=source('gc-gallery/src/showcases', key))

featured = ['dashboard-page', 'settings-page', 'data-table-page', 'app-shell',
            'command-palette', 'kanban-board', 'sign-in-page']
templates = query('template')['templates']
for item in templates:
    key = item['id']
    pack = {'settings-page': 'quartz', 'command-palette': 'amethyst', 'sign-in-page': 'sorbet'}.get(key, 'slate')
    item.update(preview=preview(pack, key), source=source('gc-templates/src', key),
                command=f'gpc template {key} --out src/')
templates.sort(key=lambda t: (featured.index(t['id']) if t['id'] in featured else len(featured), t['title']))

themes = query('theme')['themes']
for item in themes:
    key = item['id']
    item.update(kind='theme', preview=preview(key, 'dashboard-page'),
                source=f'crates/gc-themes/themes/{key}.json', command=f'gpc theme {key} --out themes/')

fonts = ROOT / 'crates/gc-themes/fonts'
for file in ('geist-400.ttf', 'geist-500.ttf', 'geist-600.ttf', 'geist-700.ttf', 'LICENSE-GEIST'):
    shutil.copyfile(fonts / file, SITE / file)

gallery = dict(templates=templates, components=list(components.values()), themes=themes)
(SITE / 'gallery.json').write_text(json.dumps(gallery, ensure_ascii=False, indent=2) + '\n')
