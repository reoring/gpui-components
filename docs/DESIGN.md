# gpui-components prototype: design record

Status: prototype. Worktree `/workspace/wip/gpui-components`, branch `main`.

## 1. Goal

Bring the outer layers of Meta's Astryx design system (https://astryx.atmeta.com) to GPUI: the
agent-facing CLI, compile-checked examples, and page templates. The components themselves are
GPUI Kit's (`gpui-kit = "=0.11.0"`, the release `/workspace/amethyst` uses; §18); this repository
never reimplements one.

The prototype answers two questions:

1. Can component docs be **derived** from the Kit's rustdoc JSON, so they cannot drift from the code?
   → `gpc component Button --json`
2. Can an agent **see** a GPUI view on a host without a display?
   → `gpc render <showcase> --json` writes a PNG.

Non-goals of the prototype: theme packs and palette generation, `doctor` lint, upgrade codemods,
an MCP server, template scaffolding into a user's project, accessibility-tree dumps, publishing.

## 2. Domain model

| Entity | Owner | Meaning | Invariants |
|---|---|---|---|
| **Catalog** | `gc-catalog` | The components of one Kit release, derived from its rustdoc JSON. | Generated, never hand-edited. `kitVersion` equals `gc_contract::KIT_VERSION`. Components sorted by name; names unique. |
| **Component** (`ComponentDoc`) | `gc-catalog` | A public element type of `gpui-component` plus the ways to configure it: constructors, builders ("props"), Kit trait impls, related enums. | Every field comes from rustdoc JSON. `examples` is empty in the file and filled only at answer time. |
| **Showcase** | `gc-gallery` (authors), `gc-showcase` (type) | One mountable example with exactly one subject: a Component (its variants and states) or a Template (the template mounted with fixture data: its usage example). | Id unique and kebab-case. Root element is `gc_showcase::stage`. Colours only from `cx.theme()`. Deterministic: no file, network, clock or random input. `source` is the showcase's own file. |
| **Template** | `gc-templates` | One Rust module an application copies and then owns: a page, an overlay or a block. See §9. | One file that imports `std` and `gpui_kit` only. Plain data in, events out. No fixture data. Registered once in `gc_templates::TEMPLATES`. |
| **Host** | `gc-render`, `gpc-gallery` | Something that mounts a showcase in a window. | Receives a `gc_showcase::Registry`; never names a showcase. Performs the four host duties documented in `gc-showcase`. |
| **Command** | `gc-cli` (built in) or a `gpc-<name>` executable (external) | One thing an agent can run. | Answers `--json` only in `gc-contract` shapes. Described by a `CommandManifest`. |

Relations: a Showcase has one `subject`, a Component or a Template; a Component lists the
Showcases about it (`examples`) and the Templates that import it (`templates`); a Template lists
the Components its `use` declarations import (`uses`) and the Showcases about it (`examples`).
Every link is a name resolved at answer time, so the catalog, the templates and the gallery do
not depend on each other.

## 3. Contracts

### 3.1 Wire contract — `crates/gc-contract/src/lib.rs` (authoritative)

- Success: `Envelope<T>` = `{ apiVersion, type, data, meta: { answeredBy: { cli, kit } } }` on stdout, exit 0.
- Failure: `ErrorEnvelope` = `{ apiVersion, error, code, suggestions? }` on **stdout** when `--json`
  was given, otherwise the message on stderr. Exit code is `ErrorCode::exit_code()` (2 for usage
  errors, 1 otherwise).
- `ResponseType` and `ErrorCode` are append-only. Clients branch on `code`, never on `error`.
- Library entry points return `Result<_, gc_contract::GpcError>`; a binary's `main` is a thin
  wrapper: parse arguments, call the library, print the envelope or the text form.
- Text (non-`--json`) output is the command owner's choice. Keep it short and greppable: agents
  read it too.

### 3.2 Showcase contract — `crates/gc-showcase/src/lib.rs` (authoritative)

`Showcase { id, title, subject, size, source, build }`, `Subject`, `Showcase::meta()`,
`type Registry = fn() -> Vec<Showcase>`, `stage(cx) -> Div`, and the re-export
`gc_showcase::gpui_kit`. Every crate that needs GPUI imports it through that re-export; only
`gc-showcase` names the `gpui-kit` dependency.

Feature `gc-showcase/headless` is `gpui-kit/test-support`, which is what makes GPUI compile
`HeadlessAppContext`, `Window::render_to_image` and
`gpui_kit::platform::current_headless_renderer`. Only off-screen hosts enable it. (Until Kit
0.11.0 the feature was switched on directly on `gpui-pre` and `gpui-pre-platform`, because the
Kit's feature did not resolve; §18.)

### 3.3 External command protocol

`gpc` stays free of GPUI. A command that needs the toolkit is its own executable, like `git`:

- `gpc <name> [args…]`, when `<name>` is not built in, runs `gpc-<name>` from the directory of the
  running `gpc` executable with the arguments unchanged, inherits stdio, and returns its exit code.
  No such executable → `ERR_UNKNOWN_COMMAND` with suggestions.
- `gpc-<name> describe` prints one `CommandManifest` (with `external: true`) as JSON on stdout and
  exits 0. Nothing else is printed on stdout.
- `gpc manifest --json` lists the built-in commands, then every sibling `gpc-*` executable's
  `describe` answer. A sibling that fails to describe itself fails the command with
  `ERR_EXTERNAL_COMMAND`, naming the executable.
- `gpc component <Name>` fills `examples` from `gpc-render --list --json` when a sibling
  `gpc-render` exists (no sibling → `examples: []`; a sibling that fails → `ERR_EXTERNAL_COMMAND`).
  `gpc search` adds showcases from the same source.

Adding a command therefore adds an executable; no existing crate changes.

## 4. Crates and ownership

One owner per path. Nobody edits a path they do not own; a needed change in another owner's path
is requested from the primary.

| Path | Owner | Contents |
|---|---|---|
| `Cargo.toml`, `Cargo.lock` seed, `.gitignore`, `docs/**`, `scripts/**` | primary | Workspace, this record, `scripts/gen-rustdoc-json.sh` |
| `crates/gc-contract/**` | primary | §3.1 |
| `crates/gc-showcase/**` | primary | §3.2 |
| `crates/gc-catalog/**`, `crates/gc-cli/**`, `catalog/**` | slice A (deep-worker) | Catalog derivation, generator, the `gpc` binary |
| `crates/gc-render/**` | slice B (deep-worker) | Off-screen renderer library |
| `crates/gc-gallery/**` | slice C (designer) | Showcases, registry, `gpc-gallery` windowed viewer |
| `crates/gc-terminal/**` | designer (§17) | A terminal: an emulator without GPUI and a view. Linked by an application, not copied |
| `crates/gc-markdown/**` | primary | Themed Markdown reading views, diagram placement and background jobs, block layouts and a properties table. The host supplies the document, navigation and optional syntax highlighting. |
| `crates/gc-diagram/**` | primary | Offline renderers, bounded SVG admission and GPUI rasterization. Hosts can draw individual diagrams without a Markdown view. |
| `crates/gc-diagram-model/**` | primary | GPUI-free geometry, Markdown diagram detection and Canvas / Excalidraw document models. |
| `crates/gc-syntax/**` | primary | Code tokens and optional GPUI theme colours, shared by editors, Markdown and diffs. |
| `crates/gc-diff/**` | primary | Literal comparisons, from unified lines to selectable text and virtualized diffs. |
| `crates/gc-graph/**` | primary | Keyed graph layout, navigation and GPUI drawing. |
| `crates/gc-canvas/**` | primary | Interactive JSON Canvas board. Hosts supply content, commands and persistence. |
| `crates/gc-excalidraw/**` | primary | Interactive drawing surface. Hosts accept or reject proposed edits and handle forms. |
| `crates/gc-webview/**` | primary | Native WebKit / WebView2 document surface with independent JavaScript and HTTPS resource permissions. |
| `crates/gpc-render/**` | primary, at integration | `fn main() -> ExitCode { gc_render::main_with(gc_gallery::all) }` |

`members = ["crates/*"]`, so a new crate needs no root edit. A crate depends on a sibling by
`path = "../<crate>"` when the root has no `workspace.dependencies` entry for it. Third-party
crates not in the root are declared in the owning crate's manifest with a version.

Dependency direction (downward only):

```
gpc (gc-cli) ──> gc-catalog ──> gc-contract
             └─> gc-templates (registry only, no GPUI) ──> gc-contract
gpc-render ──> gc-render ──> gc-showcase ──> gc-contract, gpui-kit
           └─> gc-gallery ─> gc-showcase
                          └─> gc-templates [views] ──> gpui-kit
                          └─> gc-terminal ──> gpui-kit, vt100
gc-markdown ──> gpui-kit, [extensions] blocks / properties / marks
            ├─> [syntax] gc-syntax
            └─> [diagrams] gc-diagram + engines, gc-diagram-model
gc-diff ──> [ui] gpui-kit, [syntax] gc-syntax
gc-syntax ──> syntect, [ui] gpui-kit
gc-graph ──> gc-diagram-model, [ui] gpui-kit
gc-canvas ──> gpui-kit, gc-diagram-model
gc-excalidraw ──> gpui-kit, gc-diagram-model, gc-diagram (without engines)
gc-diagram ──> gpui-kit, gc-diagram-model
gc-webview ──> gpui-kit, Wry (platform-specific)
gpc-gallery (bin of gc-gallery)
```

`gc-render` and `gc-gallery` never depend on each other.

`gc-webview` takes the UTF-8 source of one document, not a filesystem path. Use `WebView::supported`
before offering the view, store one `WebView` per window/document and place `element()` in a sized slot.
Use `suspend()` and omit the slot while GPUI overlays cover it. Replace the instance to change permissions;
the host must ask the user before enabling scripts or remote HTTPS resources. The default permits inline
CSS, SVG and embedded images, not JavaScript or external loads. Neither permission enables navigation
away from the document or provides a host filesystem bridge. Don't enable both for untrusted files.
Backends: macOS 11+ WKWebView, Windows WebView2, or `--features webkitgtk` with GTK 3 / WebKitGTK 4.1
on X11. Native Wayland windows require a host fallback.

`gc_markdown::diagrams::render` takes a stable element ID and a Markdown document. Mermaid,
SVG, display math, Vega-Lite, DOT, D2, PlantUML, draw.io, JSON Canvas and Excalidraw are
rendered locally. Pending or rejected diagrams stay readable as source. For a single block,
pass its body to `gc_diagram::render` on a worker, or `gc_diagram::to_svg` for the SVG before
rasterization. The host resolves attachments and evaluates queries; the renderer neither
opens vaults nor follows file references. Hosts distributing the drawing fonts and algorithms
can display `gc_diagram::excalidraw::LICENSES`.

Use `default-features = false` for plain `gc-markdown` (including selectable prose and chat
messages). Add `extensions` for containers, mark colouring and property views without imposing
a YAML dialect. Add `syntax` for code highlighting on page and diagram views, `diagrams` for
background rendering. `gc-diff` and `gc-graph` without default features, and `gc-syntax`
without `ui`, work without GPUI. `gc-diff/syntax` adds syntax-coloured code comparisons.
Applications choose what to open or save; the libraries never require a vault, identity or server.

Standalone desktop examples:

```sh
cargo run --locked -p gc-markdown --features diagrams,syntax --example diagrams
cargo run --locked -p gc-diff --features syntax --example compare
cargo run --locked -p gc-graph --example network
cargo run --locked -p gc-canvas --example board
cargo run --locked -p gc-excalidraw --example drawing
cargo run --locked -p gc-webview --example webview
```

## 5. Slices

### A. Catalog and `gpc`

Input: `target/doc/gpui_component.json` (primary) and `target/doc/gpui_base.json` (extra), both
produced by `scripts/gen-rustdoc-json.sh`, format version 61. Components are discovered only in
the primary. A crate's rustdoc JSON holds only its own items: traits defined in `gpui_base`
(`Disableable`, `Sizable`, …) appear in the primary's `.paths` but not its `.index`, so the extra
file supplies their definitions, joined by crate name and path.

Derivation rules (`gc-catalog`):

- A **component** is a public struct of `gpui_component`, reachable through a public path, with a
  non-blanket implementation of GPUI's `IntoElement` (this includes `#[derive(IntoElement)]`),
  `RenderOnce`, `Element` or `Render`. `kind` is `element` when it implements `IntoElement`,
  `RenderOnce` or `Element`, and `view` when it implements only `Render` (a stateful view held
  as `Entity<T>`: `PopupMenu`, `Notification`). The first rule, `IntoElement` alone, left those
  views out; `Element` was added for GPUI 0.3.14, whose blanket `IntoElement` for every
  `Element` leaves `TextView` and `ContextMenu` without an implementation of their own.
  The rule is structural, so it also admits implementation-facing types (`Caret`, `WindowBorder`);
  no name list filters them.
- `path` is the shortest public path, written through the facade: `gpui_component::x::Y` →
  `gpui_kit::component::x::Y`.
- `name` is the type name. If two components share a type name, the one with the shorter path
  keeps it and the other is named `<last module segment>::<Type>`.
- `constructors`: inherent associated functions without a `self` receiver that return `Self`.
  `builders`: inherent methods taking `self` by value and returning `Self`.
  `traits`: non-blanket, non-auto trait impls whose trait is defined in `gpui_component` or
  `gpui_base`, each with the trait's own methods. A trait's `path` is its shortest public
  re-export in `gpui_component` when one exists, otherwise `gpui_kit::base::…`. A referenced
  `gpui_base` trait missing from the supplied extra JSON fails generation (`ERR_CATALOG_INVALID`);
  a trait never has silently empty methods.
  `related`: public enums and structs of the component's module that appear in those signatures.
- `summary` is the first paragraph of the item's docs; `docs` the whole Markdown.

Artifacts: `gc-catalog` (library: derive, load, look up, search; binary `gc-catalog-gen --out
<out.json> <primary rustdoc.json> [<extra rustdoc.json>…]`), `catalog/gpui-component.json`
(committed; embedded in `gpc` with `include_str!`), `gc-cli` (binary `gpc`).

Commands: `gpc component [Name] [--json]` (no name → `component.list`), `gpc search <query>
[--limit <n>] [--json]`, `gpc manifest [--json]`, external dispatch per §3.3. An unknown component
answers `ERR_UNKNOWN_COMPONENT` with the nearest names as suggestions.

### B. Off-screen renderer

`gc-render` is a library; it never names a showcase.

```rust
pub struct RenderOptions { pub theme: gc_contract::ThemeChoice, pub out: std::path::PathBuf }
pub fn render(showcase: &gc_showcase::Showcase, options: &RenderOptions) -> Result<gc_contract::RenderData, gc_contract::GpcError>;
pub fn describe() -> gc_contract::CommandManifest;          // name "render", external: true
pub fn main_with(registry: gc_showcase::Registry) -> std::process::ExitCode;  // the whole CLI of gpc-render
```

CLI served by `main_with` (the executable is `gpc-render`):

- `gpc-render describe`
- `gpc-render --list [--json]` → `render.list`
- `gpc-render <id> [--out <path>] [--theme light|dark] [--json]` → `render`. Default `--out` is
  `out/<id>-<theme>.png` under the current directory; parent directories are created.
  `width`/`height`/`scale` report what was actually drawn.

Unknown id → `ERR_UNKNOWN_SHOWCASE` with suggestions. No usable adapter →
`ERR_RENDER_UNAVAILABLE`. Draw or read-back failure → `ERR_RENDER_FAILED`. Write failure →
`ERR_WRITE_FAILED`.

Mechanism (GPUI snapshot `gpui-pre 0.3.9`, needs `gc-showcase/headless`):
`HeadlessAppContext::with_platform(gpui_platform::current_platform(true).text_system(), assets,
gpui_platform::current_headless_renderer)`, `open_window`, draw a frame, `capture_screenshot` /
`Window::render_to_image`. Reference use: `/workspace/agent-harness/app/harness-app/src/sprites.rs`
(`rendered_braille_matches_device_pixel_layout`).

### C. Gallery

`gc-gallery`: one module per showcase under `src/showcases/`, each exporting
`pub fn showcase() -> Showcase`; `all()` is the registry. Showcases of the prototype:

| id | kind | component | Shows |
|---|---|---|---|
| `smoke` | component | `Button` | Exists; reference for the conventions |
| `button-variants` | component | `Button` | Variants, sizes, disabled, loading, with icon |
| `input-basic` | component | `Input` | Empty with placeholder, filled, disabled, with prefix/suffix |
| `form-controls` | component | `Checkbox` | Checkbox, Switch, Radio: on, off, disabled |
| `tag-variants` | component | `Tag` | Tag variants and sizes |
| `settings-page` | template (`settings-page`, §9) | — | Sidebar navigation plus a content column of titled sections with form rows |

`gpc-gallery` (binary of `gc-gallery`): the windowed host, for people. `gpc-gallery describe`,
`gpc-gallery --list`, `gpc-gallery <id> [--theme light|dark]` opens one window of the showcase's
size. It follows §3.3, so `gpc gallery <id>` works.

## 6. Environment facts (observed 2026-11-24, host `ubuntu2404-vagrant`)

- Toolchain: `stable` = rustc/cargo 1.100.0. No `rust-toolchain.toml`; the workspace builds with
  the default toolchain.
- `Cargo.lock` was seeded from `/workspace/amethyst/Cargo.lock` so the GPUI tree resolves to the
  versions amethyst builds with; the only additions are `test-support`'s dependencies (proptest,
  postage, futures-concurrency). `libc` must stay `<= 0.2.189` (see `crates/gc-showcase/Cargo.toml`).
  Never run a bare `cargo update`.
- No display (`DISPLAY`, `WAYLAND_DISPLAY` unset). `Xvfb` and `xvfb-run` are installed.
- GPU: `libvulkan.so.1` is installed but no Vulkan ICD (`/etc/vulkan/icd.d` is empty,
  `/usr/share/vulkan/icd.d` is absent). Mesa EGL/GL (`libEGL_mesa`, `libgallium`) is installed.
  Measured by slice B with `DISPLAY`/`WAYLAND_DISPLAY` unset and no extra environment: Vulkan
  reports `ERROR_INCOMPATIBLE_DRIVER`, then GPUI's headless renderer selects
  `llvmpipe (LLVM 20.1.2, 256 bits)`, backend `Gl`, device type `Cpu`, and draws a frame.
- Heavy commands (`cargo build`, `cargo test`, `cargo rustdoc`) go through
  `~/.codex/skills/serialize-vm-tests/scripts/serialize-vm-tests -- <argv>` with
  `SERIALIZE_VM_TESTS_TARGET=local`. All slices share `target/`; build only your own package
  (`-p <crate>`).
- Kit sources as compiled: `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/`
  (`gpui-kit-0.11.0`, `gpui-component-0.11.0`, `gpui-base-0.11.0`, `gpui-pre-0.3.14`,
  `gpui-pre-platform-0.3.14`, `gpui-pre-wgpu-0.3.14`). Kit usage in a real app:
  `/workspace/amethyst/crates/amethyst-gpui/src/` (read-only).

## 7. Deviations and open points

- The working directory the request named, `/workspace/gpui-components`, is `root:root 755` and
  not writable by the working user; the prototype lives in `/workspace/wip/gpui-components`.
- Names (`gpc`, `gc-*`) are working names.
- A workspace-wide `cargo build` unifies features and gives the windowed viewer a GPUI built with
  `test-support`. Build hosts per package until the off-screen host is split out or GPUI offers
  `render_to_image` without `test-support`.
- `ERR_DISPLAY_UNAVAILABLE` was added at integration: without a display GPUI's Linux platform
  opens invisible headless windows and `gpc-gallery` would run forever, so it fails instead.

## 8. Result of the prototype (verified by the primary, 2026-11-24)

Both questions are answered yes on this host.

1. Docs derived from rustdoc JSON: `catalog/gpui-component.json` holds 173 components (160
   `element`, 13 `view`) for Kit 0.8.0, regenerated byte-identically by `gc-catalog-gen`.
   `gpc component Button --json` returns constructors, 20 builders, the `ButtonVariants` /
   `Sizable` / `Disableable` / `Selectable` trait methods and the related enums with variants,
   plus the showcases that name it.
