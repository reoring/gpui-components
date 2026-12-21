# Building

Run these entry points from any directory; relative arguments are repository-relative.
Use the Mac for cold/heavy work, the VM for fast incremental work and Linux-specific rendering.
Both always use `--locked`: never regenerate `Cargo.lock` outside a Kit upgrade. Select packages
explicitly; `--workspace`, `--all`, `clean` and `update` are refused. Do not combine windowed
and headless GPUI hosts in one Cargo invocation (feature unification; DESIGN.md §7).

| Job | Command |
| --- | --- |
| Incremental check / focused tests on the VM | `scripts/cargo.sh check -p gc-cli` / `scripts/cargo.sh test -p gc-catalog` |
| Cold build, changed dependencies, heavy tests | `scripts/remote.sh build -p gc-gallery` / `scripts/remote.sh test -p gc-catalog -p gc-cli` |
| macOS native application | `scripts/remote.sh build -p gc-viewer` (or `gc-gallery`, `gpc-render`, `gc-cli`) |
| Wasm release | `scripts/remote.sh build -p gc-viewer-web --target wasm32-unknown-unknown --release` |
| Warm wasm on the VM | Same arguments to `scripts/cargo.sh` |
| Rustdoc JSON | `scripts/remote.sh rustdoc -p gpui-component --lib -- -Z unstable-options --output-format json` (also `gpui-base`) |
| Build wasm, bindgen remotely, fetch `pkg/` | `scripts/remote.sh web crates/gc-viewer-web/Cargo.toml gc_viewer_web out/web/pkg` |
| Same for the standalone PoC | `scripts/remote.sh web out/web-poc/Cargo.toml gc_web_poc out/web-poc/www/pkg` |
| Sync only / fetch an artifact | `scripts/remote.sh sync` / `scripts/remote.sh fetch target/wasm32-unknown-unknown/release/gc_web_poc.wasm out/remote-gc-web-poc.wasm` |

`web` updates generated `pkg/` files without deleting caller-managed licence notices;
keep the site's HTML, fonts and icons. It runs
`wasm-bindgen --target web --no-typescript` remotely, not a Linux binary on the Mac.
`exec <command...>` runs a tool/binary in the remote checkout under the same lock, e.g.
`scripts/remote.sh exec target/debug/gpc render smoke --out .remote/smoke.png --json`.

`cargo run --locked -p gc-viewer` generates missing card previews in `out/web/assets/thumbs/`
in the background on startup and when switching theme or mode. It builds `gpc-render` if absent.
Use Python 3 with Pillow or install `uv` to fetch Pillow automatically. No wasm build is needed.
`--thumbnails <dir>` uses an existing directory without writing to it.

`build-web.sh` uses `scripts/cargo.sh` on the VM and locked Cargo directly on GitHub Actions
(the wasm, `gpc-render` and `gpc`, one package
per cargo call: building two in one call resolves a different dependency graph and compiles
`syn` again), reads the theme list from `gpc theme --json`, then renders the first showcase of
every component and template in every theme and both modes with `target/debug/gpc-render --pack`
(Linux only; cached in `out/web-renders/`) and reduces them to card thumbnails under
`out/web/assets/thumbs/<theme>/` (needs python3 with Pillow). Measured with six themes: 1044
thumbnails, 10.6 MiB; a first run renders for about three minutes, a cached run for about two.
To assemble the wasm remotely instead, replace its cargo/bindgen stages with
`"$root/scripts/remote.sh" web crates/gc-viewer-web/Cargo.toml gc_viewer_web "$staging/pkg"`
after staging-directory creation; retain the HTML/icon/licence copies and remove local-tool prechecks.
Other caller changes, not applied:
In `gen-rustdoc-json.sh`, replace `cargo rustdoc`
with `"$PWD/scripts/cargo.sh" rustdoc`, retaining `RUSTC_BOOTSTRAP=1`.

