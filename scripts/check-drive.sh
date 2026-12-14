#!/usr/bin/env bash
# Drive, end to end (docs/DESIGN.md §19): the off-screen host, and a running application over the
# socket transport, every showcase's accessibility tree, and the replayable gallery flows.
# Needs target/debug/{gpc-snapshot,gpc-act,gpc-gallery,gpc-render}; build them first:
#   scripts/cargo.sh build -p gpc-drive -j 16 && scripts/cargo.sh build -p gc-gallery -j 16
#   scripts/cargo.sh build -p gpc-render -j 16
# The application half uses the native Mac display. On Linux without a display it runs under
# xvfb-run and is skipped when that is missing.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
bin=${CARGO_TARGET_DIR:-target}/debug
for tool in gpc-snapshot gpc-act gpc-gallery gpc-render; do
    [[ -x $bin/$tool ]] || { printf 'check-drive.sh: missing %s\n' "$bin/$tool" >&2; exit 1; }
done
command -v jq >/dev/null || { printf 'check-drive.sh: missing tool: jq\n' >&2; exit 1; }

fail() { printf 'check-drive.sh: FAILED: %s\n' "$*" >&2; exit 1; }
# expect <what> <jq filter that must be true> <json>
expect() { jq -e "$2" <<<"$3" >/dev/null || fail "$1: $(jq -c . <<<"$3" | cut -c1-600)"; }

wifi='{"name":"Wi-Fi","role":"switch"}'
steps=$(cat <<EOF
[ {"do":"expect","target":$wifi,"toggled":"true"},
  {"do":"press","target":$wifi},
  {"do":"expect","target":$wifi,"toggled":"false"},
  {"do":"click","target":$wifi},
  {"do":"expect","target":$wifi,"toggled":"true"} ]
EOF
)

printf '== off screen\n'
snapshot=$("$bin/gpc-snapshot" switch-states --json)
expect 'snapshot' '.type == "snapshot" and .data.surface.kind == "showcase" and .data.root.role == "window"' "$snapshot"
expect 'snapshot finds the switch' '[.data.root | .. | objects | select(.role? == "switch" and .name? == "Wi-Fi")] | length == 1' "$snapshot"
"$bin/gpc-snapshot" switch-states --interactive | grep -q 'switch "Wi-Fi" on \[' || fail 'outline'
act=$("$bin/gpc-act" switch-states --steps - --json <<<"$steps")
expect 'act' '.type == "act" and (.data.steps | length == 5) and .data.steps[4].node.toggled == "true"' "$act"

status=0
denied=$("$bin/gpc-act" switch-states --json --step "{\"do\":\"expect\",\"target\":$wifi,\"toggled\":\"mixed\"}") || status=$?
[[ $status == 1 ]] || fail "a failed expectation exits 1, got $status"
expect 'a failed expectation' '.code == "ERR_EXPECTATION_FAILED" and (.error | startswith("step 0: "))' "$denied"

printf '== showcase snapshots\n'
mkdir -p out/drive/snapshots out/drive/acts
"$bin/gpc-render" --list --json >out/drive/catalog.json
jq -er '.data.showcases[].id' out/drive/catalog.json >out/drive/showcases.txt
printf 'showcase\tcode\tref\trole\tname\tmessage\n' >out/drive/issues.tsv
snapshot_count=0
snapshot_failures=0
while IFS= read -r id; do
    result="out/drive/snapshots/$id.json"
    if "$bin/gpc-snapshot" "$id" --json >"$result"; then
        jq -r --arg showcase "$id" '
            .data as $snapshot |
            ($snapshot.root | [.. | objects | select(has("ref"))] |
                map({key: .ref, value: .}) | from_entries) as $nodes |
            $snapshot.issues[]? |
            [$showcase, .code, .ref, $nodes[.ref].role // "",
                $nodes[.ref].name // "", .message] | @tsv
        ' "$result" >>out/drive/issues.tsv
    else
        printf 'snapshot FAILED: %s: %s\n' "$id" "$(cat "$result")" >&2
        snapshot_failures=$((snapshot_failures + 1))
    fi
    snapshot_count=$((snapshot_count + 1))
done <out/drive/showcases.txt
printf 'Snapshots: %s; failures: %s\n' "$snapshot_count" "$snapshot_failures"
printf 'Issues by code (count, code):\n'
awk -F '\t' 'NR > 1 { count[$2]++ } END { for (code in count) printf "%d\t%s\n", count[code], code }' out/drive/issues.tsv | sort -k2
printf 'Issues by showcase (count, showcase):\n'
awk -F '\t' 'NR > 1 { count[$1]++ } END { for (id in count) printf "%d\t%s\n", count[id], id }' out/drive/issues.tsv | sort -k2
printf 'Issue details: out/drive/issues.tsv\n'
[[ $snapshot_failures == 0 ]] || fail "$snapshot_failures showcase snapshots failed"

printf '== replayable flows\n'
flow_count=0
flow_failures=0
for steps_file in crates/gc-gallery/drives/*.json; do
    [[ -f $steps_file ]] || fail 'no gallery drive step files'
    id=${steps_file##*/}
    id=${id%.json}
    # A replay must prove its resulting state, not merely deliver input.
    jq -e 'type == "array" and length > 1 and .[-1].do == "expect"' "$steps_file" >/dev/null ||
        fail "$steps_file must be a step array ending in expect"
    if "$bin/gpc-act" "$id" --steps "$steps_file" --json >"out/drive/acts/$id.json"; then
        printf 'PASS %s\n' "$id"
    else
        printf 'flow FAILED: %s: %s\n' "$id" "$(cat "out/drive/acts/$id.json")" >&2
        flow_failures=$((flow_failures + 1))
    fi
    flow_count=$((flow_count + 1))
