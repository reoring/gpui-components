#!/usr/bin/env bash
# Validate theme file rules, resolved colours/fonts, and complete theme switching.
set -euo pipefail
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
cd "$root"
unset DISPLAY WAYLAND_DISPLAY
if [[ $(uname -s) == Darwin ]]; then
    # AppKit requires the real process main thread, not a serial libtest worker.
    cargo test --locked -p gc-themes
    cargo test --locked -p gpc-render --test themes
else
    "$root/scripts/cargo.sh" test -p gc-themes -- --nocapture
    "$root/scripts/cargo.sh" test -p gc-render -p gpc-render -- --nocapture --test-threads=1
fi
