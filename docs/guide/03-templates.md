# Templates

A template is a page, an overlay or a block of an application as one Rust file. It depends on
`gpui_kit` alone, so it compiles unchanged inside your application. You copy it, and from then on
it is yours to change: nothing links back to this library.

## Copy one

```bash
gpc template                                  # what exists
gpc template data-table-page                  # its manual
gpc template data-table-page --out src/       # writes src/data_table_page.rs
```

Add the `mod` line the command prints, then mount the template's view as its `# Use` section
shows. [Getting Started](getting-started#add-a-template) walks through a complete example.

## What exists

| Template | Kind | Category |
|---|---|---|
| `app-shell` | page | Shell |
| `tab-strip` | block | Shell |
| `nav-list` | block | Shell |
| `settings-page` | page | Settings |
| `profile-page` | page | Settings |
| `shortcuts-page` | page | Settings |
| `theme-menu` | block | Settings |
| `settings-form` | page | Form |
| `form-dialog` | overlay | Form |
| `data-table-page` | page | Table |
| `live-table` | page | Table |
| `master-detail` | page | Table |
| `detail-panel` | block | Table |
| `connection-list` | page | Table |
| `list-toolbar` | block | Table |
| `dashboard-page` | page | Dashboard |
| `kanban-board` | page | Dashboard |
| `sign-in-page` | page | Sign-in |
| `chat-panel` | page | AI Chat |
| `qa-thread` | block | AI Chat |
| `welcome-page` | page | Content |
| `notification-center` | page | Content |
| `page-header` | block | Content |
| `property-sheet` | block | Content |
| `empty-and-error-states` | block | Content |
| `find-bar` | block | Tools |
| `code-view` | block | Tools |
| `file-tree` | block | Tools |
| `icon-picker` | block | Tools |
| `command-palette` | overlay | Overlay |
| `confirm-dialog` | overlay | Overlay |
| `review-dialog` | overlay | Overlay |
| `about-dialog` | overlay | Overlay |

The kind says how a template is mounted:

- A **page** fills a window or a main region.
- An **overlay** is opened above the window's content and dismissed.
- A **block** is placed inside a page and has its own size along one axis.

Two tables: `data-table-page` holds a few hundred rows itself and searches, sorts, pages and
multi-selects them. `live-table` reads rows the application owns and replaces, in place, draws
only those in view (the same frame cost at a hundred thousand rows), and leaves sorting and
filtering to the application; Enter on the selected row or a double click asks the application
to open the row (`RowActivated`).
### Which sidebar

For a sidebar, pick by what it holds. `nav-list` is a flat list of sections with icons and
badges, a filter, collapsible sections, keyboard navigation and a compact icon-only form for a
rail; it draws only the rows in view, so hundreds of items stay fast. The Kit's `Sidebar` is a
stateless menu with nested sub-menus, a header and a footer, without filter or keyboard cursor:
pick it for a short, fixed menu. `file-tree` is for a hierarchy of any depth whose rows are
selected before they are opened.

### Which conversation

`chat-panel` is a page of its own: a transcript that scrolls itself, messages on two edges, a
reply that streams in, a prompt whose Send turns into Stop. `qa-thread` is a block inside a
column that holds other things, for questions whose answers take minutes and come with what
they rest on: the unit is an exchange (an ask and what came of it), only the newest is open
and earlier ones are a row each, the answer runs the column's full width with its sources and
the steps that made it folded under it, and while an answer is being made the steps are what
is shown.

## What a template gives you

Every template has the same shape, so the second one is easier than the first:

- **A view type with a `new`**, or for a dialog a function that opens it.
- **Input types defined in the file**: plain structs and enums of strings, numbers and flags. A
  template never names a type of your application.
- **Events out.** A template tells you what the person did (`Saved`, `Chosen`, `Closed`) and
  never performs the action itself. Dialogs report through a callback with a plain choice.
- **A manual in the module documentation.** The first paragraph says what it is. `# Use` shows
  how to mount it and what the window must provide. `# Adapt` lists what you are expected to
  change. `# Keys` lists keyboard and focus behaviour.
- **Logic you can test without a window.** Ranking, filtering, sorting and validation are free
  functions with unit tests in the same file, and they come along when you copy it.

## What it expects from your application

- `gpui_kit::init(cx)` has run, and the window's root is the Kit's `Root`.
  `gpui_kit::open_window` does the second for you.
- Overlays draw in the layers `Root` provides, so they need nothing more.
- Icons outside the Kit's default set come from your application's asset source;
  `gpui_kit::assets::AllAssets` has all of them.

## See it before you copy it

Each template has at least one showcase: the template mounted with sample data, which is also its
compile-checked usage example. A second showcase shows another state, such as a typed query or an
empty list.

```bash
gpc template chat-panel            # lists its showcases under Examples
gpc render chat-panel-busy         # draws one into a PNG
gpc gallery chat-panel             # opens one in a window
```

The site's Templates page shows the same showcases live.

[Drive](drive#step-files) checks a showcase's interaction without a display. Its step files
live in `crates/gc-gallery/drives/`; each ends with expectations about what changed. The
snapshot sweep also reports accessibility issues, including unnamed and inert controls.

## The rules a template obeys

1. **One file, `gpui_kit` only.** It imports `std` and `gpui_kit` and nothing else.
2. **The module documentation is the manual**, with `# Use` and `# Adapt`.
3. **Plain data in, events out.**
4. **No sample data.** Sample content lives in the showcase.
5. **Theme tokens only.** Colours, corner radii and shadows come from the theme, so a template
   follows whatever theme the application loads.
6. **Deterministic.** No file, network, clock or random input.
7. **Logic is testable without a window.**
8. **Nothing dead.** What did not generalise from the application a template came from was left
   out, not kept behind an option.

The authoritative text is the module documentation of `crates/gc-templates/src/lib.rs`.

## Add a template to the library

1. Write `crates/gc-templates/src/<module>.rs`, obeying the rules above, and format it with
   `rustfmt --edition 2024 <file>`: `cargo fmt` does not reach the template files, and a copy
   that the application formats should not differ from its template.
2. Register it with one line of the `templates!` list in `crates/gc-templates/src/lib.rs`:
   `<module>: "<id>", "<Title>", <Page|Overlay|Block>, "<Category>";`
3. Write its showcase, `crates/gc-gallery/src/showcases/<module>.rs`, with
   `subject: Subject::Template("<id>")`, and list it in `showcases/mod.rs` and in `all()`.
4. Run `scripts/check-templates.sh`. It copies every template into a crate whose only dependency
   is `gpui-kit` and builds it, which is what proves rule 1.
5. Render the showcase in both modes and in a theme with a large radius and one with none, and
   look at the result.

## Where they came from

Thirteen templates were extracted from a real GPUI Kit application, a note-taking editor: its
window frame, tab strip, find bar, file tree, command palette, dialogs, forms, about box,
assistant panel, onboarding, shortcuts, icon picker and settings bindings. Extraction kept the
interface pattern and dropped the domain. Nine were written against the Kit for needs every
application has: settings, sign-in, dashboard, data table, master-detail, kanban,
notifications, profile, and empty and error states. Taillamp, a native Kubernetes UI built on
this library, returned its virtualized live table (`live-table`), detail panel
(`detail-panel`), navigation list (`nav-list`) and connection list (`connection-list`), and
the title bar, rail, detail column and status message of `app-shell`, with the Kubernetes
domain dropped; it copies them back from here, so its later improvements (column widths that
follow the font, the primary column, square frames) are made here first. In a second round it
returned its list toolbar (`list-toolbar`), page header (`page-header`), property sheet
(`property-sheet`), theme menu (`theme-menu`) and read-only code view (`code-view`).
The harness app, a native window over an agent engine, returned the thread in which a person
asks about a standing question (`qa-thread`); it was written here from that application's
design before the application drew it.
