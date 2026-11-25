#!/usr/bin/env bash
# Validate theme file rules, resolved colours/fonts, and complete theme switching.
set -euo pipefail
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
"$root/scripts/cargo.sh" test -p gc-themes -- --nocapture
# Theme checks use the real platform text system but need neither a display nor a GPU.
env -u DISPLAY -u WAYLAND_DISPLAY "$root/scripts/cargo.sh" test -p gc-render -p gpc-render -- --nocapture --test-threads=1
