#!/usr/bin/env bash
# Guard the cheap shared attempt; never compile a Rust dependency in a shared slot.
set -euo pipefail
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
cd -- "$root"
fail() { printf 'cargo.sh: %s\n' "$*" >&2; exit 2; }
[[ $# -gt 0 ]] || fail 'usage: cargo.sh [--decide] <cargo args...>'
decide=false
if [[ "$1" == --decide ]]; then decide=true; shift; fi
[[ $# -gt 0 ]] || fail 'missing cargo command'
prefix=()
if [[ "$1" == +* ]]; then prefix=("$1"); shift; fi
[[ $# -gt 0 && "$1" != -* ]] || fail 'put the Cargo subcommand first (after an optional +toolchain)'
command=$1
case "$command" in clean|update) fail 'cargo clean/update are disabled; preserve the cache and Cargo.lock' ;; esac
class=exclusive
reason='command is not a bounded incremental build/test'
case "$command" in build|b|check|c|test|t) class=short; reason='guarded incremental build/test; Rust dependencies cannot compile' ;; esac
if [[ ${#prefix[@]} != 0 ]]; then class=exclusive; reason='explicit toolchain may invalidate dependencies'; fi
selected=false
wasm=false
for arg in "$@"; do
    [[ "$arg" != -- ]] || break
    case "$arg" in
        --workspace|--all) fail '--workspace/--all are disabled; build GPUI hosts per package' ;;
        -p|--package|--package=*|-p?*|-m|--manifest-path|--manifest-path=*) selected=true ;;
        --target-dir|--target-dir=*|--lockfile-path|--lockfile-path=*) fail 'target and lockfile paths are managed by this script' ;;
        --config|--config=*|-Z|-Z*|+*|--jobs|--jobs=*|-j|-j*)
            class=exclusive; reason='custom configuration, toolchain or compiler fan-out' ;;
    esac
    case "$arg" in *wasm32*|*wasm64*) wasm=true ;; esac
done
case "${CARGO_BUILD_TARGET:-}" in *wasm32*|*wasm64*) wasm=true ;; esac
case "$command" in build|b|check|c|test|t|rustdoc|rustc|run|r|bench|doc|d)
    "$selected" || fail 'select a package (-p) or --manifest-path; implicit workspace builds are unsafe' ;;
esac
[[ -z "${SERIALIZE_VM_TESTS_OWNER:-}" ]] || fail 'invoke outside another VM reservation; nested locks cannot safely escalate'
if [[ -n "${RUSTC_WRAPPER:-}${RUSTC_WORKSPACE_WRAPPER:-}${RUSTFLAGS:-}${CARGO_ENCODED_RUSTFLAGS:-}${CARGO_BUILD_TARGET:-}" ]]; then
    class=exclusive; reason='custom compiler environment may invalidate dependencies'
fi
runner="${CODEX_HOME:-$HOME/.codex}/skills/serialize-vm-tests/scripts/serialize-vm-tests"
[[ -x "$runner" ]] || fail "missing VM lock wrapper: $runner"
# Standalone manifests (out/web-poc included) use this SAME target directory.
export CARGO_TARGET_DIR="$root/target" SERIALIZE_VM_TESTS_TARGET=local
# RUSTC_BOOTSTRAP is part of the dependency fingerprints (proc-macro2's build script reruns when
# it changes), so it is decided here and never inherited: an exported value from an earlier wasm
# build once made a native build see the whole tree as stale.
if "$wasm"; then export RUSTC_BOOTSTRAP=1; else unset RUSTC_BOOTSTRAP; fi
args=("$command" --locked "${@:2}")
if [[ "$class" == exclusive ]]; then
    printf 'cargo.sh: class=exclusive; %s\n' "$reason" >&2
    "$decide" && exit 0
    exec "$runner" --class exclusive --mem-budget 16384 -- cargo "${prefix[@]}" "${args[@]}"
fi
mkdir -p "$CARGO_TARGET_DIR"
state=$(mktemp -d "$CARGO_TARGET_DIR/.cargo-guard.XXXXXX")
trap 'rm -rf -- "$state"' EXIT
export GPC_CARGO_ROOT="$root" GPC_CARGO_REFUSED="$state/refused"
printf 'cargo.sh: class=short; %s; budget=4096 MiB, jobs=2\n' "$reason" >&2
# --decide is a guarded probe, not Cargo's nonexistent dry run: it may compile
# repository crates, but never dependencies or execute tests.
if "$decide" && [[ "$command" == test || "$command" == t ]]; then args+=(--no-run); fi
status=0
"$runner" --class short --mem-budget 4096 -- \
    env RUSTC_WRAPPER="$root/scripts/lib/rustc-guard.sh" CARGO_BUILD_JOBS=2 \
    cargo "${prefix[@]}" "${args[@]}" || status=$?
if [[ ! -f "$GPC_CARGO_REFUSED" ]]; then exit "$status"; fi
printf 'cargo.sh: class=exclusive; dependency %s needs compilation (shared slot released)\n' "$(cat "$GPC_CARGO_REFUSED")" >&2
"$decide" && exit 0
rm -rf -- "$state"
trap - EXIT
exec "$runner" --class exclusive --mem-budget 16384 -- cargo "${prefix[@]}" "${args[@]}"
