# Contributing to GPUI Components

For a small fix, open a pull request directly. For a new component, a change to the CLI’s JSON output, or a new dependency, [open a feature request](https://github.com/reoring/gpui-components/issues/new?template=feature_request.yml) first. Describe the app you’re building and what the current API makes difficult.

Check [existing issues](https://github.com/reoring/gpui-components/issues) before [reporting a bug](https://github.com/reoring/gpui-components/issues/new?template=bug_report.yml). Follow the [Code of Conduct](CODE_OF_CONDUCT.md). Report security concerns [privately](SECURITY.md), not in an issue or PR.

## Start with a local build

Fork the repository, clone your fork, and create a branch from `main`. Run the commands below from the repository root. The project uses Rust 2024, tested with Rust 1.100.0, and pins GPUI Kit to `=0.11.0`. Use `--locked` and keep the lockfile unchanged unless the change requires a dependency update.

The CLI needs no display or GPUI build. Start here to check your toolchain:

```sh
cargo build --locked -p gc-cli
export PATH="$PWD/target/debug:$PATH"
gpc component Button
cargo test --locked -p gc-cli --lib
```

Build one package per command. A workspace-wide build unifies features across windowed and headless GPUI hosts, so don’t use `--workspace` or `--all`. Use Cargo directly; the VM and remote wrappers in `scripts/` are for the project’s build hosts.

## Choose where the change belongs

### Component or showcase

A showcase is a runnable example with sample data. Check `gpc component <Name>` before adding one: GPUI Kit already supplies the underlying controls. Don’t edit the [generated catalog](catalog/gpui-component.json) by hand.

1. Follow the [button example](crates/gc-gallery/src/showcases/button_variants.rs). Give the showcase a unique kebab-case ID and a `Subject::Component` matching the component name. Keep fixtures deterministic and use theme tokens rather than hard-coded colors.
2. Declare the module in [showcases/mod.rs](crates/gc-gallery/src/showcases/mod.rs) and add it to `all()` in the [gallery registry](crates/gc-gallery/src/lib.rs). For a component’s first showcase, add the component to `component_categories()` exactly once.
3. Run `cargo test --locked -p gc-gallery --lib` and preview the showcase in both modes.

If a reusable view needs dependencies beyond GPUI Kit, discuss a separate crate rather than making a template depend on other workspace crates. For example, see [gc-markdown](crates/gc-markdown/).

### Template

Keep each template in one Rust module using only `std` and `gpui_kit`. Take plain data, emit events, and keep example data in the showcase. Document `# Use` and `# Adapt`, register the file in [`templates!`](crates/gc-templates/src/lib.rs), and add a showcase with the same ID and `Subject::Template`.

Follow the [template guide](docs/guide/03-templates.md#add-a-template-to-the-library). Format the module directly with `rustfmt --edition 2024 <file>`. With `jq`, Perl and the dependencies cached, run `scripts/check-templates.sh` to verify that each copied template builds on its own.

### Theme

Copy [neutral.json](crates/gc-themes/themes/neutral.json) to a new kebab-case filename in the same directory. The build discovers it automatically. Include a description, complete light and dark variants, and only [bundled fonts](crates/gc-themes/fonts/). Follow the [theme guide](docs/guide/04-themes.md) and check contrast and font resolution with `gpc render --check-pack-file <path-to-json>` after building the renderer below.

## Check the result

Run the tests for the package you changed. For a bug fix, include a regression test where practical. To inspect a UI change without a display, replace `button-variants` with your showcase ID:

```sh
cargo build --locked -p gpc-render
gpc render button-variants --pack slate --theme light
gpc render button-variants --pack slate --theme dark
```

Inspect the PNGs in `out/`. A render captures one frame, not an interaction. For keyboard, focus or pointer changes, run `cargo run --locked -p gc-gallery -- button-variants` on a desktop or follow the [Drive guide](docs/guide/05-drive.md) for headless checks. For changes to the static website, use the [local preview instructions](README.md#publish-the-gallery-on-github-pages).

## Open a pull request

Target `main` and keep the diff focused. Explain what changed for users, link the relevant issue, and list the commands you ran and any checks you couldn’t run. For UI changes, attach before/after screenshots in light and dark mode with the showcase ID and theme. Use sample data and keep local `out/` and `target/` artifacts out of the PR.

The Pages workflow does **not** run on PRs. Maintainers review changes and verification notes before merging. The public gallery deploys only on relevant pushes to `main` or a manual dispatch.

By submitting a contribution, you agree to make it available under both the [MIT](LICENSE-MIT) and [Apache-2.0](LICENSE-APACHE) licenses so recipients can choose either. Identify any third-party material and include its license and attribution.
