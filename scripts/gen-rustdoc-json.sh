#!/usr/bin/env bash
# Produce the rustdoc JSON the catalog generator reads, for the Kit release this workspace locks:
# gpui-component (where components are discovered) and gpui-base (where the traits they implement,
# such as `Disableable` and `Sizable`, are defined). Prints one JSON path per line, primary first.
#
# rustdoc's JSON output is unstable; RUSTC_BOOTSTRAP=1 enables it on the stable toolchain the
# workspace builds with, so the JSON's `format_version` follows that toolchain.
set -euo pipefail
cd "$(dirname "$0")/.."

for package in gpui-component gpui-base; do
    RUSTC_BOOTSTRAP=1 cargo rustdoc -p "$package" --lib -- -Z unstable-options --output-format json >&2
    echo "$PWD/target/doc/${package//-/_}.json"
done
