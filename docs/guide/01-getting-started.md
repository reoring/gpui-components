# Getting Started

Build GPUI applications from parts you copy and own: components documented from their source,
single-file templates, and themes, all reachable from one CLI that people and coding agents use
the same way.

> **Status: prototype.** `gpc` and the `gc-*` crate names are working names. Nothing is published:
> you build the tools from this repository. Everything targets GPUI Kit `=0.11.0`.

## Quick start with AI

Paste this into your coding agent, from a checkout of this repository:

```text
Build the CLI with `scripts/cargo.sh build -p gc-cli` and `scripts/cargo.sh build -p gpc-render`, then run `target/debug/gpc manifest --json` to learn every command. Use `gpc search <words>` to find components, templates and themes, `gpc component <Name>` before using a component, and `gpc template <id> --out src/` to copy a template. After changing a showcase, run `gpc render <id>` and open the PNG to see the result.
```

Then give the application a look. Every application has a theme whether or not anyone picks one:

```text
Ask me what look this application should have. Run `gpc theme`, copy the closest one with `gpc theme <id> --out themes/`, and load it the way `gpc theme <id>` prints. Default to `neutral` if I have no preference, and show me a render before moving on.
```

## Build the tools

The workspace builds with stable Rust 1.100.0. Build one package per command; a workspace-wide
build is refused because it would unify features across hosts.

```bash
scripts/cargo.sh build -p gc-cli        # gpc
scripts/cargo.sh build -p gpc-render    # gpc render: draws without a display
scripts/cargo.sh build -p gc-viewer     # gpc viewer: the library as a native window
export PATH="$PWD/target/debug:$PATH"
```

`scripts/cargo.sh` is the entry point on the shared build VM; `docs/BUILD.md` in the repository
explains what it does and how to build on the Mac build host instead.

| Executable | What it is |
|---|---|
| `gpc` | The CLI. It has no GPUI dependency, so it starts instantly. |
| `gpc-render` | Draws a showcase into a PNG off screen. `gpc render …` runs it. |
| `gpc-viewer` | The library site as a native window. `gpc viewer` runs it. |
| `gpc-gallery` | Opens one showcase in a window. `gpc gallery <id>` runs it. |
| `gpc-snapshot` | Reads a showcase or opted-in application's accessibility tree. |
| `gpc-act` | Operates that tree and checks the resulting state. |

`gpc <name>` runs the executable `gpc-<name>` that sits next to `gpc`, the way `git` does, so
`gpc render` works as soon as `gpc-render` is built.

## Set up an application

An application needs GPUI Kit and nothing from this repository:

```toml
[dependencies]
gpui-kit = "=0.11.0"
```

GPUI Kit re-exports GPUI: import everything as `gpui_kit::…` and never add a separate `gpui`
dependency.

## Add your first component

`gpc component Button` prints the import path, the constructors, every builder method and the
traits a component implements. That output is derived from the Kit's own rustdoc, so it cannot
drift from the code.

```rust
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::{
    App, AppContext as _, Context, IntoElement, ParentElement as _, Render,
    Styled as _, Window, WindowOptions,
};

struct Hello {
    clicks: usize,
}

impl Render for Hello {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .size_full()
            .p_6()
            .gap_3()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(format!("Clicked {} times", self.clicks))
            .child(
                Button::new("hello")
                    .primary()
                    .label("Hello GPUI Kit")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clicks += 1;
                        cx.notify();
                    })),
            )
    }
}

fn main() {
    gpui_kit::application().run(|cx: &mut App| {
        gpui_kit::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| Hello { clicks: 0 })
        })
        .expect("open the window");
    });
}
```

Two rules keep an application themeable: call `gpui_kit::init` once before anything else, and take
every colour from `cx.theme()`.

## Add a template

A template is one Rust file that depends on `gpui_kit` alone. You copy it and then own it: plain
data goes in, events come out, and it never performs your application's action itself.

```bash
gpc template                             # list: id, kind, summary
gpc template settings-page               # what it is, how to mount it, what it uses
gpc template settings-page --out src/    # writes src/settings_page.rs
```

Add `mod settings_page;` to the parent module.

Mount it like any view and subscribe to its events:

