#!/usr/bin/env bash
# vendor/gpui-pre is the gpui-pre release GPUI Kit pins, as published on crates.io, plus
# vendor/gpui-pre.patch: the in-process accessibility client gc-drive reads (docs/DESIGN.md §19).
#
#   scripts/vendor-gpui.sh             rebuild vendor/gpui-pre from the release already vendored
#   scripts/vendor-gpui.sh <version>   move to another release, after a Kit upgrade moved the pin
#   scripts/vendor-gpui.sh --record    write the changes made in vendor/gpui-pre to the patch file
#
# The download is checked against the checksum in the crates.io index. When the checksum differs
# or the patch does not apply, the script fails and vendor/gpui-pre is left as it was.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
fail() { printf 'vendor-gpui.sh: %s\n' "$*" >&2; exit 1; }
for tool in curl jq sha256sum tar patch diff; do
    command -v "$tool" >/dev/null || fail "missing tool: $tool"
done

crate=gpui-pre
vendored=vendor/$crate
patch_file=vendor/$crate.patch
vendored_version() {
    [[ -f $vendored/Cargo.toml ]] || fail "$vendored is missing; name a version"
    awk -F'"' '/^version = / { print $2; exit }' "$vendored/Cargo.toml"
}

record=false
case "${1:-}" in
    --record) record=true; version=$(vendored_version) ;;
    '') version=$(vendored_version) ;;
    -*) fail "unknown option: $1" ;;
    *) version=$1 ;;
esac
[[ $# -le 1 ]] || fail 'usage: vendor-gpui.sh [<version> | --record]'
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "not a version: $version"

scratch=$(mktemp -d)
trap 'rm -rf -- "$scratch"' EXIT
expected=$(curl -fsS -A gpui-components "https://index.crates.io/gp/ui/$crate" \
    | jq -r --arg version "$version" 'select(.vers == $version) | .cksum')
[[ -n $expected ]] || fail "$crate $version is not in the crates.io index"
curl -fsSL -A gpui-components -o "$scratch/$crate.crate" \
    "https://static.crates.io/crates/$crate/$crate-$version.crate"
actual=$(sha256sum "$scratch/$crate.crate" | cut -d' ' -f1)
[[ $actual == "$expected" ]] || fail "checksum of $crate $version is $actual, the index says $expected"
mkdir "$scratch/a"
tar -xzf "$scratch/$crate.crate" -C "$scratch/a" --strip-components=1

if "$record"; then
    cp -r "$vendored" "$scratch/b"
    status=0
    (cd "$scratch" && diff -ruN a b) > "$scratch/patch" || status=$?
    [[ $status == 1 ]] || fail "$vendored does not differ from $crate $version (diff exit $status)"
    # Timestamps would change the file on every run.
    sed -E 's/^(---|\+\+\+) ([^\t]+)\t.*$/\1 \2/' "$scratch/patch" > "$patch_file"
    printf 'vendor-gpui.sh: wrote %s (%s added lines)\n' "$patch_file" "$(grep -c '^+[^+]' "$patch_file")"
    exit 0
fi

[[ -f $patch_file ]] || fail "$patch_file is missing"
patch --quiet -p1 --no-backup-if-mismatch -d "$scratch/a" < "$patch_file" \
    || fail "$patch_file does not apply to $crate $version; port it by hand, then --record"
rm -rf -- "$vendored"
mkdir -p vendor
mv "$scratch/a" "$vendored"
printf 'vendor-gpui.sh: %s is %s %s with %s\n' "$vendored" "$crate" "$version" "$patch_file"
