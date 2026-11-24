#!/usr/bin/env bash
# Produce the rustdoc JSON of the gpui-component release this workspace locks, the only input of
# the catalog generator. Prints the path of the JSON file.
#
# rustdoc's JSON output is unstable; RUSTC_BOOTSTRAP=1 enables it on the stable toolchain the
# workspace builds with, so the JSON's `format_version` follows that toolchain.
set -euo pipefail
cd "$(dirname "$0")/.."

RUSTC_BOOTSTRAP=1 cargo rustdoc -p gpui-component --lib -- -Z unstable-options --output-format json >&2

echo "$PWD/target/doc/gpui_component.json"