`check-templates.sh` builds `gpc` and then every template as its own crate through
`scripts/cargo.sh` when the VM wrapper exists, and through plain `cargo --locked` otherwise
(the Mac; `GPC_CARGO_TOOLCHAIN=1.100.0` selects the VM's toolchain). Its standalone workspace
in `out/template-check/` gets a lockfile pruned from the root `Cargo.lock` by
`cargo metadata --offline` before the locked build; the script fails if that moved any version.

## Scheduling and caches

`cargo.sh` uses `SERIALIZE_VM_TESTS_TARGET=local`, the VM wrapper's shared `short` class,
a 4096 MiB admission budget and two compiler jobs for ordinary build/check/test commands.
Its `RUSTC_WRAPPER` refuses compilation outside this repository, including dependency
build-script compilation. A refusal releases the shared slot, then retries under hard
`exclusive` admission; real compiler/test failures retain Cargo's exit code. Other commands,
custom configuration/toolchains/jobs or compiler environments start exclusive. No nested
VM reservations: invoke this entry point directly. Pressure and occupied slots still apply.
A previously compiled dependency build script can rerun without invoking rustc; this guard
does not intercept that case, so use the remote for dependency/native-build environment changes.
`cargo.sh --decide build -p gc-cli --release` probes classification without executing the
exclusive retry: it may compile repository crates, never Rust dependencies; tests use `--no-run`.
The guard was alternated with unguarded Cargo for native debug and wasm release: all no-ops;
fingerprint file paths, sizes and modification times were unchanged.

Both scripts force the checkout's **root `target/`**, even with
`--manifest-path out/web-poc/Cargo.toml`. No second VM build cache is created. Wasm gets
`RUSTC_BOOTSTRAP=1`; remote commands also enable it for rustdoc JSON. The Mac uses explicit
`cargo +1.100.0`, matching the VM's rustc/cargo 1.100.0; its default `stable` remains 1.96.0.
Installed there: toolchain 1.100.0 with `wasm32-unknown-unknown`, and
`cargo +1.100.0 install wasm-bindgen-cli --version 0.2.129 --locked` (the locked wasm version).
No system software, default-toolchain change or override in another checkout is needed.

Remote location is `reostudion:~/gpui-components-remote/`. Nix/Cargo tool directories are
added explicitly to PATH. A remote OS lock spans **sync → build → fetch**, including callers
from different VMs; crashes leave no stale PID lock to delete. The sync includes tracked and
non-ignored untracked files plus `out/web-poc/`; it propagates deletions but excludes every
`target/`, `.git/` and `.remote/`. Sources are staged locally without build artifacts.
Remote temporary files and generated packages live in `.remote/`. `GPC_REMOTE_HOST` overrides
the SSH host; an unreachable host fails with no local fallback. SSH is non-interactive.
For a corrupt cache, quarantine it under the same reservation:
`scripts/remote.sh exec mv target .remote/target-quarantine` (choose an unused destination),
then rebuild the affected package. Keep the lockfile and toolchain pinned; do not `cargo clean`
or update dependencies. The old PoC-local `out/web-poc/target/` cache is not used by these scripts.

## Measured wall times

Measured 2026-11-25 with `/usr/bin/time -f 'wall=%e exit=%x' <command>` on the VM.
Times include SSH, sync and admission waits. Remote pairs are **first build / immediate repeat**,
not independent empty-cache benchmarks: later packages reuse earlier dependencies. No cold VM
build was run. `L` means `scripts/cargo.sh`, `R` means `scripts/remote.sh`; all rows exited zero.

| Command (prefix + arguments) | VM warm (s) | Mac first / warm (s) |
| --- | ---: | ---: |
| `L`/`R build -p gc-cli` | 2.14 | 6.69 / 0.97 |
| `L test -p gc-catalog` | 1.85 | — |
| `R test -p gc-catalog -p gc-cli` | — | 2.78 / 1.01 |
| `L`/`R build -p gc-gallery` | 4.36 | 29.79 / 1.11 |
| `L`/`R build -p gpc-render` | 1.96 | 21.78 / 1.09 |
| `L`/`R build -p gc-viewer` | 1.81 | 2.49 / 1.05 |
| `L`/`R build -p gc-viewer-web` | 1.87 | 1.04 / 0.96 |
| `L`/`R build --manifest-path out/web-poc/Cargo.toml --target wasm32-unknown-unknown --release` | 2.09 | 41.66 / 1.13 |
| `L`/`R build -p gc-viewer-web --target wasm32-unknown-unknown --release` | 2.20 | 3.01 / 1.10 |
| `R rustdoc -p gpui-component --lib -- -Z unstable-options --output-format json` | — | 17.99 / 5.62 |
| `R rustdoc -p gpui-base --lib -- -Z unstable-options --output-format json` | — | 2.61 / 3.51 |
| `R web out/web-poc/Cargo.toml gc_web_poc out/web-poc/www/pkg` | — | 2.90 / 2.56 |
| `R web crates/gc-viewer-web/Cargo.toml gc_viewer_web out/web/pkg` | — | 4.09 / 3.97 |

Additional per-package tests (`R test -p <package>`, first / warm seconds):
`gc-contract` 9.11 / 2.75; `gc-showcase` 3.48 / 2.79; `gc-templates` 1.75 / 0.98;
`gc-gallery` 2.90 / 1.27; `gc-render` 2.46 / 1.21; `gpc-render` 1.87 / 1.12;
`gc-viewer` 2.44 / 1.21; `gc-viewer-web` 1.29 / 0.97. These tests and rustdoc ran
concurrently through the remote lock; for example the first `gc-contract` waited 5.28 seconds.
`web` measurements start with warm wasm artifacts; bindgen and transfer run each time.

## Platform results and boundaries

Existing macOS Command Line Tools were sufficient: native GPUI compiled even though
`xcrun --find metal` found no standalone Metal compiler. Native binaries are
`~/gpui-components-remote/target/debug/{gpc,gpc-gallery,gpc-render,gpc-viewer}`;
launch GUI hosts on the Mac yourself. `exec target/debug/gpc component Button --json`
returned component data. `exec target/debug/gpc render smoke --out .remote/smoke.png --json`
produced an image: `wc -c .remote/smoke.png` reported **19,158 bytes**. This does **not** prove
pixel parity: Linux/llvmpipe golden renders and Linux-native/display integration remain on the VM.
Rustdoc JSON `format_version` was **61** for both packages on both hosts (`json.load` of
`target/doc/gpui_{component,base}.json` after the commands above).

`fetch` + `wc -c out/remote-gc-web-poc.wasm` measured **28,398,989 bytes**. The generated
PoC/viewer wasm packages were **27,378,106 / 29,196,046 bytes** (`wc -c` on the `web` destinations).
`curl` fetched the JS and wasm successfully from `http://localhost:8791/web-poc/www/pkg/`
and `/web/pkg/`; browser interaction remains a separate check.

## What invalidates the dependency cache (2026-11-25 incident)

- `RUSTC_BOOTSTRAP` is part of the fingerprints: proc-macro2's build script reruns when it
  changes, and everything that depends on proc-macro2 follows. A shell that still had
  `RUSTC_BOOTSTRAP=1` exported from a wasm build made a native `cargo build -p gc-cli` see the
  tree as stale. `scripts/cargo.sh` now sets or unsets the variable itself. Any cargo started by
  hand must match: `=1` for wasm and rustdoc JSON, unset for native.
- A refused guarded attempt is not free: cargo empties the fingerprints of the units it was about
  to rebuild before it calls rustc. In one target directory that only records what cargo already
  believed. In worktrees seeded with hard links to this `target/` (`cp -al` of the dependency
  build directories) those files are the same inodes, so one refused attempt marks the units
  stale in every worktree. The repair that was applied: write the old hash back into each emptied
  `fingerprint/lib-*` file (the hash is the fourth element of that dependency's entry in a
  dependent's `*.json`, as little-endian hex), restore the build script's `run/stdout`, link a
  deleted `.rlib` back from a worktree, and reset the touched files' mtimes.
- Prefer `scripts/remote.sh` for anything that changes dependencies; never seed a worktree with
  hard links while a cold build can run in any tree that shares them.