```rust
use gpui_kit::{App, AppContext as _, WindowOptions};

use crate::settings_page::{Preferences, SettingsPage, SettingsPageEvent};

fn main() {
    gpui_kit::application().run(|cx: &mut App| {
        gpui_kit::init(cx);
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
            let page = cx.new(|_| {
                SettingsPage::new(Preferences {
                    name: "Ada Lovelace".into(),
                    email: "ada@example.com".into(),
                    language: "en".into(),
                    digest: true,
                    mentions: false,
                    theme: 2,
                    two_factor: true,
                    plan: "pro".into(),
                })
            });
            cx.subscribe(&page, |_, event: &SettingsPageEvent, _| match event {
                SettingsPageEvent::Saved(preferences) => {
                    println!("store the preferences of {}", preferences.name);
                }
            })
            .detach();
            page
        })
        .expect("open the window");
    });
}
```

Each template's module documentation is its manual: `# Use` shows how to mount it, `# Adapt` lists
what you are expected to change. `gpc template <id>` prints both.

## Give it a look

A theme is one GPUI Kit theme file with a light and a dark variant. Like a template, you copy it
and own it.

```bash
gpc theme                           # list
gpc theme slate                     # fonts, radius, variants, how to load it
gpc theme slate --out themes/       # writes themes/slate.json
```

| Theme | Character | UI font | Radius |
|---|---|---|---|
| `neutral` | The Kit's default look: neutral greys. Start here. | IBM Plex Sans | 6 |
| `slate` | Cool blue-grey, a restrained blue primary: tools and dashboards | Inter | 8 |
| `paper` | Warm paper and ink, a terracotta accent: reading and writing | IBM Plex Serif | 4 |
| `terminal` | Monospace everywhere, square corners, no shadows, one green accent | IBM Plex Mono | 0 |
| `sorbet` | Soft pastels, large radii, friendly | Geist | 14 |
| `amethyst` | Deep violet, dark first | IBM Plex Sans | 6 |
| `quartz` | White pages, faint violet navigation, one deep violet for links and focus: documents | Inter | 6 |

Load the file after `gpui_kit::init(cx)`. This needs `serde_json` in your dependencies:

```rust
use std::rc::Rc;
use gpui_kit::component::{Theme, ThemeMode, ThemeSet};

let set: ThemeSet = serde_json::from_str(include_str!("../themes/slate.json"))?;
let light = set.themes.iter().find(|v| !v.mode.is_dark()).cloned();
let dark = set.themes.iter().find(|v| v.mode.is_dark()).cloned();
Theme::global_mut(cx).light_theme = Rc::new(light.ok_or("no light variant")?);
Theme::global_mut(cx).dark_theme = Rc::new(dark.ok_or("no dark variant")?);
Theme::change(ThemeMode::Light, None, cx);
```

Both variants are installed, so `Theme::change` afterwards switches between light and dark within
the theme.

Themes name their fonts, and an application must ship them: the browser has no system fonts at
all, and a desktop may not have the family. The font files and their licences are in
`crates/gc-themes/fonts/`; copy the families your theme names and register them once at start-up
with `cx.text_system().add_fonts(…)`. There is no command that copies fonts yet.

Editing a theme? Every text colour must stay readable on its background (WCAG AA, 4.5:1). Check a
file before you ship it:

```bash
gpc render --check-pack-file themes/slate.json
```

## See it without a display

`gpc render` draws a showcase off screen and writes a PNG, on a machine with no display and no
GPU. It is how an agent looks at what it built.

```bash
gpc render --list                                       # every showcase id
gpc render dashboard-page                               # out/dashboard-page-light.png
gpc render dashboard-page --theme dark --pack slate     # in a registered theme
gpc render dashboard-page --pack-file themes/mine.json  # in your own theme file
```