2. Seeing a view without a display: `gpc render <id> [--theme light|dark]` draws all six showcases
   in both themes with `DISPLAY` and `WAYLAND_DISPLAY` unset, on Mesa llvmpipe (GL); the twelve
   renders take about six seconds in total, and two runs give the same file. The designer slice
   judged all twelve images and fixed six layout defects from them; the primary opened six.

Open points found on the way, none hidden by the implementation:

- **Constructors of views.** `PopupMenu::build` returns `Entity<Self>`, which the constructor rule
  (returns `Self`) does not match, so `PopupMenu` lists no constructor.
- **Discovery is structural.** It admits implementation-facing types (`Caret`, `DivInspector`,
  `DragPanelPreview`, `WindowBorder`, the `*State` views). A curation signal is needed; a name
  list is not acceptable.
- **Name collision.** `gpui_kit::component::plot::tooltip::Tooltip` is catalogued as
  `tooltip::Tooltip` because `gpui_kit::component::tooltip::Tooltip` has the shorter path.
- **Scale and fonts.** GPUI's test platform draws at scale 2; it is reported, not selectable.
  The Kit's default family `.SystemUIFont` maps to IBM Plex Sans on Linux, which this host lacks,
  so text falls back to DejaVu Sans. Renders are identical across runs, not across hosts.
- **Windowed viewer.** `gpc-gallery` was seen to open a window under Xvfb by the designer slice
  only; clicking through the showcases (page switch, dropdown, Save/Cancel) was not exercised.
- **Kit default theme, dark mode.** Filled Danger / Success / Warning / Info tags have low
  text contrast, and disabled "off" controls nearly vanish. Visible in `tag-variants` and
  `form-controls`; theme files are out of scope here.
- **Size.** Debug executables that link GPUI are about 780 MB each.

## 9. Templates (phase 2, 2026-11-25)

Goal: extract the UI patterns `/workspace/amethyst/crates/amethyst-gpui` already proved into
templates an agent can find (`gpc search`), read (`gpc template <id>`), see (`gpc render <id>`)
and copy into an application (`gpc template <id> --out <dir>`).

### 9.1 Model

A **template** is a single Rust module that depends on `gpui_kit` alone. It is copied, not linked:
after the copy the application owns it. The eight rules a template file obeys are the module
documentation of `crates/gc-templates/src/lib.rs` (authoritative); the reference is
`crates/gc-templates/src/settings_page.rs` with its showcase
`crates/gc-gallery/src/showcases/settings_page.rs`.

- `gc-templates` holds the files and the registry `TEMPLATES` (one line per template in the
  `templates!` list). Feature `views` compiles the modules; without it the crate is source text
  and ids only, which is what `gpc` links.
- A template's fixture data and its mounting code live in a showcase of `gc-gallery` whose
  `subject` is `Subject::Template("<id>")`. That showcase is the compile-checked usage example.
  One file per showcase; a second state of the same template (a typed query, an empty list) is a
  second showcase file named `<module>_<state>.rs` with id `<id>-<state>`.
- `TemplateDoc` (`gc-contract`) is derived, never written: `summary` and `docs` from the module's
  `//!` lines, `uses` from its `use` declarations resolved against the catalog, `examples` from
  `gpc-render --list`.
- `kind` says how a template is mounted: `page` fills a window or a main region, `overlay` is
  opened above the content and dismissed, `block` is placed inside a page.

Deviation from phase 1, made in the prerequisite commit: `ShowcaseKind` and
`ShowcaseMeta.component` are replaced by `ShowcaseMeta.subject`, so a template showcase names its
template and a showcase cannot claim both.

### 9.2 Templates and where they come from