done
printf 'Flows: %s; failures: %s\n' "$flow_count" "$flow_failures"
[[ $flow_failures == 0 ]] || fail "$flow_failures gallery drive flows failed"

printf '== running application\n'
if [[ $OSTYPE != darwin* && -z ${DISPLAY:-}${WAYLAND_DISPLAY:-} ]] && ! command -v xvfb-run >/dev/null; then
    printf 'check-drive.sh: no display and no xvfb-run; application half skipped\n'
    exit 0
fi
# Keep the socket path below the macOS sockaddr_un limit even with a long TMPDIR.
runtime=$(mktemp -d /tmp/gpc-drive.XXXXXXXX)
gallery=
cleanup() {
    if [[ -n $gallery ]]; then
        if [[ $OSTYPE == darwin* ]]; then
            kill "$gallery" 2>/dev/null || true
        else
            # The whole group: under xvfb-run the gallery is a grandchild.
            kill -- "-$gallery" 2>/dev/null || true
        fi
    fi
    [[ -z $gallery ]] || wait "$gallery" 2>/dev/null || true
    rm -rf -- "$runtime"
}
trap cleanup EXIT
export XDG_RUNTIME_DIR=$runtime
if [[ $OSTYPE == darwin* ]]; then
    "$bin/gpc-gallery" switch-states --drive >"$runtime/gallery.log" 2>&1 &
elif [[ -n ${DISPLAY:-}${WAYLAND_DISPLAY:-} ]]; then
    setsid "$bin/gpc-gallery" switch-states --drive >"$runtime/gallery.log" 2>&1 &
else
    setsid xvfb-run -a "$bin/gpc-gallery" switch-states --drive >"$runtime/gallery.log" 2>&1 &
fi
gallery=$!
for _ in $(seq 100); do
    compgen -G "$runtime/gpc/gpc-gallery.*.sock" >/dev/null && break
    kill -0 "$gallery" 2>/dev/null || fail "gpc-gallery exited: $(tail -5 "$runtime/gallery.log")"
    sleep 0.1
done
compgen -G "$runtime/gpc/gpc-gallery.*.sock" >/dev/null || fail "no socket: $(tail -5 "$runtime/gallery.log")"

list=$("$bin/gpc-snapshot" --app gpc-gallery --list --json)
expect 'surface.list' '.type == "surface.list" and .data.app == "gpc-gallery" and (.data.surfaces | length == 1) and .data.surfaces[0].kind == "application"' "$list"
snapshot=$("$bin/gpc-snapshot" --app gpc-gallery --json)
expect 'application snapshot' '.type == "snapshot" and .data.surface.kind == "application"' "$snapshot"
"$bin/gpc-snapshot" --app gpc-gallery --interactive | grep -q 'switch "Wi-Fi" on \[' || fail 'application outline'
act=$("$bin/gpc-act" --app gpc-gallery --steps - --json <<<"$steps")
expect 'application act' '.type == "act" and (.data.steps | length == 5) and .data.steps[4].node.toggled == "true"' "$act"
# The application keeps what a step did: a second request starts from it.
act=$("$bin/gpc-act" --app gpc-gallery --json --step "{\"do\":\"press\",\"target\":$wifi}")
expect 'application state persists' '.data.steps[0].node.toggled == "false"' "$act"
act=$("$bin/gpc-act" --app gpc-gallery --json --step "{\"do\":\"expect\",\"target\":$wifi,\"toggled\":\"false\"}")
expect 'application state persists across requests' '.type == "act"' "$act"

status=0
unknown=$("$bin/gpc-snapshot" --app no-such-app --json) || status=$?
[[ $status == 1 ]] || fail "an unknown application exits 1, got $status"
expect 'an unknown application' '.code == "ERR_UNKNOWN_SURFACE"' "$unknown"

printf 'Drive check passed\n'