Images are drawn at twice the showcase's logical size, and two runs give the same file. `gpc
render` draws the showcases of this library; it does not draw the views of your application.

[Drive](drive) goes beyond the first frame: read the controls with `gpc snapshot`, then use
`gpc act` with steps and expectations to check an interaction. Both executables come from the
`gpc-drive` package and sit beside `gpc`.

## Browse the library

[Try the interactive viewer](https://reoring.github.io/gpui-components/demo/) in a desktop
browser or choose **Try live** on a [gallery preview](https://reoring.github.io/gpui-components/).
The viewer is built with GPUI itself. Click a component, type into a template or pick a theme
to restyle the whole window.

```bash
scripts/build-web.sh     # builds the site into out/web/; serve it statically
gpc viewer               # the same pages in a native window
gpc gallery chat-panel   # one showcase in its own window
```

Serve the site over HTTPS or from `localhost`: browsers offer WebGPU only there, and without it
GPUI falls back to WebGL2, where text is drawn without subpixel antialiasing. If the viewer
doesn't start, [try WebGL 2 directly](https://reoring.github.io/gpui-components/demo/?backend=webgl).
The WebAssembly module includes the fonts. Browsing static previews does not download it.

## Explore the CLI

```bash
gpc component                  # every component: name, kind, summary
gpc component Button           # import path, constructors, builders, traits, examples
gpc template                   # every template
gpc theme                      # every theme
gpc search "data table"        # components, showcases, templates and themes at once
gpc render --list              # every showcase
gpc manifest --json            # every command, option and error code
```

Every command takes `--json` and answers in one shape, so an agent never scrapes text:

```json
{
  "apiVersion": 1,
  "error": "Unknown template: nosuch",
  "code": "ERR_UNKNOWN_TEMPLATE",
  "suggestions": [{"name": "find-bar", "reason": "Name differs by 7 edit(s)"}]
}
```

A success is `{apiVersion, type, data, meta}` with exit code 0. A failure is `{apiVersion, error,
code, suggestions?}` with exit code 1, or 2 when the arguments were not understood. Branch on
`code`, never on the wording of `error`.

## What is in the box

| | Count | Notes |
|---|---|---|
| Components catalogued | 174 | 161 elements and 13 views of GPUI Kit 0.11.0, derived from rustdoc |
| Components with a showcase | 66 | 65 from the Kit catalog plus `TerminalView` from `gc-terminal` |
| Showcases | 178 | 71 component examples and 107 template examples, each available in light and dark |
| Templates | 39 | 16 pages, 5 overlays and 18 blocks, each built with `gpui-kit` alone |
| Themes | 7 | Each has a light and a dark variant |

Templates by kind:

- **Pages:** `app-shell`, `settings-page`, `settings-form`, `dashboard-page`, `data-table-page`,
  `live-table`, `kanban-board`, `master-detail`, `notification-center`, `chat-panel`,
  `sign-in-page`, `welcome-page`, `profile-page`, `shortcuts-page`, `connection-list`,
  `document-page`
- **Overlays:** `command-palette`, `confirm-dialog`, `review-dialog`, `form-dialog`,
  `about-dialog`
- **Blocks:** `tab-strip`, `nav-list`, `find-bar`, `file-tree`, `icon-picker`,
  `empty-and-error-states`, `detail-panel`, `list-toolbar`, `page-header`, `property-sheet`,
  `theme-menu`, `code-view`, `log-view`, `qa-thread`, `workspace-header`, `agent-card`,
  `activity-feed`, `backlink-list`

## Known limits

- **Interaction has two kinds of evidence.** The earlier headless WebKit pass exercised every
  control then present. [Drive](drive#step-files) now replays native flows against the controls
  their accessibility trees expose, and snapshots every showcase. Missing controls and actions
  remain findings; this does not cover Chrome, Firefox or a real input method.
- **The catalog has holes.** State types such as `InputState`, builder parts such as
  `SettingItem`, trait implementations and enum variants are not all reachable through
  `gpc component`; for those, read the Kit source.
- **Web:** the build needs an unstable compiler feature, which `scripts/cargo.sh` enables for
  you. The bundled fonts have no Japanese, Chinese or Korean glyphs: such text is accepted and
  kept, but drawn as boxes.
- **Web, Enter:** GPUI's web platform delivers Enter twice to a single-line input unless the
  keystroke ends handled. The site's web host finishes it at its root; an application of your
  own needs the same few lines (`crates/gc-viewer-web/src/lib.rs`, `WebRoot`).
- **Hover-only components** (Tooltip, HoverCard, ContextMenu) cannot be shown open in a render;
  they do open in the viewer.
- **Dialogs and sheets cover the whole window.** GPUI Kit anchors them to the window, so in the
  site they overlay the page around the preview too.
- **GPUI Kit:** a dialog's shadow ignores the theme's `shadow` setting; a tooltip can stay on
  screen when its element scrolls away under the pointer; several components draw their
  disabled state like the enabled one; and `ThemeRegistry::load_themes_from_str` silently skips
  a file whose variant names are already registered, which is why the loading code above avoids
  the registry.

## Read more

- [CLI](cli): every command, the JSON responses and the error codes.
- [Templates](templates): what a template gives you, the rules it obeys, how to add one.
- [Themes](themes): loading, fonts, making your own, the contrast check.
- [Drive](drive): reading and operating controls, replayable checks, and opted-in applications.
- `docs/DESIGN.md` in the repository: the domain model, the contracts between crates, and what
  each phase found.
- `docs/BUILD.md` in the repository: which build command to use for which job, with measured
  timings.
