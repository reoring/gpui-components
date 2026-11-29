#!/usr/bin/env bash
# Drive, end to end (docs/DESIGN.md §19): the off-screen host, and a running application over the
# socket transport. Needs target/debug/{gpc-snapshot,gpc-act,gpc-gallery}; build them first:
#   scripts/cargo.sh build -p gpc-drive -j 16 && scripts/cargo.sh build -p gc-gallery -j 16
# The application half opens a real window, so it needs a display; without one it runs under
# xvfb-run and is skipped when that is missing.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
bin=${CARGO_TARGET_DIR:-target}/debug
for tool in gpc-snapshot gpc-act gpc-gallery; do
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

printf '== running application\n'
if [[ -z ${DISPLAY:-}${WAYLAND_DISPLAY:-} ]] && ! command -v xvfb-run >/dev/null; then
    printf 'check-drive.sh: no display and no xvfb-run; application half skipped\n'
    exit 0
fi
runtime=$(mktemp -d)
gallery=
cleanup() {
    # The whole group: under xvfb-run the gallery is a grandchild.
    [[ -z $gallery ]] || kill -- "-$gallery" 2>/dev/null || true
    [[ -z $gallery ]] || wait "$gallery" 2>/dev/null || true
    rm -rf -- "$runtime"
}
trap cleanup EXIT
export XDG_RUNTIME_DIR=$runtime
if [[ -n ${DISPLAY:-}${WAYLAND_DISPLAY:-} ]]; then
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
