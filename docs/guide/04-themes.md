# Themes

A theme is one GPUI Kit theme file: JSON with a light and a dark variant, each setting fonts,
sizes, corner radii, shadows and about a hundred colours. You copy a theme and own it, exactly
like a template. Every component, template and showcase takes its look from the theme, so
loading a different file restyles the whole application.

## Pick one

```bash
gpc theme
gpc theme paper
gpc theme paper --out themes/      # writes themes/paper.json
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

The site's Themes page applies each one to the whole site and to a board of live templates.

`quartz` is designed with the workspace templates (`workspace-header`, `document-page`,
`agent-card`, `activity-feed`, `backlink-list`). It paints by surface role: the page on
`background`, navigation on `sidebar.background`, related information on
`group_box.background`, and the selected navigation row with `sidebar.accent.background` and
`sidebar.accent.foreground`, so a template keeps the role its surface has and the theme decides
how far apart the roles look. Headings use `foreground` and links `link`; `border` is a faint
divider, not something text relies on. See the whole composition in it:

```bash
gpc theme quartz --out themes/
gpc render document-workspace --pack quartz
gpc render document-workspace-narrow --pack quartz --theme dark
```

## Load it

After `gpui_kit::init(cx)`, parse the file and install both variants. This needs `serde_json`:

```rust
use std::rc::Rc;
use gpui_kit::component::{Theme, ThemeMode, ThemeSet};

let set: ThemeSet = serde_json::from_str(include_str!("../themes/paper.json"))?;
let light = set.themes.iter().find(|v| !v.mode.is_dark()).cloned();
let dark = set.themes.iter().find(|v| v.mode.is_dark()).cloned();
Theme::global_mut(cx).light_theme = Rc::new(light.ok_or("no light variant")?);
Theme::global_mut(cx).dark_theme = Rc::new(dark.ok_or("no dark variant")?);
Theme::change(ThemeMode::Light, None, cx);
```

`Theme::change(ThemeMode::Dark, …)` afterwards switches to the dark variant of the same theme.

A theme is application-wide: the Kit keeps one active theme, so one window cannot show two themes
side by side.

The Kit also has a `ThemeRegistry` that loads theme files. It skips a file whose variant names
are already registered, without an error, so reloading an edited theme through it changes
nothing. The code above avoids the registry for that reason.

## Ship the fonts

A theme names its fonts, and your application must bring them. A browser has no system fonts at
all; a desktop may not have the family, and GPUI then falls back to another one.

The library bundles seven families, with their licences, in `crates/gc-themes/fonts/`:

| Family | Used by |
|---|---|
| IBM Plex Sans | `neutral`, `amethyst` |
| IBM Plex Serif | `paper` |
| IBM Plex Mono | `terminal`; the monospace font of every theme except `neutral` (`quartz` at 13) |
| Inter | `slate`, `quartz` |
| Geist | `sorbet` |
| DejaVu Sans | GPUI's fallback for its system interface font |
| DejaVu Sans Mono | the monospace font of `neutral` |

Copy the files of the families your theme names and register them once at start-up with
`cx.text_system().add_fonts(…)`. On the web, always include DejaVu Sans: GPUI resolves its system
interface font at start-up and stops if no face can stand in for it.

## Make it yours

Open the file and change it. The keys are GPUI Kit's own:

- `font.family`, `font.size`, `mono_font.family`, `mono_font.size`
- `radius` for controls, `radius.lg` for larger surfaces such as dialogs and cards
- `shadow`: `false` removes shadows from surfaces (a Kit dialog keeps its own)
- `colors`: `background`, `foreground`, `primary.background`, `primary.foreground`, `border`,
  the semantic colours (`danger`, `success`, `warning`, `info`), sidebar, popover, tab, table,
  chart and many more. A colour is a literal such as `#1f2937` or a Kit palette name such as
  `neutral-200`.
- `highlight`: the syntax colours of code blocks

A key the Kit does not know is ignored without an error, so check a new key's spelling against a
theme that already uses it.

Look at the result without leaving the terminal:

```bash
gpc render dashboard-page --pack-file themes/paper.json
gpc render sign-in-page --pack-file themes/paper.json --theme dark
```

## Check it

Text must stay readable on its background: WCAG AA, a contrast of at least 4.5 to 1.

```bash
gpc render --check-pack-file themes/paper.json
```

The check resolves the theme the way the Kit does and tests fourteen pairs in each variant:
body text and muted text on the background, and the foreground of every filled surface on that
surface: primary, secondary, accent, danger, success, warning, info, popover, sidebar, the
sidebar's primary and accent, and group boxes. It also confirms that each font family the theme
names resolves to itself and not to a fallback.

GPUI Kit's own default theme fails four of these pairs, the filled danger, success, warning and
info surfaces, which is why `neutral` differs from it there.

## The rules a theme obeys

1. **A Kit theme file, nothing else.** The only addition is a top-level `description`.
2. **One light and one dark variant**, named `<name> Light` and `<name> Dark`.
3. **Complete.** Both variants set the fonts, sizes, radii and shadow, so switching from any
   theme to any other leaves nothing of the previous one behind.
4. **Bundled fonts only.**
5. **Readable**: the contrast check above passes in both variants.
6. **Colours are literal or Kit palette names.**

The authoritative text is the module documentation of `crates/gc-themes/src/lib.rs`.

## Add a theme to the library

1. Start from `crates/gc-themes/themes/neutral.json`, which sets every key.
2. Save the result as `crates/gc-themes/themes/<id>.json`. The directory is the registry: no
   other file changes.
3. Run `scripts/check-themes.sh`. It checks the six rules, loads every theme through the Kit,
   runs the contrast and font checks, and confirms that switching between any two themes leaves
   nothing behind.
4. Render a spread of showcases in both modes and look at them: a dashboard, a form, a table, a
   chat, alerts, tags and buttons show most of a theme.