| id | kind | Extracted from (amethyst-gpui `src/`) | What generalises |
|---|---|---|---|
| `settings-page` | page | — (written against the Kit in phase 1) | Reference template |
| `command-palette` | overlay | `command_palette.rs`; ranking in `amethyst-app/src/commands.rs` (`fuzzy_score`, `rank`) | Kit `Command` overlay, fuzzy-ranked rows with icon, group and key hint, its own entity emitting events |
| `confirm-dialog` | overlay | `dialogs.rs`, `about.rs` | Unsaved-changes guard (Save / Don't Save / Cancel) and destructive confirmation; focus returns to where it was |
| `form-dialog` | overlay | `forms.rs`, `comment_compose.rs`, `collab.rs` | Labelled rows, inputs, dropdown, text area; Enter confirms unless a button has focus |
| `app-shell` | page | `workspace_view.rs`, `panels/mod.rs`, `title_bar.rs` | Resizable columns of panels with headers, a main region, the Kit status bar |
| `tab-strip` | block | `tabs.rs` | Kit `TabBar` with pinned group, close buttons and a context menu |
| `find-bar` | block | `find_bar.rs`; matching in `amethyst-editor/src/editor.rs` (`find_matches`) | Input docked above content, smart-case matching, match counter, next / previous, Escape closes |
| `chat-panel` | page | `panels/assistant.rs`, `ai.rs` | Transcript, streaming reply, context chips, prompt with Send / Stop |
| `welcome-page` | page | `onboarding.rs` | First-run page: choice cards, setting rows, a finish action with its key hint |

Left for later: the file tree (`panels/navigation.rs`), the icon picker (`icon_picker.rs`) and
the settings bindings with reset-to-default (`settings/fields.rs`).

### 9.3 Commands (slice T, deep-worker; owns `crates/gc-cli/**`, `crates/gc-catalog/**`, `scripts/check-templates.sh`)

- `gpc template [id] [--json]`: no id → `template.list`; id → `template.detail` (`TemplateDoc`).
  Unknown id → `ERR_UNKNOWN_TEMPLATE` with suggestions.
- `gpc template <id> --out <dir> [--force] [--json]`: writes `<dir>/<module>.rs`, the source
  byte for byte, creating `<dir>`; → `template.write`. An existing file → `ERR_FILE_EXISTS`
  unless `--force`; any other failure → `ERR_WRITE_FAILED`.
- `gpc component <Name>` fills `templates`; `gpc search` answers templates with domain
  `template` and follow-up `gpc template <id>`; `gpc manifest` lists `template`.
- `uses`: an imported item under `gpui_kit::component::` whose last segment is the type name of
  exactly one catalog component is that component; when several components share the type name,
  the one whose catalog path equals the import path; anything else is not a component.
- `scripts/check-templates.sh` proves rule 1 end to end: it writes every template with `gpc`
  into a scratch crate of its own, whose only module is that template and whose only dependency
  is `gpui-kit`, and builds them all in one standalone workspace sharing the root `target/` and
  a lockfile pruned from the root `Cargo.lock`, so a sibling reference fails one crate.

### 9.4 Authoring slices (designers)

Three designers, each in its own git worktree under `/workspace/wip/gpui-components-wt/` with its
own `target/` (hard-link seeded from the main one), so an unfinished file of one never breaks
another's build. Each owns its template files, their showcase files and, in its worktree only,
its registration lines; the primary merges the files and writes the registration lines in `main`.

| Slice | Templates |
|---|---|
| Overlays | `command-palette`, `confirm-dialog`, `form-dialog` |
| Shell | `app-shell`, `tab-strip`, `find-bar` |
| Pages | `chat-panel`, `welcome-page` |

What is not proved by a render: a PNG is the first settled frame. Behaviour behind input (a
click, Enter, typing) is covered only where it is a pure function with a unit test.

## 10. Themes (phase 3, 2026-11-25)

Goal: the third thing an application copies, after templates and component usage: a look.
Modelled on https://astryx.atmeta.com/themes: pick a theme, see every template restyle, copy the
theme file.

### 10.1 Model

| Entity | Owner | Meaning | Invariants |
|---|---|---|---|
| **Theme** | `gc-themes` | One GPUI Kit theme file (`ThemeSet` JSON) with a light and a dark variant. Copied, then owned by the application, which loads it with the Kit's `ThemeRegistry`. | The six rules in the module documentation of `crates/gc-themes/src/lib.rs` (authoritative): a plain Kit file plus `description`; exactly one light and one dark variant; complete (fonts, sizes, radii, shadow set in both); bundled fonts only; AA contrast; literal or palette colours. |
| **Font bundle** | `gc-themes` (`fonts/`, feature `fonts`) | The font files themes may name (`FONT_FAMILIES`). | Every host that draws registers all of them, so a theme looks the same off screen, in a native window and in the browser. |

- Registration is the directory: `themes/<id>.json` and `fonts/*.ttf` are registered by the build
  script. Adding a theme changes no other file.
- `gc_themes::Theme::doc()` derives the `ThemeDoc` (`gc-contract`) and enforces rules 1 to 4;
  `gc_themes::docs()` is the display order (default first, then by title).
- Hosts apply a theme with `gc_showcase::apply_theme(source, mode, window, cx)`; it installs both
  variants, so the light/dark switch stays within the theme. Templates and showcases need no
  change: they already take every colour from `cx.theme()`.
- A theme is app-wide (the Kit's `Theme` is a global). A page cannot show two themes at once; the
  viewer switches the whole window.
- Reference theme: `themes/neutral.json`, the look the Kit's default theme (Apache-2.0, after
  shadcn/ui) actually draws, with rule 3's keys made explicit and two corrections: the four
  semantic pairs (danger, success, warning, info) are adjusted to meet rule 5, which the Kit's
  default fails (1.8:1 to 3.6:1 in light, 1.7:1 to 2.0:1 in dark), and seven colour keys the Kit's
  own file misspells, and therefore ignores, carry the names the Kit reads. It is the default.

### 10.2 Themes of this phase

| id | Character | Type | Radius |
|---|---|---|---|
| `neutral` | Kit default: neutral greys | IBM Plex Sans | 6 |
| `slate` | Cool blue-grey, a restrained blue primary: tools and dashboards | Inter | 8 |
| `paper` | Warm off-white and ink, serif UI: reading and writing | IBM Plex Serif | 4 |
| `terminal` | Monospace everywhere, square corners, no shadow, one green accent | IBM Plex Mono | 0 |
| `sorbet` | Soft pastels, large radii, friendly | Geist | 14 |
| `amethyst` | Purple, from `/workspace/amethyst/crates/amethyst-gpui/themes/amethyst.json` | IBM Plex Sans | 6 |

### 10.3 Slices

One worktree (`main`), one owner per path; theme files and the build-script registry make the
slices independent.

| Slice | Owner | Paths |
|---|---|---|
| Commands and hosts | deep-worker | `crates/gc-cli/**`, `crates/gc-render/**`, `crates/gpc-render/**`, `scripts/check-themes.sh` |
| Viewer | designer | `crates/gc-viewer/**`, `crates/gc-viewer-web/**`, `scripts/build-web.sh` |
| Themes A | designer | `crates/gc-themes/themes/{slate,paper,terminal}.json` |
| Themes B | designer | `crates/gc-themes/themes/{sorbet,amethyst}.json` |

- `gpc theme [id] [--json]` → `theme.list` / `theme.detail`; `gpc theme <id> --out <dir>
  [--force]` writes `<dir>/<id>.json` → `theme.write`. Unknown id → `ERR_UNKNOWN_THEME`; a
  registered file that breaks a rule → `ERR_THEME_INVALID`. `gpc search` answers themes;
  `gpc manifest` lists the command.
- `gpc render <showcase> [--theme light|dark] [--pack <id> | --pack-file <path>]`: draws with a
  registered theme or with any theme file (an application's own); `RenderData.pack` reports it.
  Without either, the Kit's built-in theme, as before. The renderer registers the font bundle.
- Conformance, as tests of the off-screen host (they need the Kit to resolve colours): every
  registered theme loads with the Kit; rule 5's contrast pairs hold in both variants; every
  family of `FONT_FAMILIES` resolves after the bundle is registered; applying theme A then B
  equals applying B alone.
- Viewer: a `Themes` page (theme cards, the selected theme applied to the whole site, a board of
  live templates, the copy command) and a theme menu in the top bar on every page. Card
  thumbnails follow the theme too: `build-web.sh` renders them per theme and mode (10.6 MiB for
  six themes, measured; the first plan kept them in the default theme).
- GPUI clips to rectangles, never to rounded corners (`ContentMask`). A rounded frame cannot hide
  a child's square fill: a surface rounds its own fills, and showcases of edge-docked templates
  (bars, shells, split views) are framed as rectangular window regions.

## 11. Guide and site (2026-11-25)

- The site (`gc-viewer`, web host `gc-viewer-web`) is the library as a GPUI application laid out
  as a website: `Docs` · `Components` · `Templates` · `Themes`, card grids, detail pages with
  the showcase mounted live. It reads the registries directly; categories are data
  (`Template.category`, `gc_gallery::component_categories()`, `gc_gallery::theme_board()`).
- The guide is `docs/guide/NN-<id>.md`, registered by directory in `gc-docs` and drawn by the
  site's Docs page with the Kit's `TextView`. Links may target guide pages or `https://` only.

## 12. Interaction pass (2026-11-25)

Until this pass a showcase was verified by its first rendered frame. Every control of all 100
showcases, and the site's own controls, were then exercised in headless WebKit by six agents,
each on its own build of the site (`scripts/build-web-dev.sh <name>`); about seventy defects
were fixed at their cause.

What it established:

- **A showcase must hold state.** The first showcases were static pictures: nothing responded.
  The contract now says every control that is not a disabled example responds.
- **Enter twice on the web** had one cause: a Kit single-line input emits `PressEnter` and
  propagates; GPUI web cancels the DOM keydown only when the keystroke ends handled; the browser
  then fires `beforeinput insertLineBreak`, which GPUI turns into a second Enter. The web host
  ends a still-propagating Enter at its root (`WebRoot`), inside GPUI's dispatch, so the
  IME-deferred path is untouched. Upstream report: `crates/gc-viewer-web/UPSTREAM-enter-twice.md`.
- **Keyboard on the web needs a focus owner.** With nothing focused, Tab is unhandled, the
  browser moves focus off GPUI's hidden textarea, and no key reaches the application again. The
  site holds focus itself and defines a tab order.
- **Kit dialogs and sheets belong to the window**, not to a region; the site draws its top bar
  and back link above the Kit's dialog layer so a showcase's dialog cannot trap the visitor.
- **GPUI API traps met:** `track_focus(&handle).tab_index(n)` ignores the index (make the handle
  itself a tab stop); `actions!` expands to `gpui::…` paths (alias `gpui_kit as gpui`); scroll
  containers created at one call site share an id unless each is given its own.
- **Kit defects reported, not worked around:** disabled states drawn like enabled ones
  (breadcrumb, stepper, accordion item, rating, number-input steppers, date and time fields
  taking focus), `DataTable`'s sort icon also selecting the column, step curves dropping the last
  value, uneven chart ticks, `Separator::label` not centred, `Button::loading` without an icon
  showing nothing, `Link` not focusable, OTP input without paste, slider without keyboard, a
  tooltip that survives its element scrolling away.

Not covered: Chrome and Firefox (headless Chromium delivers no pointer input to the canvas on the
build VM), a real input method, touch, the native window, and any replay of these checks: only
the pure logic gained unit tests.

## 13. Templates improved by Taillamp (2026-11-26)

Taillamp copies its shell, navigation, connection list, region states, table and detail panel
from here with `gpc template <id> --out`, adapting only words and starting widths. What it
improved after returning them came back first, so that a copy differs from its template only by
those adaptations:

- `app-shell`: the title bar and the status bar are views of their own, drawn as cached views of
  fixed height (the Kit's `TITLE_BAR_HEIGHT`, `STATUS_BAR_HEIGHT` = 28.5 px), and the panel
  bodies and the rail are cached too; the setters redraw only the bar they change. A frame in
  which only the main view changed redraws the main view and the frame's few elements (Taillamp
  measured about 0.4 ms per frame saved while a table scrolled). `StatusItem`, `ProductMark` and
  `Crumb` compare (`PartialEq`), so an application can skip unchanged updates.
- `empty-and-error-states`: one visual language for every state (an icon in a 40 px frame,
  muted except for an error, a one-line semibold title, one sentence, at most one action, the
  error's detail in a framed block with a heading and a copy button), and a `Loading` state with
  the Kit's spinner. `Empty` takes an optional action with its own icon, so it also says
  "nothing picked yet" without a button; the error's Retry is a primary button. A second
  showcase, `empty-and-error-states-loading`, shows the quiet states.
- `connection-list`: the list frame clips its children to a rectangle, not to its rounded
  corners, so the header's fill and the last row's hover fill round themselves to the frame's
  inner radius (`inner_radius`).
- `live-table`: column widths follow the font in use (the table measures the theme font's
  average advance at its text size once per font or rem change; every width function takes
  `advance`); `ColumnSpec::primary` marks the column read first, which gives width back only
  after the other text columns are at their minimums; and the frame is square (the table draws
  its own border; the Kit's rounded border did not clip the header fill).
- `nav-list`, `detail-panel`: unchanged.
- Template files must be `rustfmt`-clean: the `templates!` macro hides them from `cargo fmt`,
  and an application that formats its copy would otherwise see drift that is not an adaptation.
  `app-shell`, `connection-list` and `empty-and-error-states` were formatted with
  `rustfmt --edition 2024 <file>` (`nav-list` already was), which is how a template file is
  formatted.

## 14. Taillamp's look pass (2026-11-26)

Taillamp's design record (§19 there) refines its look here first. What changed:

- `live-table`: a column is never narrower than its header label, drawn or dragged; when the
  minimums do not fit, the table scrolls sideways. Widths are measured at the size the cells are
  drawn at (they were measured at the small size and came out 12.5% narrow, which cut headers).
  Rows are 2 rem high. A toned cell is a dot and body-coloured text; only the critical and the
  muted tone colour the text. `drag_minimum` is gone. The primary column keeps 24 characters of
  its content before the table scrolls: six columns (Namespace, Name as primary, Ready, Status,
  Restarts, Age) in 632 px fit at an advance of 6.5 px and scroll at wider ones, where the name
  column had been cut to 8 characters.
- `detail-panel`: `Detail::actions`, drawn in the header, reported as `DetailPanelEvent::Action`.
- `dashboard-page`: every part but the title is optional (meta line, periods, action, trend,
  breakdown, activity, a stat's change); a stat has `parts` (a toned dot, a count and a word
  each) and can be pressed (`DashboardPageEvent::StatActivated`). It serves an overview that has
  no previous period, as Taillamp's cluster overview.
- `code-view`: `focus` and `set_selection_focus`, for pairing with `find-bar` (the current match
  stays drawn while the keyboard is in the bar). `settings-page`: `SettingsPageEvent::Cancelled`.
- `app-shell`: `SearchTrigger`, `set_search` and `AppShellEvent::SearchRequested` (an
  input-shaped button in the middle of the title bar, key hint as `Kbd`); a side without panels
  has no column, handle or toggle (documented and tested; the behaviour existed).
- Five blocks returned as templates: `list-toolbar` (widths follow the font), `page-header`,
  `theme-menu`, `property-sheet` (sections as Kit `GroupBox`es over `DescriptionList` and `Tag`,
  two columns above 880 px), `code-view` (the Kit's editor, read-only, the language a parameter).
- The gallery's Kit build has no highlighter, so `code-view` shows plain text there; an
  application enables the Kit feature of its language.
- Not verified here: the new showcases were drawn (`gpc-render`), not exercised in a browser
  as §12 did for the others.

## 15. A calmer live-table (2026-11-27)

From Taillamp's owner looking at a real window (Taillamp's record §20): the table touched the
window's edge, stretched a short column across the spare width, and read like a spreadsheet.

- `INSET` (1.25 rem) is the first column's start and the last column's end; an application gives
  the bar above the table the same padding. The scrollbar draws inside it.
- Spare width goes to the primary column, up to its content; text the 360 px cap cuts is still
  given its content; what is left stays empty after the last column. A table without a primary
  column shares as before.
- `ColumnSpec::quiet` draws a column in the muted colour (it qualifies the row).
  `ColumnSpec::mark` is `ToneMark::Dot` or `ToneMark::Text`: with `Text` a toned cell has no
  dot; a warning or danger colours the text and sets it medium weight. For counts.
- `RowSource::note` is a muted, caption-size text after a cell's text (`12` and `(48s ago)`),
  counted in the column's content width (`cell_chars`).
- No dividers between header titles. The Kit's resize handle always draws one and cannot be
  styled for one table, so the table draws its own grip (a line on hover and while dragged) and
  feeds the drag to `drag_edge`; `dragged` is gone. The line under a row is lighter and runs
  between the insets; hover and selection fills run edge to edge.
- The file is 1,697 lines without its tests. Not verified: a drag with a real pointer (the
  showcase resizes through `resize_column`).

## 16. Q&A thread (2026-11-27)

From the harness app (`reoring/agent-harness`, `design/gate-thread.md`, a draft there): a person
asks an assistant about something that stays on the page, an answer takes minutes and comes from
several workers, and the thread sits in a column that holds other things. Its owner looked at
the first drawing of that in a real window and called it ugly; what was wrong, read there:

- the answer ran on into its evidence, which was three to four times its length;
- every earlier exchange was drawn whole, so the field to ask again was under all of them;
- the person's own words were the smallest text, the answer was drawn as a quotation, and a
  line about how the answer was made stood between the two.

The harness app draws its own thread (its toolkit layer is `gpui-base` without the Kit's
components, and that drawing is not built yet), so this template is the pattern, written against
the Kit, and the first drawing of that design. `chat-panel` is not it: a page that scrolls
itself, flat messages on two edges, a reply that streams, a prompt that turns into Stop.

### 16.1 Model

| Thing | What it is | Invariant |
|---|---|---|
| **Exchange** | One ask (text, when) and what came of it. The unit of the thread, with a stable `id` | Element ids and the open state are keyed by `id`, never by position |
| **Outcome** | `Working` (a line saying where it is, and its steps), `Answered` (an answer), `Unanswered` (why, and its steps) | Exactly one per exchange |
| **Answer** | Who, when, the text (Markdown), its sources, and how it was made (a summary line and the steps) | The text is what the person asked for: sources and process are under it, closed |
| **Source** | What the answer rests on: a sentence, optionally a label and the evidence behind it (a path, a quoted line) | The application decides what is a source; the template never cuts one out of the text |
| **Step** | One worker's part: a mark (waiting, working, done, failed), a name, a line, optionally what it was asked and the line it is on now | A step that opens something says so (`opens`); pressing it is an event |
| **Reading state** | Which exchanges, sources and processes are open | The newest exchange is open by default; what the person opened or folded stays so across `set_exchanges` while its `id` exists |

Times, counts and every sentence about state are the application's strings (rule 6: no clock).

### 16.2 Contract — `crates/gc-templates/src/qa_thread.rs`

`qa-thread`, "Q&A thread", `Block`, category "AI Chat". It has its own height (its content) and
does not scroll: the page's column scrolls it.

```rust
pub struct Exchange { pub id: u64, pub asked: SharedString, pub asked_at: SharedString, pub outcome: Outcome }
pub enum Outcome {
    Working { line: SharedString, steps: Vec<Step> },
    Answered(Answer),
    Unanswered { reason: SharedString, steps: Vec<Step> },
}
pub struct Answer {
    pub by: SharedString, pub at: SharedString,
    pub text: SharedString,            // Markdown
    pub sources: Vec<Source>,
    pub process: Option<Process>,
}
pub struct Process { pub summary: SharedString, pub steps: Vec<Step> }
pub struct Source { pub label: Option<SharedString>, pub text: SharedString, pub evidence: Option<SharedString> }
pub struct Step {
    pub id: SharedString, pub mark: StepMark, pub name: SharedString, pub line: SharedString,
    pub note: Option<SharedString>,    // what it was asked
    pub live: Option<SharedString>,    // the line it is on now, one line, replaced in place
    pub opens: bool,
}
pub enum StepMark { Waiting, Working, Done, Failed }

pub enum QaThreadEvent {
    Asked(SharedString),                               // the field is cleared
    StepActivated { exchange: u64, step: SharedString },
    ErrorDismissed,
}

impl QaThread {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self;
    pub fn set_exchanges(&mut self, exchanges: Vec<Exchange>, cx: &mut Context<Self>);
    pub fn set_heading(&mut self, heading: Option<SharedString>, cx: &mut Context<Self>);   // "Asked the reviewer · 4 of 6"
    pub fn set_inert(&mut self, why: Option<SharedString>, cx: &mut Context<Self>);         // nothing can be asked now, and why
    pub fn set_error(&mut self, error: Option<SharedString>, cx: &mut Context<Self>);       // a refused ask, under the field, with a dismiss
    pub fn set_prompt(&mut self, text: SharedString, window: &mut Window, cx: &mut Context<Self>);
    pub fn set_exchange_open(&mut self, id: u64, open: bool, cx: &mut Context<Self>);
    pub fn set_sources_open(&mut self, id: u64, open: bool, cx: &mut Context<Self>);
    pub fn set_process_open(&mut self, id: u64, open: bool, cx: &mut Context<Self>);
}
```

Free functions with unit tests (rule 7): which exchange is open by default (the last); whether
an exchange is open given the default and the person's choices; the reading state kept by
`set_exchanges` (choices for ids that are gone are dropped, a new newest exchange takes the
default without closing what was opened); the word a folded exchange ends with; the sources'
line (`1 source`, `9 sources`); the one line of an ask in a folded row; what the field submits.

### 16.3 Drawing

Top to bottom, in the theme's UI face; the mono face for times, the steps' lines and evidence.

- The heading, when set: caption size, muted.
- **A folded exchange**: one row, a button. Chevron, `asked_at` (mono, muted), the ask on one
  line cut with an ellipsis, the outcome's word at the trailing edge (muted). Pressed, it opens
  in place.
- **An open exchange**:
  - the ask: a block on the muted fill with the theme's radius and no border, `You <asked_at>`
    above the text at caption size; pressing its head folds the exchange. It is the only filled
    block of the thread: where an exchange begins is one mark, found while scrolling.
  - `Answered`: `<by> <at>` at caption size, muted; the text as Markdown (`TextView`,
    selectable) on the page's ground at the column's full width, with no rule beside it and no
    bubble. Under it two disclosures at caption size, muted, closed to start: the sources' line
    (absent without sources), and the process's summary (absent without a process). Sources
    open: a row each, the label (mono, muted) and the sentence, and under it the evidence in the
    mono face on the muted fill, wrapped. Process open: the steps.
  - `Working`: the line, muted, then the steps, open.
  - `Unanswered`: the reason in the warning colour, then the steps, open; a failed step's name
    and line in the danger colour.
- **A step**: its mark (a spinner while working; static under reduced motion as the Kit's is),
  its name in a fixed column, its line, wrapped; under it, muted and at caption size, the note
  and the live line (one line, cut). A step that `opens` is a button with a hover fill.
- **The field**: a Kit `Textarea` of one to six lines; under it a row with the key that asks
  (or, when `set_inert` gave one, the sentence saying why nothing can be asked) and Send at
  its end. The error under that, in the danger colour, with a dismiss.

Keys: in the field Enter breaks the line and the platform's secondary Enter (Cmd+Enter on
macOS, Ctrl+Enter elsewhere) asks; an ask can take minutes and may be counted, so it is never
sent by the key that ends a line. Every fold and disclosure is a focusable button (Enter and
Space), with its expanded state declared for assistive technology; the heading is a heading.

### 16.4 Showcases

Fixture: a reviewer asked about a configuration change (English; no clock, the times are
strings).

| id | Shows |
|---|---|
| `qa-thread` | Three earlier exchanges folded (one of them without an answer), the newest answered, its two disclosures closed, the field ready |
| `qa-thread-working` | The newest being answered: a step done, one working with its live line, one waiting; the field inert with its sentence |
| `qa-thread-sources` | The newest answered with its sources and its process open; an earlier exchange without an answer opened above it (the warning line, a failed step) |

### 16.5 Result

One designer wrote the template, its registration lines and the three showcases in the
worktree `x/qa-thread`; the primary wrote this section and the guide. Built as §16.2 names it,
with these differences:

- Send is under the field, not beside it: at 480 px a sentence does not fit beside a button
  that is beside the field (`chat-panel`'s footer has the same shape).
- The warning and danger colours, where they colour text, have 45 % of the text colour mixed
  in (`TONE_INK`): the Kit's plain warning on a light page measured about 2:1. Marks keep the
  pure colours.
- A dismissed error is hidden by the thread itself, then `ErrorDismissed` is emitted.
- `submission(text, inert)` takes the inert flag, so "nothing is asked while inert" is a unit
  test. The public types derive `Clone`, `Debug` and `PartialEq`; the three `set_*_open`
  methods ignore an id that is not in the thread.

Verified by the primary on the integrated worktree: `scripts/cargo.sh test -p gc-templates
--features views` (166 pass, 9 of them `qa_thread`'s), `scripts/check-templates.sh` (exit 0;
the copy is byte-identical to the template), `rustfmt --edition 2024 --check` on the four
files, `scripts/cargo.sh build -p gpc-render` without a warning, `gpc-render --list` naming the
three showcases, and `qa-thread-sources` drawn again (byte-identical to the designer's PNG).
The designer drew each showcase in light and dark, and `qa-thread` in `sorbet` (a 14 px
radius) and `terminal` (square, mono), and looked at all eight PNGs; the primary looked at
three (`qa-thread` light, `qa-thread-working` light, `qa-thread-sources` dark).

Not verified: anything behind a key or a press (a first-frame PNG shows none of it): the
secondary Enter asking and the plain one breaking the line, on macOS in particular; Tab, Enter
and Space on the folds, disclosures and steps; `StepActivated`; the reading state across
`set_exchanges` in a running window (unit-tested only); the declared roles read by an
accessibility client. Known: the Kit inserts the line break before it reports the key, so a
secondary Enter that asks nothing (a blank field, an inert thread) leaves a line break in the
field.

Found while building: worktrees that share one `target/` through a symlink compile each
other's `gc-templates` into `gc-gallery` (the two workspaces' crates have the same names and
versions), so a build can fail on another branch's template or leave another branch's
`gpc-render` in `target/debug`. Touching the worktree's own sources right before a build works
around it; a build that must be trusted needs a `target/` of its own.

## 17. A panel that shows an object, a dock, a log and a terminal (2026-11-27)

Taillamp's record §21 and §22: its side panel repeated the selected row, and it had nowhere to
show a log or a shell. The rule of that pass is this repository's: a part is looked for here
first (`gpc search`, `gpc component`, `gpc template`); what the Kit has is used, not drawn
again; what is missing and needs `gpui_kit` alone is a template or new vocabulary of one; what
needs another crate cannot be a template (rule 1) and is a crate an application links.

- `detail-panel`: `Group { title, count, body, more }` replaces `FieldGroup`; `Body` is `Fields`
  (the Kit's `DescriptionList`, as `property-sheet`), `Items` (a toned title, an aside, a note
  at the far end, a text cut after three lines: the one part the template draws itself) or
  `Chips` (Kit `Tag`s that copy themselves). `Field` gains `note` and `mark` with `live-table`'s
  meaning and `link` (a Kit link button, which takes the keyboard; the Kit's `Link` does not).
  `Detail` gains `commands` (worded buttons under the status line; a disabled one says why in
  its tooltip), `notice` (a Kit `Alert`) and `pending` (a Kit `Skeleton`). Sizes are rems: the
  label column 7.5 rem, a one-line field row 2 rem.
- `app-shell`: `Side::Bottom`, a region under the main region between the columns, in a Kit
  `v_resizable` with the main view; the rule of the other sides (no panels, no region), and
  the dragged height comes back when the side is filled again. The main view is always in
  that group, so opening the region does not move the main view's element state. The five
  earlier showcases render the same bytes.
- `log-view` (new, block): the lines of a log the application owns and replaces, on GPUI's
  `uniform_list`: a frame reads the lines in view and no others (a test counts them on a
  100,000-line source). Follow with `Jump to latest`, a time column, SGR colour for the lines
  in view (a pure parser; the sixteen colours are theme tokens), line selection and copy,
  marks for what the application found, a bar (source select, Follow, Time, Previous, Copy,
  find) and a notice. Lines do not wrap: one height is what makes the list virtual.
- `find-bar`: a second way to use it, for an application that searches itself (a text too
  large to hand over): the query goes out, what was found comes in, and next and previous are
  requests. What existing consumers do is unchanged.
- `gc-terminal` (new crate, the first part that is linked rather than copied): an emulator on
  `vt100` 0.18 that knows no GPUI and is `Send` (`feed`, `resize`, `scroll`, `screen() ->
  Arc<Screen>`, pure `key_bytes` and `paste_bytes`), and `TerminalView`, which draws a screen
  it is given on a cell grid and reports input, its size in cells, scroll requests and copies.
  An application feeds the emulator off the UI thread and hands over finished screens. Box
  drawing and block characters are rectangles, so lines join. It builds for wasm32. Not done:
  mouse reporting, answers to device queries, input-method composition.
- Templates are also checked under the lints of the application that copies them (Taillamp's
  profile: six arguments, 120 lines and complexity 25 per function, Clippy's defaults denied):
  a copy may not be changed, so a lint it fails is fixed here.
- Not verified: none of the new showcases was exercised in a browser as §12 did (a click, a
  drag, the wheel, typing in the terminal); they were drawn in the Taillamp theme, light and
  dark, and in two other themes, and looked at.

## 18. GPUI Kit 0.11.0 (2026-11-29)

`gpui-kit` goes from `=0.8.0` to `=0.11.0` (GPUI `gpui-pre` 0.3.9 → 0.3.14), together with
`/workspace/amethyst`, so the accessibility work of §19 starts from the Kit's current tree.

What the release changed for this repository:

- **The host OS is a run-time fact.** `Keystroke::parse` takes a `&'static str` and no longer
  understands `secondary-`; `KeyBinding::new("secondary-…")` compiles and panics.
  `Keystroke::parse_with_os(source, cx.platform_info().os)` and `KeyBinding::load(…, cx)`
  resolve it, and `Modifiers::secondary` takes the `App`. Templates that parse a chord take the
  OS as an argument (`log_view::key_command`, `app_shell`'s key hint), so their pure logic still
  has tests for both spellings; `welcome_page::bind_keys` and the `tooltip-triggers`, `kbd-keys`
  and `shortcuts-page` showcases ask the `App`.
- **Every `Element` is an `IntoElement` through a blanket impl**, so `TextView` and `ContextMenu`
  lost the implementation the catalog found them by. The rule of §5 A gained `Element`. The
  catalog has 174 components (161 `element`, 13 `view`): the 173 of 0.8.0 and `SpeechIndicator`.
- `gpui-kit/test-support` resolves, so `gc-showcase/headless` is that feature (§3.2), and the
  tree no longer pulls `xattr`, so the `libc <= 0.2.189` pin is gone.
- `WindowBounds::centered` takes the display first; `ScrollWheelEvent` and `on_scroll_wheel`
  are `ScrollEvent` and `on_scroll`.

What was looked at: every showcase (154) was drawn off screen with both releases and compared.
94 are the same bytes. Of the 60 that differ, one was a defect and is fixed: a vertical `Slider`
in a column of content height has no height since the layout engine changed (taffy 0.13 →
0.15: `flex_1` in an unsized column), so `slider-values` gives it `flex_none`. The others are
the releases' own changes:

- text breaks after `/` and `-` instead of before them or inside a word (UAX #14 line breaking),
  which moves the lines under a wrapped title in `detail-panel`, `connection-list`,
  `property-sheet` and `qa-thread`;
- `Separator::label` is centred (reported in §12);
- `live-table`'s own line under a row runs between the insets of the whole table, not of the
  columns' width;
- a `ProgressCircle`'s arc ends round, and dialogs, charts and tables differ by anti-aliasing
  only (no pixel differs by more than 16 levels).

Not verified: the wasm site was built, not opened, so whether the Enter-twice defect of §12 is
still in `gpui-pre-web` 0.3.14 is unknown and `WebRoot`'s remedy stays; no showcase was
exercised by hand; dark mode and the theme packs were not compared.

A worktree that shares `target/` with a checkout on another Kit release can link the other's
unit: Cargo names a workspace crate's artifacts by its path inside the workspace, and a source
file older than the artifact counts as fresh. `gpc-render` built in the 0.8.0 checkout during
this upgrade answered `kit: 0.11.0` from the upgraded `gc-contract`. Give a worktree its own
`target/` while it is on a different release.

## 19. Drive: reading and operating a window (design, 2026-11-29)

Goal: an agent reads what a GPUI window offers and operates it by meaning, without pixels and
without the person's pointer. It is the third thing a command can do with a showcase (find,
see, **use**), and the first thing this repository offers an application at run time: the same
contract reaches a showcase mounted off screen and a running application that lets it in
(`/workspace/amethyst` is the first). The idea is UI SDK's "connect an agent"
(https://ui-sdk.dev/docs/agents/connect-an-agent: `snapshot`, `act`); its "behaviours" layer is
not part of this design.

Status: design. Nothing of this section is built except the proof in §19.1.

### 19.1 What it rests on (proved 2026-11-27, `out/ax-poc`, Kit 0.11.0)

- GPUI already builds the tree: AccessKit nodes from every element with an id and a role, with
  name, value, state, bounds and the actions it accepts. It builds it only while a platform
  adapter is active. A headless window has no adapter (`is_a11y_active() == false`,
  `debug_a11y_tree_json() == None`), and on wasm the code is compiled out.
- 36 added lines in `gpui-pre` (three public functions on `Window`: attach an in-process
  client, read the last frame's `TreeUpdate`, deliver an `ActionRequest` as an adapter does)
  make the tree available to code in the same process. With them a headless window gave seven
  nodes for a form of five controls, and `Click` on a `Switch`, a Kit `Button` and a plain
  `div` with a role, and `SetValue` on an `Input`, each changed the application's own state.
- Pointer and key input need nothing new: `Window::dispatch_event` and
  `Window::dispatch_keystroke` are public without `test-support`, and a node carries its bounds.
- The Kit's own test queries (`gpui_kit::test`) see only elements that called
  `.test_support()`: the Kit's controls, not a template's `div().role(…)`. They need
  `test-support`. The contract therefore reads AccessKit and nothing else.

### 19.2 Domain model

| Entity | Owner | Meaning | Invariants |
|---|---|---|---|
| **Surface** | its host | One window whose meaning can be read: a showcase mounted off screen, or a window of a running application. | Has an id unique in its host, a title and a size. Offers a tree only on a native target with accessibility enabled. |
| **Node** | the application, through GPUI (`role`, `aria_*`, `accessibility_id`) and the Kit | One control or piece of text as assistive technology sees it. | Derived from one AccessKit node; nothing here writes one. `ref` is stable while the element keeps its GPUI identity, and means nothing in another process. `id` is the author's `accessibility_id`, unique in a surface. |
| **Snapshot** | `gc-drive` | The nodes of one drawn frame, as a tree, with the focus. | Immutable. Never older than the last step. |
| **Target** | the caller | How a step names a node: by `ref`, by `id`, or by `name` with an optional `role`; optionally `within` another target. | Resolves to exactly one node or fails; never to the first of several. |
| **Step** | the caller | One thing to do. *Semantic*: an action the node offers (`press`, `focus`, `setValue`, `increment`, `decrement`, `expand`, `collapse`, `scrollIntoView`). *Input*: what a hand does (`key`, `type`, `click`, `hover`, `scroll`, `drag`). *Control*: `wait`, `expect`. | A semantic step is refused unless the node lists the action. Steps run in order; the first failure stops the run and earlier steps stay done. |
| **Policy** | the surface's host | Says whether a step may run on a surface. | Asked before every step, with the resolved node. Read access and each step class are separate grants. An application grants nothing by default. |
| **Driver** | `gc-drive` | Reads a snapshot, resolves a target, asks the policy, delivers the step. | Knows no showcase, no transport, no frame loop. |
| **Host** (§2) | `gc-drive-headless`, an application | Owns the window and its frames: it lets the driver deliver a step, draws until the window is quiet, then lets the driver read. | The headless host mounts a fresh showcase per command; nothing survives the process. |
| **Transport** | `gc-drive-socket` (first) | Carries a request to the driver of a running application and the answer back. | Carries the wire contract unchanged. Off unless the application starts it. |

Vocabulary: Host, Showcase and Command are §2's. A Node's `role`, `name` and `id` are
AccessKit's role, label and author id; `/workspace/amethyst/crates/amethyst-gpui/src/ax.rs`
already writes them with one vocabulary and dotted ids, and needs no second one for this.

### 19.3 Wire contract (additions to `gc-contract`, append-only)

`ResponseType`: `snapshot`, `act`, `surface.list` (the windows of a running application).

```jsonc
// snapshot
{ "surface": { "kind": "showcase", "id": "settings-page", "title": "Settings page", "width": 960, "height": 640 },
  "focus": "n1f0c",                       // ref of the focused node, when one has the focus
  "root": {
    "ref": "n0", "role": "window", "name": "Settings page",
    "children": [
      { "ref": "n1f0c", "role": "textInput", "name": "Project name", "id": "settings.name",
        "value": "Apollo", "actions": ["focus", "setValue"], "bounds": [24, 80, 320, 32] },
      { "ref": "n88a1", "role": "switch", "name": "Wi-Fi", "toggled": "false",
        "actions": ["press", "focus"], "bounds": [24, 128, 96, 24] } ] },
  "issues": [ { "code": "unnamed", "ref": "n7c2e", "message": "button offers press but has no name" } ] }

// act
{ "surface": { … },
  "steps": [ { "do": "setValue", "node": { "ref": "n1f0c", "role": "textInput", "name": "Project name", "value": "Atlas", … } } ],
  "snapshot": { … },                      // the surface after the last step, same shape and scope as snapshot
  "render": { … } }                       // `RenderData`, only when a picture was asked for
```

- `role` is AccessKit's role name in lower camel case; the set is open. `name`, `id`, `value`,
  `description`, `placeholder`, `toggled` (`true` / `false` / `mixed`), `selected`, `expanded`,
  `disabled`, `numeric { value, min, max, step }`, `level`, `bounds` (`[x, y, width, height]` in
  logical pixels) and `children` are present only when the node has them.
- `actions` is a closed, append-only set: `press` (AccessKit `Click`: the control's own
  action), `focus`, `setValue`, `increment`, `decrement`, `expand`, `collapse`,
  `scrollIntoView`.
- `issues` is what the tree itself shows to be undrivable: `unnamed` (a node that offers
  `press` or `setValue` and has no name), `duplicateId` (one `id` on two nodes), `inert` (a
  control role that offers no action and is not disabled). A snapshot is therefore also an
  accessibility check.
- A step is `{ "do": <kind>, … }`:

  | `do` | Fields | Does |
  |---|---|---|
  | `press` `focus` `increment` `decrement` `expand` `collapse` `scrollIntoView` | `target` | Delivers that action to the node. |
  | `setValue` | `target`, `value` (string or number) | Replaces the value. |
  | `key` | `keys` (GPUI syntax, `secondary-` allowed, a sequence separated by spaces) | Keystrokes to the focus. |
  | `type` | `text` | Text to the focus, as an input method commits it. |
  | `click` | `target`, `button?` (`left`), `count?` (1), `modifiers?` (GPUI syntax: `shift`, `secondary-shift`) | A pointer press and release at the node's centre. |
  | `hover` | `target` | Moves the pointer there. |
  | `scroll` | `target`, `dx`, `dy` | A wheel event over the node. |
  | `drag` | `from`, `to` (targets) | Press at one centre, move, release at the other. |
  | `wait` | `ms` | Lets time pass (simulated off screen): a tooltip's delay, a debounce. |
  | `expect` | `target`, then any of `absent`, `name`, `value`, `toggled`, `selected`, `expanded`, `disabled`, `focused` | Fails unless the node reads so. A file of steps that ends in `expect` is a replayable check. |

- A target is `{ "ref": … }`, `{ "id": … }` or `{ "name": …, "role"?: … }`, each with an optional
  `"within": <target>`. A name matches exactly, or failing that without regard to case.
- `ErrorCode`: `ERR_DRIVE_UNAVAILABLE` (the surface has no tree: accessibility is off, or the
  target is wasm), `ERR_UNKNOWN_SURFACE` (no application answers, or it has no such window),
  `ERR_TARGET_NOT_FOUND`, `ERR_TARGET_AMBIGUOUS` (suggestions are the candidates),
  `ERR_ACTION_UNSUPPORTED` (suggestions are the actions the node does offer),
  `ERR_ACTION_DENIED` (the policy; the message is its reason), `ERR_EXPECTATION_FAILED` (the
  message says what was read), `ERR_NOT_SETTLED` (the window kept drawing). A failed step is an
  `ErrorEnvelope` whose message starts with the step's index; steps before it stay done.
- A request to a running application is one of `{ "op": "surfaces" }`,
  `{ "op": "snapshot", "surface"?, "scope"? }` and `{ "op": "act", "surface"?, "steps", "scope"? }`,
  one JSON document per line; the answer is one line, the `Envelope` or `ErrorEnvelope` the
  command would print (`gc_drive::answer_line`). `scope` is
  `{ "within"?: <target>, "interactive"?: bool }`: the subtree to return, and whether to leave
  out nodes that offer no action and name nothing.

What a snapshot returns is text from the page and can be something a person wrote. Command
descriptions and tool descriptions say to treat it as data. The Kit does not publish the value
of a password field.

### 19.4 The commands

Two external commands (§3.3), so `gpc` stays free of GPUI and `gpc manifest` finds them:

- `gpc snapshot <showcase> [--theme light|dark] [--pack <id>] [--within <target>] [--interactive] [--json]`
- `gpc act <showcase> (--step <json>)… | --steps <file|-> [--render <png>] [--theme …] [--pack …] [--within …] [--interactive] [--json]`
- Either takes `--app <app-id> [--window <id>]` in place of `<showcase>` and then talks to a
  running application over the transport; `gpc snapshot --app <app-id> --list` lists its
  windows. `--theme`, `--pack` and `--render` belong to a showcase only.

Without `--json` a snapshot is an outline, one node per line, which is what an agent greps:

```
window "Settings page"
  textInput "Project name" #settings.name = "Apollo" [focus setValue] @n1f0c
  switch "Wi-Fi" off [press focus] @n88a1
```

Off screen every command starts from the showcase's first frame, so a flow is one `act` with
several steps, and `--render` gives the picture of the state the steps left.

### 19.5 Crates and ownership

| Path | Contents | Depends on |
|---|---|---|
| `vendor/gpui-pre/**`, `vendor/gpui-pre.patch`, `scripts/vendor-gpui.sh` | `gpui-pre` as published, plus the additions of §19.1 marked `GPC:`. The patch file is the record; the script fetches the release the Kit pins, applies the patch and fails when it does not apply. Root `Cargo.toml`: `[patch.crates-io] gpui-pre = { path = "vendor/gpui-pre" }`. | — |
| `crates/gc-contract` | §19.3. | — |
| `crates/gc-drive` (new; the second crate an application links, after `gc-terminal`) | The driver: `TreeUpdate` → `SnapshotData`, issues, target resolution, `Policy`, delivery of one step; and `Bridge`, which answers a request against the windows of a running application on its foreground thread. The only code that calls the three added functions. | `gc-contract`, `gpui-kit` |
| `crates/gc-render` | Gains `Session`: open a showcase off screen with a theme, draw until quiet, give the window to a caller, read back a PNG. `render` becomes open, settle, capture. Nothing else changes. | as today |
| `crates/gc-drive-headless` (new) | The off-screen host and the two commands' whole CLI: `snapshot_main_with(registry, themes)`, `act_main_with(registry, themes)`, their `describe()`. Without `--app` it uses a `Session`; with it, the transport's client. | `gc-drive`, `gc-render`, `gc-drive-socket` |
| `crates/gpc-drive` (new; two binaries, `gpc-snapshot` and `gpc-act`, each one line as `gpc-render`'s) | Names the registry: `gc_gallery::all`. | `gc-drive-headless`, `gc-gallery`, `gc-themes` |
| `crates/gc-drive-socket` (new) | The first transport. Server (feature `server`): a Unix socket `<socket dir>/<app-id>.<pid>.sock` (mode 0600), one thread that reads a line and hands the request to the `Bridge` on the foreground thread, one request at a time. Client: finds the sockets of an app id, sends one request, returns the answer. The socket directory is `$XDG_RUNTIME_DIR/gpc`, else `gpc-<uid>` in the temporary directory; it is the user's alone (0700), and neither half uses one that belongs to someone else or that others can enter: a socket found there would otherwise be trusted as the application. | `gc-contract`; the server half also `gc-drive` |

```
gpc-snapshot, gpc-act ──> gc-drive-headless ──> gc-render [Session] ──> gc-showcase
                                            ├─> gc-drive ──> gc-contract, gpui-kit (patched gpui-pre)
                                            └─> gc-drive-socket [client]
an application ──> gc-drive [Bridge, Policy] <── gc-drive-socket [server]
```

Contracts the slices honour:

```rust
// gc-drive (authoritative: crates/gc-drive/src/{lib,driver,policy,bridge,answer}.rs)
pub struct Driver { /* the attached window's client and its policy */ }
impl Driver {
    /// Marks an in-process client on the window, so the next frame builds the tree.
    pub fn attach(window: &mut Window, policy: Rc<dyn Policy>) -> Result<Driver, GpcError>;   // ERR_DRIVE_UNAVAILABLE
    /// The last drawn frame. The host draws before it calls this.
    pub fn snapshot(&self, surface: &SurfaceInfo, scope: &Scope, window: &Window) -> Result<SnapshotData, GpcError>;
    /// Resolves, asks the policy at phase 0, delivers the step's `phase`-th move. Draws nothing.
    pub fn perform(&mut self, step: &Step, phase: u32, surface: &SurfaceInfo, window: &mut Window, cx: &mut App) -> Result<Next, GpcError>;
    /// The addressed node, read after the window settled.
    pub fn outcome(&self, index: usize, step: &Step, node: Option<&str>, window: &Window) -> StepOutcome;
    pub fn detach(self, window: &mut Window);
}
/// What the host does next: draw and call `perform` with the next phase (a `click` or a `drag`
/// needs a frame between its moves); let time pass and draw; or draw, the step is done.
pub enum Next { Again, Wait(Duration), Done { node: Option<String> } }
pub trait Policy {
    fn read(&self, surface: &SurfaceInfo) -> Decision;
    fn step(&self, surface: &SurfaceInfo, step: &Step, node: Option<&Node>) -> Decision;   // Allow | Deny(reason)
}
pub struct AllowAll;        // showcases, test instances
pub struct ReadOnly;        // snapshots, `wait` and `expect`; nothing is delivered
/// For an application: answers one request. Finds the window, attaches, and after each step
/// waits for the window's next frame before it goes on.
pub struct Bridge { /* app id, policy */ }
impl Bridge {
    pub fn new(app_id: impl Into<String>, policy: impl Policy + 'static) -> Bridge;
    pub async fn handle(&self, request: DriveRequest, cx: &mut AsyncApp) -> Result<DriveAnswer, GpcError>;
}
pub enum DriveAnswer { Surfaces(SurfaceListData), Snapshot(SnapshotData), Act(ActData) }
pub fn answer_line(answer: Result<DriveAnswer, GpcError>) -> String;

// gc-drive-socket (authoritative: crates/gc-drive-socket/src/lib.rs)
/// `app` is `<app-id>` or `<app-id>.<pid>`; returns the answer's line.
pub fn request(app: &str, request: &DriveRequest) -> Result<String, GpcError>;   // ERR_UNKNOWN_SURFACE
#[cfg(feature = "server")]
pub fn serve(bridge: gc_drive::Bridge, cx: &mut App) -> Result<Serving, GpcError>;   // drop `Serving` to stop

// gc-render
pub struct Session { /* HeadlessAppContext, window */ }
impl Session {
    /// Without a renderer: reading and operating a showcase needs no GPU adapter.
    pub fn open(showcase: &Showcase, theme: ThemeChoice, pack: &RenderPack<'_>) -> Result<Session, GpcError>;
    /// With one, for `capture`. GPUI fixes a headless window's renderer when the window opens.
    pub fn open_for_capture(showcase: &Showcase, theme: ThemeChoice, pack: &RenderPack<'_>) -> Result<Session, GpcError>;   // ERR_RENDER_UNAVAILABLE
    pub fn settle(&mut self) -> Result<(), GpcError>;                    // ERR_NOT_SETTLED / ERR_RENDER_FAILED
    pub fn advance(&mut self, by: Duration);
    pub fn update<R>(&mut self, f: impl FnOnce(&mut Window, &mut App) -> R) -> Result<R, GpcError>;
    pub fn capture(&mut self, out: &Path) -> Result<RenderData, GpcError>;
}
```

The loop is the host's and is the same sentence in both: for each step, `perform` and draw
until quiet, again while it answers `Again`; after the last, `snapshot`. Off screen "draw until
quiet" is `Session::settle`; in an application it is the window's next frame. A transport other
than the socket (a tool of an application's own MCP server, a named pipe on Windows) is another
adapter over `Bridge::handle` and `answer_line` and changes nothing above.

### 19.6 An application that lets an agent in

```toml
[dependencies]
gc-drive = { git = "https://github.com/reoring/gpui-components", rev = "…" }   # re-exports gc_contract for a Policy
gc-drive-socket = { git = "https://github.com/reoring/gpui-components", rev = "…", features = ["server"] }
[patch.crates-io]
gpui-pre = { git = "https://github.com/reoring/gpui-components", rev = "…" }   # same rev
```

```rust
// once, at start, only when the person or the test harness asked for it
let bridge = gc_drive::Bridge::new("amethyst", policy);
let serving = gc_drive_socket::serve(bridge, cx)?;   // keep it; dropping it stops listening
```

- It is off unless the application starts it; there is no listener on the network, and the
  socket is the user's own. Any process of the same user can connect: the policy, not the
  socket, is what limits an agent.
- The policy is the application's. `ReadOnly` lets an agent look. An application that lets an
  agent act decides per step from the node (`id`, role) and the step: amethyst's `editor`
  `setValue` already asks its own permission check, and stays the place that does.
- The tree is built only while a client is attached, so an application pays for it only while
  it is being driven; values that cost by their size stay gated on `Window::is_a11y_active`.
- Input steps (`key`, `click`, …) reach the application's window, not the person's pointer or
  keyboard, but they do move hover and focus inside the window. They are their own grant.
- An application that writes its tree as amethyst does (`ax.rs`: every control a node with a
  name and a dotted id, every key-only action a stand-in control) needs nothing more; one that
  does not finds out from `issues`.

### 19.7 Slices

Prerequisite, by the primary, in one commit (done on `x/drive`): `vendor/gpui-pre` with the
patch file and the script, the root `[patch]`, the `gc-contract` types and codes of §19.3, and
the new crates with the signatures of §19.5 and no bodies. All manifests and `Cargo.lock` stay
the primary's: a slice that needs a dependency asks.

| Slice | Owns | Result |
|---|---|---|
| D1 driver | `crates/gc-drive/**` except `bridge.rs` | `attach`, `snapshot`, `perform`, `outcome`, issues. Tree reading, target resolution and issues are pure functions over a `TreeUpdate` and are tested without a window. |
| D2 off-screen host | `crates/gc-render/**` (`Session`), `crates/gc-drive-headless/**` | `gpc snapshot <showcase>` and `gpc act <showcase>` end to end, with `--render`, and `--app` through `gc_drive_socket::request`. `gpc render` draws the same bytes as before. |
| D3 application | `crates/gc-drive/src/bridge.rs`, `crates/gc-drive-socket/**`, `crates/gc-gallery/src/bin/gpc-gallery.rs` | `gpc-gallery <showcase> --drive` serves its window; `gpc snapshot --app gpc-gallery` and `gpc act --app gpc-gallery` reach it under Xvfb on the build VM. |
| D4 amethyst | `/workspace/amethyst` (its own record) | A setting that starts the bridge with amethyst's policy; `gpc snapshot --app amethyst` reads the window `agent-desktop` reads today, on Linux as well. After D3. |
| D5 checks and guide | `scripts/check-drive.sh`, `crates/gc-gallery/drives/**`, `docs/guide/05-drive.md` | Every showcase gives a snapshot; its issues are listed, not yet a failure. Step files with `expect` for the templates replace what §12 checked by hand. After D2. |

D1, D2 and D3 start together against the signatures; the commands and the bridge work end to
end once D1's bodies are in.

Built on `x/drive` (2026-11-29): the prerequisite and D1–D3. `scripts/check-drive.sh` runs both
halves end to end on the build VM (the application half under `xvfb-run`): a snapshot, an
outline, five steps with `expect` between them against `switch-states`, the same against
`gpc-gallery switch-states --drive` over the socket, state kept from one request to the next,
and the two error paths. What it found that the design did not say:

- GPUI fixes a headless window's renderer when the window opens, so `Session` has two
  constructors; a snapshot's text and bounds are the same with and without a renderer.
- In a running window, GPUI runs `on_next_frame` callbacks before it draws. The bridge
  therefore waits for the callback after a forced draw; that one frame holds whatever a
  handler changed synchronously, not what a task it spawned changes later. A step followed by
  `wait` or `expect` on the same request is how a caller covers that. A window that draws no
  frame within five seconds (minimised, occluded on some platforms) answers `ERR_NOT_SETTLED`.
- On Linux a GPUI window reports an empty title, so a `surface.list` names windows by id only.
- Not yet built: D4 (amethyst), and D5's sweep of every showcase, step files and guide.

### 19.8 Deviations and open points

- §1 listed accessibility-tree dumps and an MCP server as non-goals of the prototype. The first
  is this section. The second still is: an application's own MCP server can offer
  `Bridge::handle` as tools.
- The repository now vendors a GPUI crate. The cost is one script run per Kit upgrade and a
  rebuild of everything GPUI. The additions are to be proposed upstream, with the report
  beside the patch (`vendor/UPSTREAM-in-process-a11y-client.md`; the crate names
  zed-industries/zed as its repository; who accepts a change to `gpui-pre` is not yet known).
  When a release has an equivalent, `vendor/` goes and only `gc-drive`'s three calls change.
- A template still imports `std` and `gpui_kit` only (§9 rule 1): nothing a template uses is
  in the additions.
- The web site cannot be driven: GPUI builds no tree on wasm.
- A row a virtual list does not draw has no node. `scroll` reaches it by hand; a way to ask a
  list for what it holds (UI SDK's `query`) needs a port per list component and is not designed.
- `Policy` answers at once. An application that wants a person to confirm a step shows its
  own dialog and denies meanwhile; a pending answer is not in the contract.
- Windows has no transport yet (a named-pipe adapter).
- A handler cannot tell an agent's step from a person's. UI SDK passes `source: "agent"`; here
  the policy sits in front of the step instead.
- `ref`s are AccessKit node ids, hashes of GPUI's element path. They are the same from one run
  of a showcase to the next only as long as GPUI allocates entity ids in the same order; step
  files name nodes by `id` or `name`.

### 19.9 What the first sweep found (2026-11-29, D5)

`scripts/check-drive.sh` now also takes a snapshot of every showcase (154, none fails) and
replays the 31 step files of `crates/gc-gallery/drives/`. The guide is `docs/guide/05-drive.md`.
The sweep lists 220 issues in 37 showcases (187 `unnamed`, 33 `inert`); they are reported, not
a failure. Flows that could not be written, by owner:

- **Contract**: `expect` has no predicate for `numeric`, so a slider's `increment` (40 → 41 in
  `numeric.value`) cannot be asserted. To add: `numeric` in `Expected`.
- **Kit**: the options of an open `Select` are `listItem` nodes without names; several popup
  triggers (the theme menu, `More options`) offer only `focus`; a tab's close button has a
  description and no name; table headers appear twice under one name.
- **Templates and showcases**: `shortcuts-page`'s rows and `welcome-page`'s provider cards are
  clickable `div`s without a role; `log-view` gives one `log` node without its lines;
  `qa-thread`'s source groups give their summary, not the evidence; showcases report what an
  event did as plain text outside the tree.
- **Not explained**: `app-shell`'s title-bar and status-bar controls carry `aria_label`s in the
  source and are absent from the tree. Those bars are cached views; whether a cached view
  keeps its nodes is not established.
- **By design**: rows a virtual list does not draw (`live-table-100k` gives 17), and a `press`
  on a node scrolled out of the window when the control has only a pointer handler.

## 20. A cell that is a link (2026-11-29)

Taillamp's lists hold values that name other objects (the node a pod runs on, its namespace),
and a person follows them from the list. A cell of `live-table` can now be a link. The same
change is on `taillamp/kit-0.8` (Kit 0.8.0), which Taillamp copies; the two `live_table.rs`
differ only in a test closure that Kit 0.11's `Keystroke::parse` (`&'static str`) forces.

- **API.** `RowSource::link(&self, row: usize, column: usize) -> bool`, `false` by default, so
  existing sources do not change. Like every per-cell method it is called for rows in view only
  (a key reads the selected row's links only while that row is in view); it answers a flag and
  allocates nothing. A cell without text is never a link.
  `LiveTableEvent::LinkActivated { id: SharedString, column: usize }` names the
  row and the column. The logic is two free functions with tests: `link_event(row, column,
  rows) -> Option<LiveTableEvent>` (what a click on a link emits) and `walk_link(rows, (row,
  columns), from: Option<usize>, forward: bool) -> Option<usize>` (where Right and Left take a
  walk).
- **Look.** The cell's text gets the Kit `Link` treatment: `theme.link`, an underline in the
  link colour at half opacity, `theme.link_hover` on hover, and a hand cursor. A tone's colour,
  or a quiet column's muted one, replaces the link colour but keeps the underline, so a quiet
  column's link still reads as a link. The Kit's `Link` element itself is not used: it has no
  role and no keyboard path. The text carries `Role::Link` and its own text as its name, as
  the Kit's link button does; a snapshot shows `link "worker-7f2kq" [press]` under each row.
- **Pointer.** Only the text is the link: it is its own element, as wide as the text. It stops
  the mouse-down, so the row under it gets no click: no selection, no activation and no double
  click. A click beside the text is a click on the row.
- **Keys.** Right and Left walk the selected row's links. They are the keys the Kit's table
  binds to `SelectNextColumn` and `SelectPrevColumn` (Kit 0.8 also binds Tab and Shift-Tab),
  which did nothing useful in a table without column selection. The table takes both actions
  in the capture phase, before the Kit's table. It lets them through when the walk is on the
  row and the key would not move it: Left, a row without links, or a selected row scrolled out
  of view. Right stops on the last link; Left from the first link goes back to the row. Enter
  activates the walked link (`LinkActivated`) instead of the row. With no walk, with the row
  out of view, or when new rows have removed the walked link, Enter activates the row as
  before. Moving the selection, or columns with other titles (`set_columns`), end the walk, so
  Enter never asks the source about a column that is gone. The walked link
  carries the Kit's focus ring (`ThemeStyled::focus_ring_style`) on a slot around the text;
  the text clips its own overflow, so the ring cannot go on the text itself.
- **Showcase.** `live-table-links` shows the pods of `live-table-pods-beside-panel` with a Node
  column. Node and the quiet Namespace are links, and the line under the table names the link
  last activated. `crates/gc-gallery/drives/live-table-links.json` replays a pointer click and
  an accessibility `press` on links and checks that the selected row did not change. On both
  branches, in light and dark with Taillamp's theme, the thirteen other `live-table` showcases
  render the same bytes as before.
- **Size.** Without its tests the file is 1,699 lines; it was 1,697 before. The module
  documentation and the item documentation that repeated it were tightened to make room, and
  `Advance::width()` and `Rows::is_last` were folded into their callers.
- **Verified with Drive** (off screen; input goes through `Window::dispatch_event` and
  `dispatch_keystroke`):
  - a click on a link opened it and left the selection where it was;
  - `right` drew the ring on the first link;
  - `right right right enter` opened the last link;
  - `right left enter down` opened no link and moved the selection;
  - after `right down up` no ring was drawn;
  - an accessibility `press` opened a link.
- **Not verified.** Nothing was tested with a real pointer: the hover colour, the hand cursor,
  a double click on a link, and a press that starts on a link and is released beside it. A
  screen reader was not tried. On Kit 0.8 the showcase was drawn but not driven, because that
  branch has no Drive.

## 21. Property-sheet rows that read as more than text (2026-11-29)

Taillamp shows on an object's page the values its kind reads from the object (a service
account, a QoS class, a strategy) among the Metadata rows, and a container's ports under its
image. A row of `property-sheet` could only be text. It now has three more fields; the same
change is on `taillamp/kit-0.8`, and the two `property_sheet.rs` are identical.

- **API.** `Row::tone: Option<Tone>`, `Row::link: bool` and `Row::below: SharedString`, all
  empty by default, so existing rows do not change. A toned row is a dot and its word, drawn as
  a toned cell of `Body::Table` is. A linked row's value is the Kit's `Link` (as `Body::Links`
  draws one) and a press emits the existing `PropertySheetEvent::LinkActivated { section,
  index }` with the row's index; a link shows no tone, and an empty value is never a link
  (`opens`, tested). `below` is a quiet line under the value and the secondary text: the
  caption size, the muted colour, wrapping. It counts as a line in `section_weight`, so the
  split into two columns follows it (tested).
- **Showcase.** `property-sheet-values`: an object's Details with a success and a warning row,
  three links (two objects, one address) and a plain row, then Containers whose first entry has
  `Ports 8080, 9090` under its image. The line under the sheet names the row a link opened.
- **Unchanged.** `property-sheet` and `property-sheet-minimal` render the same bytes as before,
  light and dark, with the built-in theme and with `slate` (Kit 0.8), with `slate` (Kit 0.11).
- **Not verified.** The links were not pressed with a pointer or through Drive; the event is
  the one `Body::Links` already emits, built from the row's index.

## 22. A property sheet with a thousand rows (2026-11-30)

Taillamp's Overview of a pod with 1,430 containers took 60–80 ms per frame on Kit 0.11
(about 600 ms on Kit 0.8). The sheet drew every row of the Containers section on every frame.
Without its Containers section the same page took 1.2 ms.
`property-sheet` now draws a long Rows body in a window. The API is unchanged.

- **Rule.** A `Body::Rows` longer than `WINDOW_FROM` (64) rows is drawn whole once. Each row's
  label and value note where they sat while they prepaint (`ElementExt::on_prepaint`), which
  measures every row. After that the body is a `canvas` with the measured height. While it
  prepaints, the canvas reads the clip of that moment (`Window::content_mask`) and picks the
  rows that reach into it (`rows_in`, tested). It lays each of them out on its own, at the body's
  width, as a one-row `DescriptionList`, and prepaints it at its measured top, the way GPUI's
  `list` places items (`layout_as_root`, `prepaint_at`). The scroll range, the scrollbar and
  everything after the body sit where they did, and the rows in view are those of the frame
  being drawn. A body shorter than that, and every other body, is drawn as before.
- **When it draws whole again.** When the section changes (an equal section keeps its measure
  across `set_sections`), when the window's width or the rem size changes, or when the sheet
  switches between one and two columns. Each of these is known at render time and costs one
  frame as long as before.
- **Measured again in place.** When the body's width changes for another reason (something
  beside the sheet changed its width), or a row lays out at another height than measured (by
  more than 0.01 px), the canvas lays out every row on its own that frame and stacks them by
  the measured gap (`stack`, tested). The rows in view are drawn right in that frame. The
  height of the body, and what follows it, catch up on the next frame, which the canvas asks
  for.
- **First version (`ea31168`, same day).** That version picked its rows at render time, from
  where the body sat in the frame before. A jump of more than a viewport showed blank space for
  one frame. A scratch pixel test showed it: after a 6,000 px jump, the first frame drawn
  differed from a whole draw at the same offset. The prepaint version passes the same test.
- **Keys.** The copy buttons of rows outside the window are not drawn, so Tab moves past them.
- **Measured** in Taillamp's `page-object-yaml-switch`, which switches between Overview and
  YAML on each frame (600 frames, release). Draw p99 was 72–77 ms before windowing, 2.4–3.3 ms
  with the first version over five runs, and 2.2–3.5 ms with this one over five runs.
  Scrolling that Overview took 3.1 ms at p99 with 400 px per frame and 3.2 ms with 3,000 px
  per frame (300 frames each). The first version took 4.2 and 3.8 ms.
- **Pixels of the first frame after a jump.** This was a scratch test that was not kept. It
  drew a sheet with a 400-row body (rows with a line under, wrapping values, long labels, copy
  buttons, tones) at 700 px (one column) and 1,100 px (two columns). After jumps of 300, 6,000,
  2,500, −4,000, +100,000 (to the end), −100,000 (to the start) and 37.5 px, it captured the
  first frame drawn after each one, with nothing settled. That frame was byte for byte the
  frame of the same template with windowing off (`WINDOW_FROM = usize::MAX`) at the same
  offset. One caveat: the first headless session of a process draws text slightly
  differently from later ones, so the test warms up with one session first.
- **Unchanged.** `property-sheet`, `property-sheet-minimal` and `property-sheet-values` render
  the same bytes as before, light and dark, with the built-in theme. None of them has a body
  long enough to be windowed, so no showcase here draws the window itself.
- **Not done.** A long Rows body is the only body that is windowed. Links, lines, chips and
  table rows are still all drawn. A long wrapping text, such as a condition message that names
  1,430 containers, is shaped and wrapped again each time it comes back into the tree. GPUI's
  line-layout cache keeps only the previous frame's lines.

## 23. A dialog that reviews a change (2026-11-30)

Taillamp shows what a change to a cluster object would do before it is sent, and asks for
confirmation (its DESIGN §32.6). `confirm-dialog` asks a question with a title and a sentence;
it cannot show the change. `review-dialog` is a new overlay template that can.

- **A template of its own, not a function of `confirm-dialog`.** `confirm-dialog` draws a fixed
  `Question` once per open through one `open_choice` path that its three dialogs share. A review
  needs lines in a scrolling body, states in their place, a reason that disables a button, and
  content that changes while the dialog is open. Inside `confirm-dialog`, all of that would be
  options its other dialogs never use (rule 8), and an application that only wants Save / Don't
  Save would copy it too.
- **API** (`crates/gc-templates/src/review_dialog.rs`):

  ```rust
  pub struct Review { pub title: SharedString, pub action: SharedString, pub change: Change,
      pub blocked: Option<SharedString>, pub note: SharedString, pub confirm: SharedString,
      pub destructive: bool }
  pub enum Change { Reading, Lines(Vec<Line>), Unavailable { reason: SharedString, sent: Vec<Line> } }
  pub struct Line { pub path: SharedString, pub before: Option<SharedString>, pub after: Option<SharedString> }
  pub enum ReviewChoice { Confirm, Cancel }
  pub struct OpenReview { /* Entity<Review> */ }            // Clone
  impl OpenReview { pub fn show(&self, review: Review, cx: &mut App); }
  pub fn open_review_dialog(review: Review, window: &mut Window, cx: &mut App,
      on_choice: impl Fn(ReviewChoice, &mut Window, &mut App) + 'static) -> Option<OpenReview>;
  ```

  `None` while another dialog is open. `action` and `note` are empty when there are none.
- **An open dialog is updated** with `OpenReview::show`. The dialog holds the review in an entity
  and the Kit's dialog builder reads it on every frame, as `form-dialog` reads its draft. `show`
  replaces the whole review and notifies the entity. Nothing is closed or reopened, so the
  focus stays where it was. `show` after the dialog has closed draws nothing.
- **Look.** A line is a sign, the path and the values, in the mono font at the body size:
  `~ spec.replicas  3 → 5` (the value before muted), `+` in the success colour for an addition,
  `−` in the danger colour with the value struck through for a removal. A line whose path or
  values do not fit their column (`stacked`, by character count) puts the path on its own row
  and each value on a row under it. A value longer than 180 characters or three lines is cut to
  three lines; its tooltip shows the whole value, wrapped at 30 rem. The lines sit in the Kit
  dialog's body, which scrolls once the dialog reaches the window's height. The title, the note,
  the reason and the buttons stay in view. `Reading` shows a spinner and a sentence and
  disables confirming. `Unavailable` shows its reason and, when there are any, the lines under
  "What will be sent". It can be confirmed. `Lines` without lines has no body, so the dialog is
  as compact as `confirm_destructive`. The note and then the reason (danger colour) sit above
  the buttons. A reason disables the confirming button.
- **Accessibility tree.** The title is a heading (level 2). What was pressed and the note are
  labels. The state is a status and the reason an alert. The lines are a list named "Changes"
  (or "What will be sent"); each line is a list item that reads `spec.replicas from 3 to 5`,
  `metadata.labels.tier added web` or `spec.paused removed true`. The Kit gives the dialog
  node no name.
- **Keys.** Enter confirms when the confirming button is primary and enabled. For a destructive
  one Enter does nothing unless a button has the focus. With Cancel, the confirming button or
  the Kit's close button focused, Enter activates that button; on a disabled confirming button
  it does nothing. Escape and the close button cancel; a click outside does nothing. The
  dialog takes the focus when it opens. A new review leaves the focus where it is. Every
  answer returns it to what had it before the dialog opened, then calls back.
- **Logic without a window**, tested: `enter` (what Enter answers for each focus), `confirmable`,
  `spoken`, `stacked`, `clamped`. Five tests.
- **Showcases**: `review-dialog` (a patch of four lines, one stacked), `review-dialog-long` (200
  lines, long and cut values), `review-dialog-reading` (reading; the page's simulated dry run
  answers after 1.5 s through `show`), `review-dialog-unavailable`, `review-dialog-blocked`,
  `review-dialog-delete` (destructive, no lines, a note). Each has a step file in
  `crates/gc-gallery/drives/`. The showcases' answer line is a status node, so a flow can check
  which answer was given. The reading flow focuses Cancel, waits 2 s, and checks that the lines
  arrived, that the confirming button is enabled, and that Cancel still has the focus.
- **Size.** 689 lines, 588 without the tests.
- **Found on the way, not changed.** In `confirm-dialog`, Enter with the Kit's close button
  focused gives the default answer (Save in the unsaved-changes dialog), because that button
  has no focus slot. `review-dialog` records the focus the Kit gives the dialog as it opens and
  treats any other focus that is not in a slot as the close button.
- **Not verified.** Nothing was tried with a real pointer or keyboard: hovering for the tooltip
  and scrolling were driven off screen (Drive `hover` and `scroll`). No screen reader was tried.
  The character counts that decide `stacked` assume the mono font's advance at the Kit's rem.
  A theme with a much wider mono font can wrap a line that was meant to fit on one row. A
  tooltip for a value of several thousand characters can be taller than the window. The
  showcases were not driven on the web.

## 24. Values in a review; actions that say why, or warn (2026-11-30)

Taillamp's step 5b (its DESIGN §34 and §35) lets an operation ask for a value before it is
confirmed (Scale: the number of replicas). It also needs a denied action in the page header to
say why, and Delete to look destructive in the header and in the panel. Three templates change.
Each template's manual (module docs) says the same in more detail.

### 24.1 `page-header` and `detail-panel`: disabled with a reason, destructive

- **API.** The two action types now have the same fields with the same meanings:

  ```rust
  pub struct HeaderAction { pub id: SharedString, pub label: SharedString, pub icon: Option<IconName>,
      pub disabled: Option<SharedString>, pub destructive: bool }      // was `disabled: bool`
  impl HeaderAction {
      pub fn new(id, label) -> Self;                                   // enabled, not destructive
      pub fn icon(self, icon: IconName) -> Self;
      pub fn disabled(self, reason: impl Into<SharedString>) -> Self; // was `disabled(self, bool)`
      pub fn destructive(self) -> Self;
  }
  pub struct DetailAction { pub id, pub label, pub icon: Option<IconName>,
      pub disabled: Option<SharedString>, pub destructive: bool }      // `destructive` is new
  ```

  `disabled` is the reason, one sentence: the button is drawn disabled, emits nothing, and the
  reason is its tooltip. The Kit's `Button` also makes the tooltip the button's accessible
  description. `destructive` changes only the look.
- **What a caller changes.** For `HeaderAction`, `.disabled(true)` becomes
  `.disabled("why")`. `.disabled(false)` is dropped. A literal's `disabled: bool` becomes an
  `Option<SharedString>`, and it gains `destructive: false`. For `DetailAction`, every literal
  gains `destructive: false`.
- **Look.** A destructive action uses the Kit's outline danger button (`.outline().danger()`):
  the word or icon and the frame in the danger colour, on a faint danger tint. It is not the
  filled danger button, which stays the dialog's confirming button. In `detail-panel`, a
  destructive action that has an icon is an outline danger icon button, because a ghost button
  has no danger look. When the button is also disabled, the Kit's disabled style for an outline
  button applies: muted text at half opacity, with the frame and tint at half strength. It reads
  as disabled first. Neither template moves a destructive action or sets it apart. The caller
  decides the order.
- **Hover.** A disabled Kit button still shows its tooltip. Driven off screen, a `hover` over the
  disabled Shell button plus a 1.5 s wait drew the reason under it, and the snapshot read
  `description: "Your account may not exec into pods in shop."`, `disabled: true`.
- **Showcases.** New: `page-header-actions` (Logs, Shell disabled with a reason, Restart, Delete
  destructive) and `detail-panel-destructive` (a node: Pin, Delete as a destructive icon, then the
  commands Cordon, Drain destructive, and Reboot destructive and disabled). In
  `page-header-notice`, Pause now gives its reason. That changes no pixels, because the tooltip
  is not drawn until hovered.

### 24.2 `review-dialog`: inputs

- **API** (`crates/gc-templates/src/review_dialog.rs`):

  ```rust
  pub struct Review { pub title, pub action, pub inputs: Vec<ReviewInput>,      // `inputs` is new
      pub change: Change, pub blocked, pub note, pub confirm, pub destructive }
  pub struct ReviewInput { pub id: SharedString, pub title: SharedString, pub kind: InputKind,
      pub text: SharedString, pub problem: Option<SharedString> }
  pub enum InputKind { Number { min: i64, max: i64 }, Text, Choice { options: Vec<SharedString> } }
  pub enum ReviewEvent { Answer(ReviewChoice), Edit { input: SharedString, text: SharedString } }
  pub fn open_review_dialog(review: Review, window: &mut Window, cx: &mut App,
      on_event: impl Fn(ReviewEvent, &mut Window, &mut App) + 'static) -> Option<OpenReview>;
  ```

  `ReviewChoice`, `Change`, `Line`, `OpenReview` and `OpenReview::show(&self, Review, &mut App)`
  keep their shape.
- **What a caller changes.** Every `Review` literal gains `inputs: vec![]`. The callback gets a
  `ReviewEvent` in place of a `ReviewChoice`. `move |choice, _, cx| …` becomes
  `move |event, _, cx| { let ReviewEvent::Answer(choice) = event else { return }; … }`, or a
  `match` that also handles `Edit`. One callback with an enum was chosen over a second
  callback: an application already has one place that owns the open proposal, and the
  enum keeps the order of edits and the answer in one stream.
- **Look.** The inputs sit in the dialog's body above the change. Each input is its title in the
  body size, the control, then `ReviewInput::problem` in the danger colour (an alert). A number
  is the Kit's `NumberInput` (10 rem) with its stepper. A text is an `Input` across the dialog.
  A choice of up to `SEGMENTS` (4) options is a segmented `ToggleGroup` (single, outline);
  with more options it is a `Select` (15 rem). Controls take the Kit's default size, the size of
  the dialog's buttons. A dialog with inputs is `WIDTH` wide even without lines.
- **Bounds.** The Kit's number input has no place to draw bounds, so they are not drawn. They go
  to its state (`InputState::min`/`max`): the stepper and Up/Down stay within them, and leaving
  the field brings a number outside them to the nearer bound. That correction is reported as an
  edit. A person reads the bounds in the problem sentence the application words.
- **A problem disables confirming,** as `blocked` does. `confirmable` is now: no `blocked`, not
  `Reading`, and no input with a problem.
- **Edits.** Every change of a control is reported as `ReviewEvent::Edit { input, text }`: each
  keystroke and step of a field (the Kit's `InputEvent::Change`), a confirmed select option, a
  segment click (a click on the chosen segment clears nothing and reports nothing). The dialog
  stays open. The application answers with `show` from the callback itself: the review for the
  new text, or one in `Reading`, or one with a problem. After an answer nothing more is reported,
  including the clamp the number input does as the closing dialog takes its focus away.
- **How focus survives `show`.** The dialog's entity holds the review *and* a control per input:
  the Kit's `InputState` for a number or a text, its `SelectState` for a select, the chosen option
  for segments. Each control also has a focus slot around it. Every frame, before drawing, the
  dialog matches the review's inputs to its controls by id and kind (`reuse`, tested). A matched
  control is kept untouched. `show` only replaces the review. It never writes a control's text,
  so an echo of the edit, or an older text that arrives late, changes nothing in the field: its
  text, caret, selection and focus stay. An input with a new id, or whose kind changed (other
  bounds, other options), gets a new control from its `text`. A removed input's control is
  dropped. The application cannot write a field while the dialog is open. It changes a value by
  reopening the dialog.
- **Keys.** The first number or text field takes the focus when the dialog opens. Without one,
  the dialog itself takes it, as before. Tab order is the inputs in order, then Cancel, the
  confirming button and the Kit's close button. Each segment is a stop of its own. Enter in a
  number or text field acts as Enter on the dialog: it confirms when confirming is possible
  (not blocked, not reading, no problem, not destructive). Enter on a segment or a select belongs
  to that control. `enter` tells these apart (`Focused::Field`, `Focused::Choice`, tested); a
  control's focus is read from its slot. Escape still cancels.
- **Logic without a window**, tested: `confirmable` with problems, `enter` for a field and a
  choice, `reuse`, `segmented`, `picked` (the option a segment click chose) and `starts_focused`,
  six tests beside the five of §23.
- **Showcases and flows.** `review-dialog-scale` (Replicas 0–10000, starts at 5): the page
  answers each edit with `spec.replicas 3 → n`, a problem for a value that is not a whole number
  in range, and `blocked: "Nothing would change."` for 3. `review-dialog-invalid` is the same page
  opened at 20000. `review-dialog-inputs` (Set image) has Container (5 options, a select), Image
  (a text, focused on open) and Pull policy (3 options, segments). Each has a step file:
  - scale: select all, type `7`, then `2`. Each time the line follows and the field keeps the
    focus. Then Home and `1`, then `0`, which gives `1072`: the caret stayed where Home put it
    across two new reviews (a reset would have given `1720`). Increment gives 1073 with the focus
    in the field, and Enter confirms.
  - invalid: the alert is shown, Scale is disabled, and Enter does nothing. Type `12`: the alert
    goes, the line appears, and Scale is enabled. Type `0000`: the alert is back, Scale is
    disabled, and the field still has the focus with `120000`. Enter does nothing; Escape
    cancels.
  - inputs: type an image and the line follows. Press Always and the line for the policy
    appears. Press Always again and it stays chosen. With the select focused, Enter, Down and
    Enter choose `sidecar`, and the dialog stays open. Clear the image: the alert appears, the
    button is disabled, and Enter does nothing. Type an image and Enter confirms.
- **Unchanged.** The six earlier `review-dialog` showcases, the five of `detail-panel`, the
  three of `page-header`, and `app-shell-detail`, `live-table-pods-beside-panel`,
  `master-detail` and `master-detail-empty` were compared with renders from before the change:
  72 PNGs (light and dark, with the built-in theme and with
  `--pack-file /workspace/taillamp/themes/taillamp.json`), all byte-identical. The six earlier
  review flows and `detail-panel` replay as before.
- **Size.** `review_dialog.rs` has 1,197 lines, 1,002 without the tests (588 before).
- **Found in the Kit, not worked around except where said.** A `Toggle` with a label has no
  accessible name: the Kit names it from its tooltip only, so each segment carries its option as
  its tooltip too (shown on hover). The `ToggleGroup`'s toolbar node offers `press` and has no
  name; the drive sweep lists it as `unnamed`, and the group around it carries the input's title.
  The number input's `spinButton` offers no action (`inert`, as in `number-input-states`). Its
  inner text is named by its placeholder, so a number field's placeholder is its title. An open
  `Select`'s options have no names (§19.9), so the flow chooses one by keys.
- **Not verified.** No real pointer or keyboard was used, and no IME composition was tried:
  marked text across a `show` is untested. No screen reader was used. Nothing was tried on the
  web. An application that answers an edit later than from its callback was not tried. Until it
  does, the dialog confirms the review it has, as its manual says.

## 25. A terminal that takes its keys first, and the keys it leaves (2026-12-05)

§17's view took the keyboard through key bindings: `init` bound `NoAction` in the view's key
context for the keys the Kit's root takes (Tab, Shift+Tab, Control+C, Command+C), and every
other binding of the window still came first. An application had to unbind each of its own
keys inside the terminal, and a binding the Kit adds later would take a key from the shell.

- `TerminalView` holds a keystroke interceptor (GPUI's `intercept_keystrokes`, which runs
  before the keymap). While the view has the keyboard, every key a terminal sends something
  for is sent and stops there; Command and Super keys send nothing and go on. `init` is gone.
- `leave_to_host(cx, keystrokes)`: application-wide keystrokes the view sends nothing for, so
  they reach the window's bindings (Taillamp's dock toggle, Control+J off macOS). A keystroke
  that continues a multi-stroke binding the host started is the host's too.
- `KEY_CONTEXT` stays on the view, for an application's own predicates (`!Terminal`).
- Copy without a selection: Control+Shift+C sends `^C`, as xterm does; Command+C goes on.
- What a consumer changes: drop `init`, the `NoAction` bindings in `Terminal`, and pass the
  keys it keeps to `leave_to_host`, resolved for the host OS.
- Not verified: no real keyboard was used; the pure `claim` has the tests.

## 26. Flow: a native node editor for GPUI Kit (proposal, 2026-12-18)

Goal: an application can put a real Kit input inside a node, connect one of its outputs to
another node, and accept or refuse that edit. Moving or zooming the view must not change what
the graph means. The reference is [xyflow/system at a50bf03](https://github.com/xyflow/xyflow/tree/a50bf035631cc993177a5d93745363433bba71ab/packages/system/src)
(`@xyflow/system` 1.0.2), not a browser running React Flow. See each “As built” subsection for verified behaviour.

### 26.1 Domain and ownership

| Value | Single writer | Contract |
|---|---|---|
| `Flow<N, E>` | Host, through validated edits | One accepted document: ordered nodes and directed edges, indexed by stable `NodeId` and `EdgeId`, and a revision. `N` and `E` are application data, not JSON or GPUI elements. |
| `Node<N>` | Document | ID, kind, position, size, handles, data and interaction flags. Position is the top left in world units, relative to the parent for a subflow. Dimensions are finite and positive. |
| `Handle` | Its node | A source or target, a key local to that role on that node, side, anchor and permissions to start/end a connection. One unnamed default per role at most. Moving a handle never renames it. |
| `Edge<E>` | Document | ID, kind, source and target endpoints, data and flags. An endpoint identifies a node, role and handle key, **not** a point or a list index. Reconnecting preserves the edge ID and data. |
| `FlowState` | One view | Viewport, selection, focus, hover and at most one gesture. Two views of the same document can have different selections and zoom levels. |
| `Scene` | Derived by the core | Resolved world rectangles, handle bounds, routed paths, label anchors and stacking order for the accepted revision plus any preview. Not a second editable document. |

Resolve all IDs before admitting a document. Reject duplicate IDs, missing endpoints, ambiguous
defaults, non-finite geometry and missing or cyclic parents. Parentage is explicit, never inferred
from overlap. A cycle of **edges** is legal; a host can require a DAG. Removing nodes removes
their descendants and incident edges once in the same edit. Refuse the whole edit if it would
break a deletion constraint or strand an edge, including when a node loses a handle.

### 26.2 Where it belongs

Add `crates/gc-flow` as a **linked library**, following `gc-graph/Cargo.toml`: default `ui`
enables the workspace's `gpui-kit`; `--no-default-features` uses `gc-diagram-model::Vec2`
without `scenes` or `markdown` and has no window, clock, DOM or JS dependency. No new `gpui`
pin. Keep the shared types in a leaf module. Neither the gallery nor a template owns this editor.

- `gc-graph/src/lib.rs` describes undirected graphs with a force layout. Flow preserves authored
  positions and directed, named endpoints. Automatic layout, if wanted, supplies a move batch.
- `gc-canvas/src/lib.rs` (`Board`, `Request`) and `src/view.rs` (`Board::render`) give us the
  preview/accept pattern, clipped layers and visible-only child construction. Do not adapt its
  JSON Canvas items, integer frames, document indices or single selection into a second format.
  Its `Camera` is centre-based and tied to scene bounds; Flow uses xyflow's translation contract.
- The host owns node creation, payload changes, edge ID allocation, persistence, history and
  execution. The library does not run workflows, open files or require a particular host.

### 26.3 Public surface and edit protocol

Keep the simple case small. A host entity stores `Flow<N, E>` and `FlowState`, implements
`FlowHost` and returns `FlowElement::new(cx.entity(), view_id)` in a sized slot. The element
borrows the document and view together for a frame. The host exposes mutable view state and a
`request(EditRequest, window, cx)` callback, not mutable document access to the element.

- `Flow::try_new(nodes, edges)` validates and indexes once. `Flow::apply(base, batch, policy)`
  validates the **result** before writing, returns the new revision and affected IDs, or a typed
  error with no partial writes. A fresh document identity invalidates the old base even if both
  revision counters are zero. Save accepted nodes/edges and optionally a separate viewport;
  never save gesture, transient measurements, selection or cached paths.
- `FlowState` offers `fit_view`, `zoom_at`, `screen_to_flow`, `flow_to_screen`, `select` and
  `cancel`. Pointer, keyboard and accessibility actions use the same input reducer. It changes
  only view state and can return an edit request. Deliver it **after** releasing the view borrow.
- A request carries its document identity and base revision. Move/resize propose final geometry
  by ID; connect proposes endpoints, not an invented `E`; reconnect names the edge and new
  endpoints; delete names the selection. The host can reject, or supply data and submit one
  batch. A simple editor accepts synchronously. A delayed decision still goes through `apply`;
  stale means reject, never rebase silently. One accepted drag is one undo unit, not one per frame.
- On release discard the preview, even for a deferred request. On replacement or revision change
  cancel a stale gesture, discard stale layout results and reconcile selection/focus by surviving
  IDs (clear on replacement). Never keep indices across a callback.

**Example.** `Branch` has outputs `yes` and `no`. Drag from `Log.in` back to `Branch.no`.
Strict mode normalizes this to `Branch.no → Log.in`. The host supplies an ID and edge data.
A second edge from `no` to that input is rejected by default even with a new ID; `yes → Log.in`
is distinct. A host that permits only one incoming edge can refuse it without changing the scene.

### 26.4 Geometry, rendering and extension points

1. Use pane-local logical pixels: `local = world * zoom + translation`. Subtract the pane's
   window origin once on input; add it once for window painting. Device scale belongs to GPUI.
   Clamp zoom to a positive range **before** solving translation to keep the world point under
   the pointer fixed. Fit non-hidden bounds with padding; empty diagrams preserve the viewport,
   zero-sized panes defer fit. Snap the grabbed origin in world space, then apply one delta to
   selected movable roots. A selected child of a moving parent must not move twice.
2. Start with declared node sizes and side-relative handle anchors. Derive handle rectangles
   before culling, including for offscreen nodes. Use their centres for proximity and the
   outward side midpoints for routing. For content-sized nodes, use a declared initial size
   and measure at unit zoom; accept only changed measurements for the same node, revision and
   layout inputs. Never feed a zoomed or compact presentation back into world dimensions.
3. A registered `EdgeRouter` takes resolved endpoints and returns world path segments, a label
   anchor and conservative bounds. Straight, cubic Bézier, step and smooth step use this same
   contract. Paint, preview, selection and hit testing consume the same path. Flatten curves
   to a screen-error tolerance for picking; hit width is independent of stroke width. Cull by
   path bounds expanded for interaction and decoration, not by visibility of the endpoint nodes.
4. Clip to the pane. Paint world-aligned background and edges, place labels and node elements,
   then handles, drag feedback and screen-space controls. Pick in reverse paint order, breaking
   ties by stable document order. The minimap projects the same world bounds and viewport;
   navigating it changes the main viewport, never a second camera model.
5. Register node bodies and edge presentations by kind on the host. Supply default input,
   output and two-sided nodes. A node renderer borrows `N`, selection and a projected frame
   with zoom, and returns a native GPUI body. The shell owns its drag grip and handles; the
   renderer owns input, scrolling and focus inside the body. Keep editor entities keyed by node
   ID outside disposable elements. Unknown kinds retain geometry and connections with a visible
   diagnostic. Adding a new kind must not edit the reducer, hit tester or stock renderers.

**GPUI constraint to prove first.** `vendor/gpui-pre/src/window.rs` provides element offsets,
rem overrides, masks and `paint_path`; an offset or a rem override is not a CSS scale of a
subtree. Project the frame explicitly, let the renderer lay out inside it and offer a compact
face when controls no longer fit. Never shrink just the painted pixels over full-size hitboxes.
Keep a focused editor mounted while visible; before hiding it, return focus to the flow and
retain its draft. Resolve colours from the current Kit theme. No screenshot of a control stands
in for that control.

Index incident edges on document changes. During drag keep only changed frames and reroute
affected edges, including descendants' edges. Pan/zoom projects cached world geometry; it does
not rebuild topology. Construct bodies only for visible nodes. Measure scans, body calls and
route calls before choosing a spatial index.

### 26.5 Interaction contract

- A press gets one owner. Controls and embedded editors consume their own events. A handle starts
  connection, a resize grip resizes, a title grip selects then moves after a pixel threshold.
  A path selects its edge. Empty space pans; Shift-drag there selects a rectangle. Support full
  enclosure and partial overlap, excluding hidden and non-selectable nodes. Wheel/pinch zoom at
  the pointer unless a child owns the event. Auto-pan during a drag recomputes the pointer's
  world position from the current viewport and the original grab offset.
- Prefer the handle under the pointer, then the closest within a logical-pixel radius. Check
  start/end permissions, normalize direction, check roles and duplicate endpoints, then ask the
  host's pure connection policy. Apply the same rules on drop and commit, excluding the old
  edge when reconnecting. Strict requires opposite roles; an opt-in loose policy allows like
  roles on distinct handles. Invalid targets show a reason, never a committed line.
- A drag ends once. Release outside the pane, Escape, lost capture or window deactivation
  cancels a document gesture without a request. Reconnect previews leave the old edge intact.
  Read-only allows navigation and inspection, not edits.
- Scope keys to flow focus. Arrows move selected nodes, Delete requests removal, Escape cancels
  before clearing selection. Enter on a handle starts or completes a connection without a mouse.
  Tab reaches controls and leaves the flow. Do not steal text edits or application shortcuts.
  Namespace stable accessibility IDs by view, item type and ID, including role/key for handles;
  expose names, selected state and endpoint descriptions. Stale actions must not retarget.

### 26.6 Port boundary and proof order

Use `types/{nodes,edges,handles}.ts`, `utils/general.ts`, `utils/edges/{positions,general,
bezier-edge,smoothstep-edge}.ts`, `xydrag/utils.ts` and `xyhandle/XYHandle.ts` at the pinned
revision as behavioural references. Record input/output vectors and their source revision;
compare coordinates with a stated tolerance, not SVG strings. Preserve the upstream
[MIT notice](https://github.com/xyflow/xyflow/blob/a50bf035631cc993177a5d93745363433bba71ab/LICENSE)
with translated code or copied fixtures. No React hooks, DOM selectors, exact JSON interchange
or Pro examples in the contract. Deliberate differences: reject ambiguous missing handle IDs
rather than picking the first, preserve IDs on reconnect, and batch document changes on release.

| Order and owner | Deliverable | Evidence required to advance |
|---|---|---|
| 1. Primary: shared contract; native proof in `examples/flow.rs` | Standalone `Branch → Log`, two outputs, a Kit input, one Bézier edge and a draggable header in an inset pane. | At 0.5×, 1× and 2×, click and type without moving the node; drag only the header; connect the second output; reject and cancel without a ghost edge. Check endpoints after pan and zoom. If native hits disagree with paint, fix projection before expanding the API. |
| 2. Core: `model.rs`, `geometry.rs`, `interaction.rs` | Validated batches, viewport, routes and gesture reducer independent of GPUI. | `scripts/cargo.sh test -p gc-flow --no-default-features`: reverse start, duplicate vs distinct handles, stale release, atomic delete, invalid parents, nested movement, negative coordinates, zoom limits, fit and crossing edges with both nodes offscreen. |
| 3. Native adapter: `ui/` | Renderers, multi-selection, resize, reconnect, subflows, content measurement, keyboard, accessibility and read-only mode. | `scripts/cargo.sh test -p gc-flow` and a real window: focus survives redraw, child wheel and Delete stay local, losing capture cancels, changing handles invalidates old routes. Compare repeated pan vs single-node drag route counts. |
| 4. Gallery: `gc-gallery` | Background variants, controls, minimap and a custom-node showcase using the public API. | Render light and dark with `gpc-render`; use §19 drive actions to verify selection, keyboard connection, deletion and minimap navigation through observable host state. Keep headless and windowed builds separate (§7). |

The primary owns manifests, lock entry, `lib.rs` and the shared vocabulary before independent
files are assigned. The first proof uses the actual core contracts, not a parallel demo model.
Only mark a behaviour supported after its evidence is recorded here.

### 26.7 As built: the two-node proof (2026-12-18)

Run `cargo run --locked -p gc-flow --example flow`. Edit the Branch condition; Log echoes
the text, it does not evaluate the expression. Drag No to Log's input or start at Log and
drag back to No. **Lock connections** makes the host decline the request. **Reset layout**
restores the original positions and single edge without clearing the text.

The native body works without a subtree transform. The shell projects the frame and header;
the example picks a Kit input size for the available space. The same `InputState` survives
zoom changes. Handles remain 12 logical pixels across. The proof uses `flow_element` and
`FlowHost`, fixed sizes, left inputs and right outputs, one edit per request, and a single
Bézier route. It does not yet provide the generic router, batch operations or subflows above.

- `scripts/cargo.sh test -p gc-flow --no-default-features`: three tests passed, including
  stale document replacement, rejected moves, reverse connections and duplicate prevention.
  `scripts/cargo.sh build -p gc-flow --example flow` built the windowed example.
- Linux X11, Xvfb and software Vulkan, 1280 × 704 window: at 50%, 100% and 200%, pointer
  clicks and typing updated Log without moving the wire. An 18 × 24 pixel header drag moved
  Branch by (36, 48), (18, 24) and (9, 12) world units respectively. After panning, Escape
  and host refusal each restored the original wire pixels; accepting connected both outputs.
  Also exercised wheel zoom at a handle, body drag, release outside the pane and reverse drop.
  No physical input device, HiDPI display, Wayland or macOS run was part of this proof.

### 26.8 Editor increment: operate on more than one node (2026-12-18)

Extend the working example, not a second editor. Combine the next core work in §26.6 with
the five native interactions needed to exercise it. Do not make a gallery, subflow UI or
dynamic measurement a prerequisite. The document owns parent-relative frames and minimum
sizes. A selection belongs to one view. Routes and the overview are projections, not edits.

- Model and reducer (`core.rs`): Shift-click a header to toggle, Shift-drag the background
  to select a rectangle, drag any selected header to move all selected roots, or use a
  bottom-right grip to resize one node. Show previews only; release proposes one atomic edit.
  Deleting a selection includes descendants and incident edges. Reject stale and malformed
  batches without partial writes. Exclude a selected child of a selected ancestor from the
  translation batch. Resolve input order independently of parent order.
- Geometry (`geometry.rs`): one `EdgeRouter` contract for straight, cubic, step and rounded
  step. Typed path segments, conservative bounds and a label anchor in world units; test
  negative coordinates, backward routes and paths that cross the pane with both ends outside.
  Fit and the minimap use the same bounds math. Freeze the minimap transform during a drag.
- Native surface (`ui.rs`): project the reducer's preview, pass the projected size through to
  registered bodies, and draw the same route for a preview and a committed edge. The overview
  consumes its own presses. Embedded inputs must retain editing and text deletion.
- Host and registration (`registry.rs`, `examples/flow.rs`): map a kind to title and body once
  at construction. Missing kinds stay visible and connected. The host selects a route provider
  for each edge and handles edits. Exercise the five interactions in the existing inset pane
  at multiple zooms and recheck cancellation, rejection and native input from §26.7.

### 26.9 As built: editor increment

Run the same `flow` example as §26.7. Shift-click headers to toggle nodes, or Shift-drag on
the grid to enclose them. Drag a selected header to move the group, a lower-right grip to
resize one node, or the minimap to navigate. Fit centres the nodes. Delete removes selected
nodes and their wires only when the flow has focus. Reset layout restores the sample.

- `NodeRegistry` resolves the node's `kind` to a host renderer. Branch and Log are registered,
  not built into the surface. `NodeView.frame` includes pending resize geometry. A missing
  registration shows a diagnostic without changing the node or dropping its edges.
- `Flow::apply` accepts a revision-bound move batch, resize, delete batch or connection.
  `FlowState::reconcile` drops removed selections. Parent-relative positions, topological
  resolution and subtree deletion are core behaviour, not yet an interactive grouping tool.
- `FlowHost::router` selects an `EdgeRouter` for an edge or preview. The example switches all
  edges together. `geometry.rs` computes world-space routes, conservative bounds, labels and
  fit transforms. `smallvec` holds up to nine segments inline. `core.rs` still owns both the
  document and reducer. No graph execution, history, edge picking or route cache is implied.
- `scripts/cargo.sh test -p gc-flow` with and without `--no-default-features`: 17 passed in
  each configuration. Example build and `rustfmt --check` passed. On the §26.7 Linux setup
  the input, connection, rejection, Escape, group movement, resize and minimap drag worked
  at 50%, 100% and 200%. A 38 × 32 logical pixel resize took a 232 × 170 node to 308 × 234,
  270 × 202 and 251 × 186 world units respectively. Also verified reverse marquee, input
  versus node deletion, four distinct painted paths, reverse drop, Fit and minimap click.
  Not verified on macOS, native Wayland or HiDPI; no large-graph timing claim.

### 26.10 Wire editing and history

References: ComfyUI's [slot interactions](https://github.com/Comfy-Org/ComfyUI_frontend/blob/04260659208b376e9bf3f661d90e59b864bb04d9/browser_tests/tests/vueNodes/interactions/links/linkInteraction.spec.ts)
and [node search](https://github.com/Comfy-Org/ComfyUI_frontend/blob/04260659208b376e9bf3f661d90e59b864bb04d9/browser_tests/tests/nodeSearchBox.spec.ts).
Adopt the gestures, not its implementation or execution engine.

- A socket has a host-defined type and a target can accept one wire or many. Keep fan-out.
  A single input reuses its incoming edge when dragged: its source stays fixed. Dragging an
  output to an occupied single input replaces that input's source. A selected wire can also
  be dragged at either end. Keep ID and payload on reconnect. Never evict an unrelated wire
  while moving an existing one. An incompatible, duplicate or same-node drop does nothing.
- Hit-test the actual route in logical pixels. Explicit socket beats body; dropping on a
  node body can choose a compatible free socket. Show type colours, compatible targets and
  a live wire. Clicking a wire selects only it; Delete must not delete either node.
- Dropping on blank canvas opens a host picker at the world point, filtered by socket
  direction and type. A pending choice has a base revision and never commits on its own.
  Double-clicking empty space or Add opens an unfiltered picker. Escape, loss of activation,
  a refused edit or stale revision leaves the graph intact. Node creation plus connection
  is one operation. No mutation on a gesture preview, on a click without a drag, or outside.
- Host-owned bounded history records only accepted graph edits, not viewport, selection,
  cancelled gestures or text keystrokes. Restore stable IDs and document order but issue a
  fresh revision on replay. A divergent accepted edit clears redo. Text undo belongs to
  the focused Kit editor. Keep per-node drafts independent through removal and restoration.
- Owners: document/gestures in `core.rs`, reversible edits in `history.rs`, path distance
  in `geometry.rs`, paint and picking in `ui.rs`, palette, factories, shortcuts and
  application state in `examples/flow.rs`. Prove on the real inset window and pure tests:
  drop and rebind both ways, cancel, reject, delete only a wire, restore a deleted subtree,
  add and auto-link in one step, redo invalidation, typed mismatch and zoom-independent hits.

### 26.11 As built: typed connections and reversible edits

Run `cargo run --locked -p gc-flow --example flow`. Drag Branch's No socket onto blank
canvas, choose Length, then drag its Number output onto blank canvas and choose Meter. The
picker keeps the loose wire visible. Search by name, click a row or use arrows and Enter;
Esc or a click outside abandons the choice. Blue carries text, green carries numbers in
the default theme. Log now has a **single** input: dropping No on its occupied socket
replaces Yes, rather than adding the second wire from §26.7. Drop on a body to target a
free compatible socket. Drag an occupied input to move the destination; Ctrl+Alt starts a
fresh drag instead. Select the line first to move either end, or Delete just the wire.

Double-click empty space, use Shift+A or **+ Add** for an unconnected node. The example
keeps up to 100 graph edits in `History`, including joint insertion and connection as one
step. With the flow focused, use Ctrl/Cmd+Z and Ctrl/Cmd+Shift+Z. Text fields keep their
own undo stacks. Reset starts a fresh sample and clears history. The four node types show
data propagation, not a general workflow runtime or ComfyUI file compatibility.

- `scripts/cargo.sh test -p gc-flow` with and without default features: 34 passed in each.
  The example built and `rustfmt --check` passed. Tests cover invalid attachments, stable
  edge identity, stale revisions, replay order, bounded history and curved path picking.
- Linux/Xvfb: selected, removed, undid and redid a wire at 50/100/200%, and picked all
  four routes. Verified typed search, reverse and forward insertion, input redirection,
  source replacement, fan-out, rejected drops, picker dismissal, deletion and restoration
  of an edited node, independent Branch inputs, and undo of group moves and resizes.
  Structural history replay rebuilds indexes. No large-graph performance claim.

### 26.12 Structural edits and portable documents

A `NodeShape` describes editing behaviour, not an application kind. A group owns its
children's coordinate space but has no sockets. A reroute has a single typed input and
a matching output. Its value is a pass-through; the application resolves chains without
recursion and stops on a cycle. Cards retain the existing host renderer contract.

- Double-click a wire or use Reroute on a selection. Split at the pointer or route label,
  retaining the original edge ID and data downstream. Moving the small relay changes the
  route, not the upstream value. A group encloses selected sibling roots with padding.
  Ungroup removes the frame and reparents its direct children without moving them on screen.
  Paint frames behind wires; only a group's header and grip capture input.
- A revision-bound `Change` describes structural edits. Only `History::change` installs
  the fully validated result. Keep a reversible delta for one undo step, including paint
  order, endpoint identities and parent-relative positions. Invalid changes leave history
  and document intact. The host supplies new IDs and payloads, never array indices.
- A `Fragment` contains ordered nodes and internal wires. Copy selected roots, descendants
  and only wires whose two ends are included; detach roots to world coordinates. Paste
  with fresh IDs, remapped references, a visible offset and independent editor entities.
  Text-field shortcuts remain local. The system clipboard carries versioned JSON, not
  process-local object handles.
- The example owns file I/O, catalogs and draft conversion. The graph JSON preserves
  IDs, topology, frame geometry, input text, route and viewport. Do not serialize history,
  gestures, selection, paths or GPUI state. File and clipboard schemas are distinct.
  Reject unknown versions, invalid graphs and invalid application data before replacing
  a live document. Load clears graph history only on success. Save by atomic replacement
  at an explicit path, never by truncating the destination first. This is not a ComfyUI
  workflow file.
- Owners: `history.rs` for committing changes, `structure.rs` for planning, `transfer.rs`
  for fragments and versioned data, `ui.rs` for presentation and picking. The example
  integrates the commands, shortcuts and storage. Test nested transforms, typed relay
  insertion, undo/redo, invalid paste/load, draft independence and a real file round-trip.

### 26.13 As built: reroutes, groups, clipboard and files

In the `flow` example, double-click a wire or select it and press **Reroute**. Drag the
pill between its two sockets. Shift-select sibling nodes and press **Group** (Ctrl/Cmd+G).
Drag the frame by its header. **Ungroup** (Ctrl/Cmd+Shift+G) promotes the direct children
in place. Delete still removes the entire selected subtree. Copy and paste operate on the
system clipboard; Ctrl/Cmd+C and Ctrl/Cmd+V in an input still edit text. A pasted selection
gets new IDs and separate input entities. The offset advances by 32 logical pixels per
paste, cycling after six. Sockets paint with their node so a pasted card covers older sockets.

Run `cargo run --locked -p gc-flow --example flow -- branches.json` to choose the file
(default `flow.json` in the working directory). **Save JSON** (Ctrl/Cmd+S) and **Load JSON**
(Ctrl/Cmd+O) use that file. Load an existing file before saving over it. The example checks
for changes since the last read or save and writes via a same-directory temporary file.
This is not a multi-writer lock. The host limits files and clipboard input to 8 MiB.
`gc-flow-document` and `gc-flow-clipboard` are different v1 formats. The graph file restores
Branch text, geometry, IDs, hierarchy, connections, route, zoom and pan, not selection or undo.

- `scripts/cargo.sh test -p gc-flow` with and without default features: 50 passed per build.
  `scripts/cargo.sh test -p gc-flow --example flow`: one file-protection test passed.
  `rustfmt --check` and the example build passed.
- Linux/Xvfb: inserted, moved and undid a relay at 50/100/200%. Exercised nested groups,
  grouping and ungrouping without shifting children, internal wire picking, clipboard ID
  remapping, independent drafts over overlapping nodes, and paste undo/redo. A malformed file
  left the graph intact; an external change blocked saving. Saving two groups, resetting,
  loading, then saving again gave equal parsed JSON and identical unselected canvas pixels.
  Other native platforms and concurrent file writers were not tested.

### 26.14 Folding, contextual actions, controls and auto layout

- `Node.collapsed` is a document property of cards, default false for existing v1 data.
  `Edit::Collapse` changes that property only. The stored expanded size and host draft
  survive folding. A single effective size and socket projection drive paint, input,
  marquee, overview and fit. A folded card retains draggable, independently connectable
  sockets; no body or resize grip. Group frames and reroute pills are not cards.
- The native surface identifies the object under a secondary press in paint order. Pass
  `MenuTarget` and a world point to the host; the host owns commands. Preserve an existing
  multi-selection when targeting one of its members. A pane menu can add or paste at that
  point. Use the same operations as the toolbar and keyboard. Do not take the editor's
  own text menu or act on an object from a superseded revision.
- Extend the host catalog with a numeric source (slider and switch) and a text choice
  source. Persistent Kit entities are per node. Data follows typed connections and
  reroutes, not display labels. Portable values preserve the previous text-string and
  null cases. Validate new values before hydration. Widget edits, like typing, are not
  graph history steps; graph undo restores the editor entity, paste builds a new one.
- `Flow::auto_layout` proposes one `Edit::Move` for roots only. Contract nested groups to
  rigid units including outlying descendants. Rank directed components left to right;
  keep cycles, disconnected roots, different frame sizes and relays deterministic. Ignore
  hash iteration order. Leave a fitting gap around each unit, use expanded bounds so a
  later unfold cannot cause overlap, and skip no-op history entries. Fit is a view change.
- Owners: `core.rs` is responsible for folded geometry and edits, `history.rs` for their
  inverse, `layout.rs` for placement, `ui.rs` for hits and rendering. The example owns
  the menu, catalog and storage. Verify with v1 data, a native window at multiple zooms,
  clipboard and file round trips, disabled commands, cyclic layouts and undo/redo.

### 26.15 As built: folding, menus, widgets and layout

- Click a card's chevron or choose **Collapse** or **Expand** from its context menu.
  Folding leaves the expanded size and draft intact. The remaining sockets are distributed
  by role in handle order. Groups and reroutes do not fold. Old v1 cards open expanded.
- Right-click a node, wire or the grid to act on that target. Right-clicking one member
  of a selection preserves the others. **Paste here** places the selection's root bounds
  at the pointer. A native text input keeps its editing menu. The overview has no graph menu.
- Add **Number** and connect it to Meter. The slider sends integers from 0 to 100; switching
  off sends zero without losing the setting. **Choice** sends the selected example text to
  Log or Length; choosing a preset executes no action. These values survive graph edits,
  clipboard transfer and JSON restore. Widget changes are not graph history steps.
- **Auto layout** or `L` while the canvas has focus arranges roots and fits the view.
  `layout.rs` ranks strongly connected components, then orders each column by upstream
  heights to reduce crossings. A group moves as one unit, not a request to tidy its contents.
  Undo restores the positions, not the viewport. A repeat on the same layout adds no edit.
- `scripts/cargo.sh test -p gc-flow` with and without default features: 60 tests each.
  `scripts/cargo.sh test -p gc-flow --example flow`: four tests. Native build and rustfmt
  check passed. Linux/Xvfb: exercised folding, wiring, moving, switching, slider and choice at
  50/100/200%, contextual actions and disabled wire commands, prior v1 import, clipboard
  independence, invalid preset rejection, JSON restore, typed downstream values through
  a relay and layout undo/redo. No claim of minimum crossings, native Wayland or macOS proof.

### 26.16 Build and trace a local workflow

The example owns evaluation; the linked editor only knows about visual states. A run takes
one immutable snapshot of the accepted document and widget values. It is a local data-flow
evaluation, **not** a shell, condition language or external job executor. Branch sends its
literal text to both named outputs, matching the live preview. Choice sends its preset as
text, Number sends its gated number, Length counts Unicode scalar values, Log and Meter
accept their corresponding input, a relay forwards it and groups are not executable.

- `examples/flow/execution.rs` owns a deterministic ready frontier. On Run, evaluate roots
  then their consumers in dependency order. Pace transfers so they are visible. Only wires
  carrying a successfully computed value animate. Missing inputs and cycles have a visible
  failure, not an endless spinner; unrelated paths still finish. Stop cancels the active run.
  An edit, load, undo, reset or widget change invalidates the old trace. The run and its
  clock are transient: never store them in a document, clipboard or history.
- `examples/flow/library.rs` lists the same registered `CATALOG` as the picker. Filter it
  by name; a drag carries the spec and starting revision. A valid pane drop reuses the
  picker's placement and insertion transaction. Use the measured pane origin exactly once,
  independent of the sidebar and current pan/zoom. Cancel outside, over the overview or
  on a stale revision. A click provides a non-drag alternative.
- `src/ui.rs` displays host-provided status and a traveling marker. `src/geometry.rs`
  samples the painted path from source to target, including bends. Preserve selection,
  reconnect and picking layers. The host drives redraw only during a run; idle, cancelled
  and terminal traces do not schedule frames. The sidebar and trace are not new node kinds.
- Verify real drag, filtering, single-step undo/redo, non-unit zoom, rejection and
  cancellation. Exercise success, failure, stop and invalidation on the native surface,
  and prove motion and quiescence by comparing the same wire in successive frames.

### 26.17 As built: node library and local execution

Filter the six cards by name in **Node library**. Drag a row to the grid, or use **+**
to insert at the viewport centre. The picker and the library use the same insertion
transaction. Escape cancels a drag; releasing over the minimap, toolbar or an input does
not insert anything. Near the edge, placement keeps the header accessible.

Press **Run** or Ctrl/Cmd+Enter with canvas focus. The example evaluates a snapshot of
the graph and editor values locally. Each set of ready nodes is visible for 800 ms;
this is presentation pacing, not measured compute time. An arrow travels along each wire
delivering a value. The footer reports progress, the first failure and the last completed
output. **Stop** cancels pending work; Run starts over. Editing invalidates the trace.
Search, pan and zoom do not. Neither a run nor a library search changes saved JSON.

The evaluator supports the catalog's zero- and single-input operations, not arbitrary
multi-input jobs. Branch forwards text on both outputs and does not evaluate its content.
For example, drag Length and Meter onto the grid, connect Branch.No → Length → Meter and
leave Branch.Yes → Log. Run with the default text: all four succeed and Meter reports 14.

- `scripts/cargo.sh test -p gc-flow` with and without default features: 64 tests per build;
  `scripts/cargo.sh test -p gc-flow --example flow`: 10 tests. Example build and rustfmt
  check passed. Pure tests include cycle handling, fan-out, relay, gated numbers, Unicode
  length, cancellation and arc-length interpolation.
- Linux/Xvfb: confirmed placement after pan at 50/100/200%, one-step undo/redo, filtering,
  centre insertion and cancelled drops. Ran a saved four-node graph to completion and
  verified partial failure, stop, restart and invalidation after edits, undo and load.
  Frame comparisons showed forward motion on all four routes and no remaining movement
  after stop or completion. No native Wayland, macOS or hardware frame-time claim.

### 26.18 Inspect, branch and plug in a runner

A run is owned by the host, not by the document. `ExecutionEngine<N, E, I>` starts an
owned `ExecutionRun` from an accepted graph and a host input. The UI projects status,
transfers, a summary and ordered `RunEvent` values. No GPUI dependency in the port; no
threads, external effects or expression language required. `RunSession` owns stale-run
protection against document and input revisions. The adapter owns wall time and scheduling.

- Replace §26.17's unconditional Branch fan-out. The example's transient **branch** input
  defaults to `main`. A Branch card holds `branch == name` or `branch != name` (trim outer
  whitespace, compare a nonempty literal case-sensitively). Also accept `true` and `false`.
  Invalid predicates fail visibly. A matching branch sends the actual input text over all
  Yes wires (key 0), a non-match over No (key 1). This is data only, never evaluated code.
  Mark inactive descendants `Skipped`, not failed, including across relays. They neither
  animate nor contribute output. This intentionally changes the semantics of old Branch
  strings, not their JSON representation. Keep the preview and the run consistent.
- The right rail contains run input, a selection inspector and the log of this run. Inspect
  a card, group, relay or wire without mounting a second copy of an editor. Show its
  identity, geometry, port connections, values and outcome; allow navigation. Multiple
  selections have an aggregate view. A log row selects and reveals its node. Preserve
  canvas zoom and avoid changing the graph when navigating.
- Log entries use stable node IDs, logical steps, status and short detail. Retain them
  through completion and cancellation, clear on replacement or input/document change.
  Record decisions and failures, not each animation frame. Draft text and the branch
  variable are separate: only the former persists. Test an independent engine with no
  UI, both routes, failure and skip propagation, replay invalidation, log-to-node
  navigation and pan/zoom/drop behaviour in the narrower pane.

### 26.19 As built: conditional runs, inspection and execution adapters

The Branch behaviour in §26.18 supersedes §26.17. Run the same four-card graph with
**branch** set to `main`: Log receives `main`, while Length and Meter are skipped.
Set the input to `staging` and run again: Log is skipped and Meter receives `7`.
The inspector input is transient and case-sensitive. Only the condition on the card
is saved. Bare literals in comparisons cannot contain spaces or quotes. An invalid
predicate fails the dependent path; it never silently selects No.

Select a card header, group, relay or wire to see the corresponding details. Click an
endpoint or run-log row to select and centre its node at the current zoom. The log shows
newest events first; steps are logical, not elapsed milliseconds. Stopping keeps the log;
a new run replaces it. Editing the document, a draft or the run input invalidates it.

To supply another runner, implement `ExecutionEngine<N, E, I>` and `ExecutionRun` using
only `gc_flow`. Pass the engine, graph, input and an input revision to `RunSession::start`.
Use the current graph and input revisions for `current`, `advance` and `reconcile`. Advance
on the host's schedule and bump the input revision on non-document changes. The session
stops outstanding work on invalidation, replacement or drop. See `crates/gc-flow/tests/custom_engine.rs`
for two headless meters and `examples/flow.rs` in that crate for the native adapter.
The local engine supports the existing single-input catalog, not arbitrary scripts.

- `scripts/cargo.sh test -p gc-flow`, with and without default features: 64 library and
  3 public engine integration tests per build. `scripts/cargo.sh test -p gc-flow --example flow`:
  18 tests. Native build and `rustfmt --check` passed.
- Linux/Xvfb at 1536 × 840: compared wire pixels on both branches, `!=` and invalid
  predicates. Only the chosen route moved. Also exercised constants, a relay, cancellation,
  log scrolling and navigation, group/selection inspection, undo/load invalidation and
  sidebar drops at 50/100/200%. The previous graph re-saved byte-for-byte without run state.
  No native Wayland, HiDPI or macOS verification.

### 26.20 Asynchronous evaluation and debugging

The example runs pure node operations on GPUI's background executor. Snapshot only
owned values; never send a GPUI entity, window or mutable document to a worker.
One run owns the ready order, outstanding work, results, retries and log. No worker
writes the view. Retiring a run cancels its tasks and isolates late results. Keep
the generic `ExecutionEngine` port independent of the example and the executor.

- Dispatch up to four ready operations at once. Commit a batch in stable graph order,
  independent of completion order. Do not start dependents until a successful result
  has traversed the selected wire. Compute, transfer, pause and finish are different
  phases. The existing 800 ms is transfer presentation, never a sleep in evaluation.
  Keep earlier custom engines usable with their host-paced `advance` contract.
- A breakpoint belongs to a node ID in this editor, not to its payload. At a ready
  boundary, stop **before** dispatching the marked node. A skipped branch never breaks.
  Step at idle executes one ready node; Step at a pause executes the indicated node
  once and pauses before the next. Continue bypasses only that stop. Pause in flight
  drains the current batch before another dispatch; Stop aborts even when paused.
  Edits and load invalidate pending work. Do not persist debugger state or copy marks.
- Retry only explicitly transient outcomes. Retries must be reproducible
  without external services: **Signal** is a local text source gated by a per-run latch.
  Until the user sends the signal it reports a retryable wait; once sent it emits the
  snapshotted branch text. Allow three total attempts (1 s then 2 s backoff); show
  attempts, exhaustion, recovery and cancellation in the trace. No artificial errors
  keyed by node ID. Invalid predicates, cycles and missing inputs are permanent.
- Owners: `examples/flow/execution.rs` schedules, `jobs.rs` computes, the example host
  and controls project the debugger, and `src/session.rs` guards the public lifecycle.
  Prove overlap with a deterministic barrier or executor, not a stopwatch. Exercise
  single stepping, breakpoints before work, both retries, a permanent failure, stale
  result isolation, and stop while computing, waiting, paused and transferring.

### 26.21 As built: background jobs and debugging

Select an executable card or relay and press **F9**, or use its inspector or context
menu. **Run** pauses before dispatching a marked node. A skipped node does not stop a
run. **Pause** drains the current batch. **Step** (F10) from idle or paused executes one
ready node, including its retry policy. **Continue** resumes at the indicated node;
**Stop** cancels the run. Ctrl/Cmd+Enter toggles Run/Stop, not Continue. Shortcuts apply
when the canvas has focus. Marks survive ordinary edits, not deletion, Reset or Load.

Add **Signal** and connect it to Log. Run and click **Send signal** on the card or in
the footer during backoff. The next attempt delivers the run's branch text. Without
a signal, the log shows two waits (1 s and 2 s) and failure on attempt 3. The latch is
shared within one run and clears on restart. Branch syntax errors are not retried.

The local engine owns four GPUI background task slots per run. It polls handles without
blocking and publishes batch results in dispatch order. A waiting retry occupies no slot.
The 800 ms presentation interval starts after computation. The current host requests
frames while computing (including backoff) and transferring, not while paused or finished.
Cancellation discards results; it cannot preempt a computation already executing in a
worker. `RunSession::control` checks both revisions. Engines without debug controls keep
the previous host-paced protocol.

- `scripts/cargo.sh test -p gc-flow` with and without default features: 64 library tests
  and 5 custom-engine tests in each configuration. `scripts/cargo.sh test -p gc-flow
  --example flow`: 33 tests. Native build and rustfmt check passed. Controlled dispatch
  exercised four outstanding jobs, reverse completion, cancellation and late results;
  injected time covered both retry deadlines. This is not a throughput measurement.
- Linux/Xvfb: three independent wires moved in the same frames, while successive F10
  presses completed one and then two of six nodes. Verified pre-dispatch marks, skipped
  marks, live toggles, Pause/Continue, stop during pause and retry, no persisted marks,
  and invalidation on input change. Signal recovered on attempts 2 and 3 in separate runs
  and exhausted without a signal. No macOS, native Wayland or HiDPI verification.

### 26.22 Subflows, value inspection, run history and large scenes

- A subflow is a group and its nested descendants, not a second document dialect.
  **Run group** evaluates those nodes and the transitive producers needed for their
  inputs, not unrelated nodes or consumers outside the boundary. Respect branch decisions,
  relays, breakpoints and cancellation. Expose crossing input/output wires; internal
  results remain inspectable even when a consumer is outside the scope. The library can
  retain a reusable snapshot of a group. Instantiation creates a new editable group with
  fresh IDs, internal wires and independent drafts in one history edit. External wires
  never attach silently. Nested groups can be saved and run independently.
- Distinguish draft preview from measured data. `ExecutionRun::preview` exposes typed,
  bounded input and output samples by port, captured by the scheduler without parsing log
  text. Queued, skipped, disconnected, failed and not-taken ports must not imply a value
  was delivered. Use the same data in the inspector and historical runs.
- Run history is not document undo. Keep a bounded in-memory timeline across runs, edits
  and loads with immutable node labels, logical steps, outcomes, branch context, scope and
  data samples. Navigation to a live node requires matching document identity; a reused ID
  is insufficient. Browsing old records must not replace the live run, document or view.
  Library templates, samples and timeline are session-only, not graph JSON.
- The current `src/ui.rs` visits all nodes and reroutes all wires to paint and pick.
  Cache accepted world frames and routed paths by graph revision and route, index their
  bounds, and query only candidates in paint order. Keep crossing wires when both ends
  are offscreen. Reuse geometry for pan, zoom and run-state changes. Fall back to live
  geometry for a move or resize preview. Preserve the minimap's full extent while bounding
  its primitive count on large graphs. Custom hosts opt into cached routing explicitly.
- Verify nested scope and copy isolation, partial failure, active vs skipped data, history
  eviction and old IDs, then compare indexed and exhaustive candidate membership, route
  counts and elapsed time on the same synthetic scene. Report warm queries separately
  from building the cache; do not call a CPU query time a frame time.

### 26.23 As built: group execution, previews, history and indexed scenes

Select a group header. **Run group** runs the nested members and the producers they
depend on, not the other consumers of those producers. The inspector shows incoming
and outgoing boundary values. **Save subflow** adds a snapshot to the searchable library;
**+** inserts an independent instance. Reconnect external inputs explicitly. Up to eight
templates of at most 8 MiB each live in the session. A placed instance is an ordinary
editable group, saved in v1 files. There is no live link to the template.

**Received** is an input delivered to a node, **Produced** is a computed output.
The live card can preview a value before it is received. Text samples retain up to
128 Unicode scalar values and the full length. **History** keeps 20 runs in memory,
up to 512 events and 256 node snapshots per run, with truncation indicated. Select a
run and click a coloured step to navigate its trace. Long histories combine steps into
at most 20 segments. The data panel shows that node's last observed values in the run,
not a replay of its memory at each event. Elapsed time includes pauses and animations.
**Reveal** is available only while the document and input revisions match.

`Scene::prepare` indexes accepted frames and route bounds. A route change rebuilds paths;
pan, zoom and trace changes reuse them. The editor uses live geometry during move/resize.
Above 256 nodes the minimap groups frames into at most 256 background bins, plus selection.
A debug-build CPU measurement with 2,560 nodes and 2,520 SmoothStep wires over 20 pans
took 57.795 ms with exhaustive projection, 5.519 ms to build the scene, then 0.084 ms
for all warm queries with no rerouting. Both paths returned the same ordered candidates.
These are query times, not frame times. Reproduce with:

```sh
scripts/cargo.sh test -p gc-flow --no-default-features measure_scene_queries -- --ignored --nocapture
```

- `scripts/cargo.sh test -p gc-flow` with and without default features: 71 library and
  5 public API tests per build; the ignored measurement ran separately. Example: 40 tests.
  Native build and `rustfmt --check` passed.
- Linux/Xvfb: ran nested and independent groups, verified scoped breakpoints and exports,
  restored separate template drafts, and checked sample history after replacing a document.
  A 2,402-node / 1,201-wire window supported picking a crossing wire with both ends offscreen,
  route changes, drag/resize, undo, pan, zoom and minimap navigation. No macOS or HiDPI proof.

### 26.24 Composite nodes, drill-down and dynamic registration

The accepted graph stays flat. A group owns parent-relative child frames and stores
only its expanded rectangle and `collapsed` flag. A compact subflow is a **projection**,
not a card in the execution graph. Folding, moving and wiring it must not discard hidden
nodes, rewrite their IDs, change payloads or duplicate execution. The same `Edit::Collapse`
and undo record handle a card and a group. A reroute cannot fold.

- `Projection` derives the visible `Flow` for the root or one entered group. A collapsed
  group becomes one compact card with its original ID. Hide descendants and internal
  wires. Derive typed proxy sockets for crossing endpoints, unconnected inputs and
  available outputs. Use stable document/handle order, coalesce fan-out, respect single
  inputs and keep original wire IDs. Route, hit-test, select, fit and build the scene from
  that same projection. Map proxy edits back to leaf endpoints by the projection revision
  before committing them to the real document. Never persist a synthetic endpoint.
- **Open** enters a group without changing its folded state. Show only its descendants,
  retaining world coordinates, and fit on entry. Return via breadcrumbs or Back with
  the parent's camera restored. Nested groups are independent. New children, pasted
  fragments, templates and inserted presets belong to the current group. Navigating
  does not touch document history. Reveal from logs must make a hidden node visible.
  Running a group still uses its actual dependency closure, including upstream imports.
- A pure `NodeCatalog` registers owned node definitions at runtime and creates new
  typed instances through the ordinary validated graph and history APIs. A definition
  is not a renderer or an evaluator: those still belong to the host. The example's
  **Save preset** captures a configured card with its portable value; its library can
  add independent instances without a restart or a new document schema. Registration
  keys are distinct from the node kind and from per-instance IDs.
- Prove no synthetic data leaks into JSON or the scheduler, including reconnect, undo,
  nested entry, hidden selection, input replacement, unrelated branches, template
  insertion, scene invalidation and a runtime kind supplied by an external consumer.

### 26.25 As built: composite editing and runtime presets

Select a group and choose **Compact**. **Expand** restores its original frame. The
compact card exposes outputs, free inputs and crossing connections; one output can
feed multiple wires. Its ports resolve to the original node, direction and key. The
inspector shows the internal owner, type and last measured value. The canvas counts
visible items; Run counts the real operations, not the compact cards.

**Open**, double-click on the header or Enter on a selected group opens its contents.
Use **Back**, Esc on the canvas, or an ancestor breadcrumb to return. Entering does not
unfold the group. A new Run or Step there uses the group's dependency closure. Opening
a paused node from the log reveals its enclosing groups without replacing the run.
Auto layout inside a group places its content relative to the group inset, not the
root origin. It does not resize the enclosing frame. Saving from inside a group writes
the root camera and the canonical graph, never the current projection.

Use **Save preset** on a configured card. The library keeps eight session-local presets;
search by name or value and place a fresh copy with **+**, drag or the connection picker.
`NodeCatalog<D>` accepts host-defined runtime cards independent of GPUI. `register` stores
a portable definition; `instantiate` supplies a new identity, parent and coordinates;
`insert` records the card and optional wire together. `remove` unregisters a definition
without invalidating placed nodes. See `crates/gc-flow/tests/dynamic_nodes.rs` for an
external audio node with typed ports. Adding a definition does not supply a renderer
or an execution engine.

- `scripts/cargo.sh test -p gc-flow` with and without default features: 80 library,
  5 engine and 3 dynamic-node tests per configuration; the ignored scene measurement
  passed separately. The native example's 43 tests, build and rustfmt check passed.
- Linux/Xvfb: tested compact, expand, undo/redo, v1 round trip, typed mismatch,
  replacement, fan-out, picker creation and rewiring at 50/100/200%. Checked two levels
  of navigation, hidden-node reveal during pause, scoped execution, independent presets,
  scoped drop, paste and repeated layout with a nonzero group origin. No macOS or HiDPI run.

### 26.26 Plug-in nodes, explicit conversion and automatic checks

The extension boundary is trusted Rust registration, not loading executable code from
a graph. A versioned unary `NodePlugin` declares its own configuration, validation,
input and output socket types, and pure evaluation. `PluginRegistry<W>` binds those
declarations to a host-specific widget. Registration must reject duplicates, invalid
defaults and ambiguous automatic conversions. The host has one registration point;
neither the scheduler, library, picker, storage nor inspector switches on plug-in names.
Only a stable kind, version and portable configuration travel with a document.

- The example registers **Scale**, with a native segmented multiplier widget, plus
  **Format** (finite number to text) and **Parse** (trimmed text to finite number).
  Widget state is owned by the individual card. Graph undo retains it; paste and presets
  instantiate a fresh copy. Live preview and background jobs share the same operations.
  Earlier v1 data stays readable. A missing plug-in, wrong version or rejected configuration
  cannot partially replace the document.
- Direct graph edges stay strictly typed. A host opts into a directed conversion pair.
  A mismatched drop is a proposal for a visible converter and two valid wires, never an
  implicit cast. Translate compact endpoints to leaves and preserve an existing wire's
  ID on replacement. Validate the final batch and commit it once. Prefer a direct match
  on body drops. Never steal an occupied input on a body drop. Locked, invalid or stale
  proposals leave the graph intact.
- Workflow diagnostics complement document validation. Recompute on graph or draft
  changes, not every animation frame. Flag disconnected required inputs, actual cycle
  members, invalid conditions and invalid plug-in values when known. Report by stable
  node ID, provide a way to reveal a hidden cause, and drop stale diagnostics. Keep the
  debugger's partial execution semantics: errors on one path do not prevent valid work
  elsewhere. No background execution triggered by diagnostics.
- Prove an independent plug-in, widget editing and round trip, two-way conversion, invalid
  and non-finite input, scoped and projected wiring, undo/redo and diagnostic recovery
  using both pure tests and the actual example window.

### 26.27 As built: typed extensions and workflow checks

The **Extensions** section and the connection picker share the card registrations.
Try Number → Scale → Log: the second drop inserts Format. Switch Scale to 4× and
run with Number set to 21. The inspector reports a numeric 84 at Scale and the
Log receives text. Drag Branch's active output to Meter for the opposite conversion.
Set the inspector's `branch` input to `12.5` rather than its default `main`. This input
belongs to a run, not to the saved file.

**Checks** shows the number of findings across the whole graph. Open it to reveal
a problem inside a folded group. A missing input, invalid condition, dependency cycle
or failed conversion is advisory: independent paths can still run. Only the actual
cycle members are marked. Checks skip unknown Signal values and inactive outputs;
they cannot guarantee runtime success.

`NodePlugin` is a trusted, pure unary operation on text or finite numbers, paired with
a host widget by `PluginRegistry<W>`. See `crates/gc-flow/tests/plugins.rs` for a
headless host and `crates/gc-flow/examples/flow/plugins.rs` for the Kit controls.
The example registers compiled Rust callbacks, not shared libraries or scripts.
A saved configuration has to match its registered kind and version. The conversion
policy is opt-in; hosts without one still reject mismatched drops.

- Passed in both UI and headless configurations: 88 library and 12 external tests;
  the ignored scene measurement passed separately. The 64 example tests, rustfmt
  check and windowed build passed.
- Linux/Xvfb: verified both conversion directions, lock, retained wire identity,
  compact and entered groups, single-step undo/redo, Scale and narrow-gap placement
  at 50/100/200%, picker, preset, copy independence and JSON reload. Invalid plug-in
  kind, version and config were rejected without replacing the current graph.
  Revealing and fixing a hidden condition cleared its diagnostic. A failed Parse left
  an independent Log running; zero restored the complete run. No native Wayland,
  macOS or device-scale verification.

### 26.28 Studio: a dense native graph sample

`studio` is a second `gc-flow` host, not a different editor engine or a media
backend. Its composition follows a desktop graph workspace: window strip and
document tabs over a narrow tool rail, gridded pane with floating graph and run
controls, and a collapsible workflow overview. The starter scene is deliberately
larger than the viewport. Fit and the minimap expose the full graph.

- Each sheet owns a typed document, camera, selection, topology history and
  parameter entities. Parameter fields belong to the card, not to a renderer or
  inspector row. A favorite references a node and parameter; deleting a node
  cannot leave an editable phantom. Native prompt editors retain focus and text.
- `FlowHost` supplies optional canvas appearance, not a fork of the hit testing,
  wire routing or card layout. The existing host retains its defaults. The same
  map bounds drive painting, clipping, input and zoom exclusion.
- Run is a local graph rehearsal: preflight required sockets and cycles, show the
  actual dependency order and transfers, and invalidate the trace on edits. No
  model downloads, media inference, file access or server. Use only controls
  with a working action. Verify navigation, parameter edits, overview, typed
  wires, map, run and cancellation in a real native window.

### 26.29 As built: Flow Studio

Run `cargo run --locked -p gc-flow --example studio`. The editor opens six in-memory
sheets with independent cameras and drafts. The starter scene has 17 cards and 23
typed wires. Press **F** to fit the whole scene. Search **Nodes** by name or `#8`
to return to the prompt. Hover a field and select its star to pin it in
**Parameters**. Click a choice to advance, Shift-click to go back. Drag a header
to move the card; double-click an empty patch to choose a new node.

**Run** checks inputs and cycles, then animates the graph in dependency order.
It does not load models or generate video. Stop cancels the rehearsal. Closing
the window discards all changes. The `flow` example retains its existing theme,
JSON format and zoom range.

On Linux/Xvfb the starter graph completed eight layers. Native checks covered
cancellation and missing inputs, editing a pinned field and a multiline prompt,
sheet switching, socket rejection and replacement, undo, collapse, pan and map
navigation. Checked Fit and node reveal at 1568×1268 and 1024×640. Verified the
original editor still loads a v1 graph and navigates its default map. The library
passed 90 tests (one separate measurement ignored); `flow` passed 64 and `studio`
passed 3. No native Wayland, macOS or device-scale coverage.

### 26.30 Studio: editing detail, wire clarity and node discovery

The document is still the authority for topology. A tab owns its camera and
parameter entities. Transient gestures belong to the active window, not the file
or the undo journal. Preserve the existing dark workspace at its opening zoom.

- The graph surface distinguishes an idle hover from a selected card and its
  incident links. Do not change bounds, stacking or press ownership. At overview
  scale reduce detail: show identifiable titles and type cues instead of miniature
  inputs, reduce socket and midpoint clutter. Full controls and pinned fields keep
  their original state across zoom changes.
- Drag a numeric readout horizontally to preview bounded steps relative to the
  press. Use screen pixels independent of zoom. Commit on release; Escape, losing
  the press, switching sheet or deactivating cancels. Both field mounts see the
  same value. Keep the existing +/- click targets.
- Route Studio's Béziers with deterministic separation of overlapping paths and
  detours around intervening cards. Cache by revision. The same path drives stroke,
  picking and transfer markers. Leave explicit straight and step choices intact.
- The starter graph and Add palette use one catalog of native card constructors.
  Double-click, Shift+A, Add and dropping a loose link all open the same searchable
  chooser. Filter by direction and socket on a wire drop. Only confirmation builds
  editors, allocates IDs and inserts one undoable change. Dismissal never edits a
  sheet. Prefer keyboard navigation, preserve text editing, and keep the chooser
  on screen even near a corner.
- Verify drags from both field mounts, cancelled edits, search and automatic wiring,
  sheet switching, selection, zoom, fit and wire picking in the sample window.

### 26.31 As built: Studio interactions

**Shift+A**, the rail's Add button or a double-click on the grid opens the same
16-kind picker. Search for a name, category or port; use the arrow keys and Enter,
or click a row. Drop a loose cable on the grid to list compatible ports only.
Ctrl+Alt-drag from a connected input to choose a new producer. One Undo removes
the new card and restores the previous wiring. Esc or a click outside cancels.

Drag a numeric reading on a card or in Parameters. Every eight horizontal screen
pixels adjust the value by one step. Both copies preview the change; release to
commit, or press Esc to discard it. The +/- controls still work independently.

The editable canvas gives way to value summaries below 65% zoom, titles and
socket-color cues below 42%, and silhouettes below 23%. Pinned fields remain
editable. Selection emphasizes incident cables. Studio plans Bézier detours in
world space after graph edits, not during pan or zoom. Closely spaced outputs
can share a corridor without sharing a turn. This is bounded avoidance: during a
move or if no clear detour is found the ordinary Bézier remains available.

Linux/Xvfb: verified scrub preview, Esc and window deactivation, pinned edits,
hover and selection, link picking and undo, forward and reverse picker attachment,
mouse and keyboard selection, compact placement and the 17-node rehearsal. The
library passed 90 tests (one measurement ignored), `flow` 64 and `studio` 15.
Both examples built, and the default host still loaded the v1 graph and navigated
its map. No native Wayland, HiDPI or macOS verification.
