# GPUI Components

Explore GPUI Kit components in a live viewer, look up their Rust APIs with `gpc`, and copy a working page into your app. The component catalog comes from GPUI Kit’s rustdoc. Each template is a single Rust file you can edit without depending on this workspace.

**[Try the interactive demo](https://reoring.github.io/gpui-components/demo/)** · [Browse previews](https://reoring.github.io/gpui-components/) · [Getting started](docs/guide/01-getting-started.md) · [CLI](docs/guide/02-cli.md) · [Templates](docs/guide/03-templates.md) · [Themes](docs/guide/04-themes.md) · [Drive](docs/guide/05-drive.md)

<a href="https://reoring.github.io/gpui-components/demo/?theme=slate&amp;preview=dashboard-page">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/dashboard-page-dark.png">
    <img src="docs/images/dashboard-page-light.png" alt="Browse the gallery: Dashboard template in Slate, with a period selector, sales metrics, revenue and order charts, and recent activity">
  </picture>
</a>

## Try it locally

This is a prototype built from source against **GPUI Kit 0.11.0**. Run the commands from the repository root with Rust 1.100.0. Build one package at a time: windowed and headless GPUI hosts need different Cargo features.

**Browse the library** in a native window. Open **Templates → Dashboard page** to try the example above, or switch themes to compare the same layout in light and dark mode.

```sh
cargo run --locked -p gc-viewer
```

The viewer generates missing preview images in the background using Python 3 with Pillow, or `uv`. You don’t need to build the web viewer first.

**Explore from a terminal** without a display. The CLI itself has no GPUI dependency.

```sh
cargo build --locked -p gc-cli
export PATH="$PWD/target/debug:$PATH"

gpc search dashboard
gpc template dashboard-page
gpc component AreaChart
```

`gpc template` shows how to mount the page and which components it uses. `gpc component` shows the import path, constructors, builder methods and examples for one component.

## Use the dashboard in your app

Add `gpui-kit = "=0.11.0"` to your app’s `[dependencies]`. GPUI Kit re-exports GPUI, so you don’t need a separate `gpui` dependency. From your app’s root, with `gpc` still on `PATH`:

```sh
gpc template dashboard-page --out src/
gpc theme slate --out themes/
```

Declare `mod dashboard_page;` in the parent module. The [dashboard module](crates/gc-templates/src/dashboard_page.rs) takes a `Dashboard` value and emits events. When the user picks a date range, handle `DashboardPageEvent::PeriodChanged` in your app and pass the new data back with `set_dashboard`.

The second command writes `themes/slate.json`. Follow the [theme guide](docs/guide/04-themes.md) to load it and register its fonts. Neither command overwrites existing files without `--force`.

## Preview and test without a display

A *showcase* is a runnable example with sample data. Here `gpc snapshot` finds the Wi-Fi switch by name. `gpc act` presses it and `--render` captures the result in the same session.

![gpc snapshot finds Wi-Fi on. gpc act presses the switch and renders after.png with Wi-Fi off.](docs/images/drive.gif)

Run it from the repository root with `gpc` on `PATH`:

```sh
cargo build --locked -p gpc-drive
gpc snapshot switch-states --within '{"name":"Wi-Fi"}'
gpc act switch-states --step '{"do":"press","target":{"name":"Wi-Fi"}}' --render after.png
```

See [Drive](docs/guide/05-drive.md) for assertions and replayable flows. To render a fresh showcase without interacting with it:

```sh
cargo build --locked -p gpc-render
gpc render dashboard-page --pack slate --theme dark --out out/dashboard.png
```

`gpc render` draws the registered showcase in its initial state, not your edited copy or the result of an earlier `act`.

`gpc` discovers tools such as `gpc-render` beside its own executable. For scripts and coding agents, `gpc manifest --json` lists the available commands and `gpc component AreaChart --json` returns structured API data. On failure, branch on `code` rather than the error message.

## Publish the gallery on GitHub Pages

The [gallery](https://reoring.github.io/gpui-components/) loads only static previews. **Try live** opens the selected example in the full GPUI WebAssembly viewer, with the same theme and mode. Use a desktop browser with WebGPU or WebGL 2.

Set **Settings → Pages → Source** to **GitHub Actions**. The [Pages workflow](.github/workflows/pages.yml) builds the viewer on `main` and publishes it at `demo/` alongside `docs/index.html` and `docs/site/`. No generated WebAssembly files are committed.

To preview both locally, run `scripts/build-web.sh` on the [Linux build host](docs/BUILD.md), then:

```sh
mkdir -p out/pages
cp -R docs/index.html docs/site out/pages/
ln -sfn ../web out/pages/demo
python3 -m http.server 8000 --directory out/pages
```

Open <http://localhost:8000/>. To refresh the checked-in previews and catalog after a build, run `python3 scripts/export-pages.py` and commit the updated `docs/site/` assets.

## More examples

For features that need dependencies beyond GPUI Kit, see the standalone crate examples:

- [Markdown with diagrams](crates/gc-markdown/examples/diagrams.rs), [diffs](crates/gc-diff/examples/compare.rs) and [native web views](crates/gc-webview/examples/webview.rs)
- [JSON Canvas](crates/gc-canvas/examples/board.rs), [Excalidraw](crates/gc-excalidraw/examples/drawing.rs) and [force-directed graphs](crates/gc-graph/examples/network.rs)

See [Building](docs/BUILD.md) for the WebAssembly viewer and platform-specific workflows, and the [design record](docs/DESIGN.md) for the crate boundaries and CLI contracts.

## Contributing

Read the [contributing guide](CONTRIBUTING.md) for local builds, tests, and how to add a showcase, template, or theme. You can [report a bug or request a feature](https://github.com/reoring/gpui-components/issues/new/choose) without writing code.

Please follow the [Code of Conduct](CODE_OF_CONDUCT.md). For security concerns, use the [private reporting instructions](SECURITY.md) instead of opening a public issue.

## License

GPUI Components is licensed under either the [MIT License](LICENSE-MIT) or the [Apache License, Version 2.0](LICENSE-APACHE), at your option.

Third-party materials retain their own licenses, including [vendored GPUI](vendor/gpui-pre/LICENSE-APACHE), [theme fonts](crates/gc-themes/fonts/), and [diagram assets](crates/gc-diagram/assets/).
