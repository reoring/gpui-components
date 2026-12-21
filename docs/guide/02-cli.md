# CLI

`gpc` is the reference for components, templates and themes, and the one interface people and
coding agents share. Every command prints short text for a person and typed JSON with `--json`.

## Commands

| Command | What it answers |
|---|---|
| `gpc component [Name]` | The GPUI Kit catalog, or one catalogued component's API |
| `gpc template [id]` | Every template, one template's manual, or a copy of it |
| `gpc theme [id]` | Every theme, one theme's details, or a copy of it |
| `gpc search <query>` | Components, showcases, templates and themes at once |
| `gpc render <id>` | A PNG of a showcase, drawn without a display |
| `gpc snapshot <id>` | The controls and text of a showcase, or an opted-in application |
| `gpc act <id>` | The result of operating those controls and checking expectations |
| `gpc viewer` | The library site in a native window |
| `gpc gallery <id>` | One showcase in its own window |
| `gpc manifest` | Every command, option, response type and error code |

`render`, `snapshot`, `act`, `viewer` and `gallery` need GPUI, so each is its own executable
next to `gpc`; see [External commands](cli#external-commands). [Drive](drive) explains
`snapshot`, `act`, their step files and the `--app` form for running applications.

## component

```bash
gpc component            # name, kind and summary of every component
gpc component Button     # one component
```

One component's answer is derived from GPUI Kit's rustdoc: the import path, whether it is an
`element` (built in `render` and passed as a child) or a `view` (held as an `Entity`), its
constructors, its builder methods with their signatures, the Kit traits it implements with their
methods, related enums with their variants, the showcases about it and the templates that use it.
The name is matched exactly first, then without regard to case; a miss suggests the nearest names.

The gallery also shows `TerminalView` from `gc-terminal`, which is not part of the Kit catalog.
Use `gpc render terminal` to see it.

## template

```bash
gpc template                              # id, kind and summary of every template
gpc template command-palette              # summary, components used, how to mount it
gpc template command-palette --out src/   # writes src/command_palette.rs
gpc template command-palette --out src/ --force
```

`--out` creates the directory, writes the module byte for byte, and prints the `mod` line to add.
It refuses to overwrite an existing file unless `--force` is given. See [Templates](templates).

## theme

```bash
gpc theme                         # id, name and summary of every theme
gpc theme slate                   # fonts, radius, variants, how to load it
gpc theme slate --out themes/     # writes themes/slate.json
```

Same rules as `template --out`. See [Themes](themes).

## search

```bash
gpc search "data table"
gpc search buton --limit 5
```

Each result names its domain (`component`, `showcase`, `template` or `theme`) and the command that
prints it. Exact names rank first, then prefixes, then substrings, then near misses, so a typo
still finds its target. `--limit` defaults to 20.

## render

```bash
gpc render --list                                    # every showcase
gpc render chat-panel                                # writes out/chat-panel-light.png
gpc render chat-panel --theme dark --out preview.png
gpc render chat-panel --pack slate                   # a registered theme
gpc render chat-panel --pack-file themes/mine.json   # any theme file
gpc render --check-pack-file themes/mine.json        # contrast and fonts, both modes
gpc render --check --pack slate
```

The image is twice the showcase's logical size. Without `--pack` or `--pack-file` the showcase is
drawn in GPUI Kit's built-in theme. The two check forms print each failing colour pair and exit
with 1; they print `PASS` and exit with 0 when the theme is clean.

## viewer and gallery

```bash
gpc viewer                           # the library site as a window
gpc viewer --theme dark
gpc gallery --list
gpc gallery settings-page --theme dark
gpc gallery document-workspace --pack quartz
gpc gallery document-workspace-compact --pack quartz --theme dark
```

Both need a display. Without one they fail with `ERR_DISPLAY_UNAVAILABLE` instead of running
invisibly.

## JSON responses

Every command that answers data takes `--json`, anywhere after the command name.

A success, on stdout with exit code 0:

```json
{
  "apiVersion": 1,
  "type": "template.detail",
  "data": {},
  "meta": {"answeredBy": {"cli": "0.1.0", "kit": "0.11.0"}}
}
```

A failure, also on stdout when `--json` was given:

```json
{
  "apiVersion": 1,
  "error": "Unknown template: nosuch",
  "code": "ERR_UNKNOWN_TEMPLATE",
  "suggestions": [{"name": "find-bar", "reason": "Name differs by 7 edit(s)"}]
}
```

| `type` | Command |
|---|---|
| `component.list`, `component.detail` | `component` |
| `template.list`, `template.detail`, `template.write` | `template` |
| `theme.list`, `theme.detail`, `theme.write` | `theme` |
| `search` | `search` |
| `render.list`, `render` | `render` |
| `snapshot`, `surface.list` | `snapshot` |
| `act` | `act` |
| `manifest` | `manifest` |

Exit codes are the same everywhere: 0 when the command answered, 1 when it failed, 2 when the
arguments were not understood. Branch on `code`; the wording of `error` may change.

## Error codes

Codes are append-only: one is never removed, and its meaning never changes.

| Code | Meaning |
|---|---|
| `ERR_UNKNOWN_COMMAND` | No built-in command and no `gpc-<name>` executable has that name |
| `ERR_INVALID_ARGUMENT` | An argument or option value is invalid, or an option is unknown |
| `ERR_MISSING_ARGUMENT` | A required argument or option value was omitted |
| `ERR_UNKNOWN_COMPONENT` | No component matched the name |
| `ERR_UNKNOWN_SHOWCASE` | No showcase matched the id |
| `ERR_UNKNOWN_TEMPLATE` | No template matched the id |
| `ERR_UNKNOWN_THEME` | No theme matched the id |
| `ERR_THEME_INVALID` | A theme file is not valid, or breaks a rule every theme obeys |
| `ERR_CATALOG_INVALID` | The component catalog could not be read |
| `ERR_FILE_EXISTS` | `--out` would overwrite a file and `--force` was not given |
| `ERR_WRITE_FAILED` | Writing an output file failed |
| `ERR_RENDER_UNAVAILABLE` | No renderer could be created on this machine |
| `ERR_RENDER_FAILED` | Drawing or reading back the frame failed |
| `ERR_DISPLAY_UNAVAILABLE` | A windowed command was run without a display |
| `ERR_EXTERNAL_COMMAND` | A `gpc-<name>` executable did not answer in the expected shape |
| `ERR_UNKNOWN` | A failure without a more specific code |

Drive's target, action, policy and expectation errors are listed with recovery advice in
[Drive](drive#errors).

## External commands

`gpc` has no GPUI dependency. A command that needs the toolkit is its own executable, the way
`git` does it:

- `gpc <name> …` runs `gpc-<name>` from the directory `gpc` itself is in, with the arguments
  unchanged, and returns its exit code.
- `gpc-<name> describe` prints that command's manifest as JSON, which is how `gpc manifest` lists
  it.

Adding a command is adding an executable; nothing existing changes.

## manifest

```bash
gpc manifest --json
```

One call tells an agent everything it can run: each command's arguments, options with their types
and defaults, response types, examples and exit codes, then the full list of error codes.
