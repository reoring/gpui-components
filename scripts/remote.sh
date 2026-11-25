#!/usr/bin/env bash
# All mutations on the Mac stay in this checkout or Cargo/rustup's own directories.
set -euo pipefail
root=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd -P)
cd -- "$root"
host=${GPC_REMOTE_HOST:-reostudion}
ssh_opts=(-o BatchMode=yes -o ConnectTimeout=10 -o ServerAliveInterval=15 -o ServerAliveCountMax=3)
fail() { printf 'remote.sh: %s\n' "$*" >&2; exit 2; }
[[ $# -gt 0 ]] || fail 'usage: remote.sh <cargo args...> | sync | fetch <remote-path> <local-path> | web <manifest> <wasm-stem> <local-pkg-dir> | exec <command...>'
[[ "$host" != -* && "$host" != *[[:space:]]* ]] || fail 'invalid GPC_REMOTE_HOST'
for dep in ssh rsync git python3; do command -v "$dep" >/dev/null || fail "missing $dep"; done
mode=$1
case "$mode" in
    sync) [[ $# == 1 ]] || fail 'sync takes no arguments' ;;
    fetch) [[ $# == 3 ]] || fail 'fetch needs a remote path and a local destination' ;;
    web) [[ $# == 4 ]] || fail 'web needs a manifest, wasm stem and local pkg directory' ;;
    exec) [[ $# -ge 2 ]] || fail 'exec needs a command' ;;
    *)
        selected=false
        for arg in "$@"; do
            [[ "$arg" != -- ]] || break
            case "$arg" in
                clean|update) fail 'cargo clean/update are disabled; preserve the cache and Cargo.lock' ;;
                --workspace|--all) fail '--workspace/--all are disabled; build GPUI hosts per package' ;;
                -p|--package|--package=*|-p?*|-m|--manifest-path|--manifest-path=*) selected=true ;;
                --target-dir|--target-dir=*|--lockfile-path|--lockfile-path=*) fail 'target and lockfile paths are managed by this script' ;;
            esac
        done
        case "$mode" in build|b|check|c|test|t|rustdoc|rustc|run|r|bench|doc|d)
            "$selected" || fail 'select a package (-p) or --manifest-path; implicit workspace builds are unsafe' ;;
        esac
        ;;
esac
# Relative remote paths only. Resolve symlinks again on the Mac before use.
if [[ "$mode" == fetch || "$mode" == web ]]; then
    [[ "$2" != /* && "/$2/" != */../* && "$2" != -* ]] || fail 'remote paths must stay inside gpui-components-remote'
fi
if [[ "$mode" == web ]]; then
    [[ "$3" =~ ^[a-zA-Z0-9_]+$ ]] || fail 'wasm stem must contain only letters, digits and underscores'
fi
if ! remote_home=$(ssh "${ssh_opts[@]}" "$host" 'printf "%s" "$HOME"'); then
    printf 'remote.sh: cannot reach %s; nothing will run locally\n' "$host" >&2
    exit 255
fi
remote_root="$remote_home/gpui-components-remote"
# One SSH session holds an OS lock across sync, build and fetch. EOF releases it;
# no stale PID directory needs manual removal after a crashed client.
remote_code=$(cat <<'PY'
import fcntl, json, os, pathlib, signal, subprocess, sys, time
root = pathlib.Path.home() / 'gpui-components-remote'
root.mkdir(exist_ok=True)
state = root / '.remote'
state.mkdir(exist_ok=True)
os.chdir(root)
os.environ['PATH'] = ':'.join([str(pathlib.Path.home() / '.cargo/bin'), str(pathlib.Path.home() / '.nix-profile/bin'), '/nix/var/nix/profiles/default/bin', '/run/current-system/sw/bin', os.environ.get('PATH', '' )])
os.environ['CARGO_TARGET_DIR'] = str(root / 'target')
os.environ['RUSTC_BOOTSTRAP'] = '1'
os.environ['TMPDIR'] = str(state / 'tmp')
(state / 'tmp').mkdir(exist_ok=True)
child = None
def stop(signum, frame):
    if child is not None and child.poll() is None:
        os.killpg(child.pid, signal.SIGTERM)
        try:
            child.wait(timeout=5)
        except subprocess.TimeoutExpired:
            os.killpg(child.pid, signal.SIGKILL)
            child.wait()
    raise SystemExit(128 + signum)
for sig in (signal.SIGHUP, signal.SIGTERM, signal.SIGINT):
    signal.signal(sig, stop)
def run(argv):
    global child
    child = subprocess.Popen(argv, start_new_session=True)
    result = child.wait()
    child = None
    if result:
        raise SystemExit(result if result > 0 else 128 - result)
def inside(path):
    result = (root / path).resolve()
    if not result.is_relative_to(root):
        raise SystemExit('remote.sh: remote path escapes the checkout')
    return result
with (state / 'lock').open('a') as lock:
    start = time.monotonic()
    print('remote.sh: waiting for remote directory lock', file=sys.stderr, flush=True)
    fcntl.flock(lock, fcntl.LOCK_EX)
    print(f'remote.sh: acquired remote directory lock ({time.monotonic()-start:.2f}s)', file=sys.stderr, flush=True)
    print('READY', flush=True)
    line = sys.stdin.readline()
    if not line:
        raise SystemExit(1)
    request = json.loads(line)
    args, mode = request['args'], request['args'][0]
    cargo = ['cargo', '+1.100.0']
    if mode == 'fetch':
        if not inside(args[1]).exists():
            raise SystemExit('remote.sh: artifact does not exist: ' + args[1])
    elif mode == 'web':
        inside(args[1])
        run(cargo + ['build', '--locked', '--manifest-path', args[1], '--target', 'wasm32-unknown-unknown', '--release'])
        output = state / 'pkg' / args[2]
        output.mkdir(parents=True, exist_ok=True)
        run(['wasm-bindgen', '--target', 'web', '--no-typescript', '--out-dir', str(output), str(root / 'target/wasm32-unknown-unknown/release' / (args[2] + '.wasm'))])
    elif mode == 'exec':
        run(args[1:])
    elif mode != 'sync':
        run(cargo + args[:1] + ['--locked'] + args[1:])
    print('\n' + request['done'], flush=True)
    # The client fetches artifacts before allowing this reservation to end.
    if sys.stdin.readline().strip() != 'RELEASE':
        raise SystemExit(1)
PY
)
printf -v quoted '%q' "$remote_code"
remote_command="export PATH=\"\$HOME/.nix-profile/bin:/nix/var/nix/profiles/default/bin:/run/current-system/sw/bin:\$PATH\"; exec python3 -u -c $quoted"
tmp=$(mktemp -d)
lock_pid=
cleanup() {
    [[ -z "${lock_in:-}" ]] || exec {lock_in}>&-
    if [[ -n "$lock_pid" ]]; then wait "$lock_pid" 2>/dev/null || :; fi
    rm -rf -- "$tmp"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM
coproc REMOTE { ssh "${ssh_opts[@]}" "$host" "$remote_command"; }
lock_pid=$REMOTE_PID
exec {lock_in}>&"${REMOTE[1]}" {lock_out}<&"${REMOTE[0]}"
# Close the original coprocess descriptors: the duplicated input owns EOF.
exec {REMOTE[1]}>&- {REMOTE[0]}<&-
if ! IFS= read -r ready <&"$lock_out" || [[ "$ready" != READY ]]; then
    status=0; wait "$lock_pid" || status=$?; lock_pid=
    printf 'remote.sh: remote lock/setup failed on %s\n' "$host" >&2
    (( status != 0 )) || status=1
    exit "$status"
fi
export GPC_RSYNC_SSH="ssh -o BatchMode=yes -o ConnectTimeout=10 -o ServerAliveInterval=15 -o ServerAliveCountMax=3"
if [[ "$mode" != fetch ]]; then
    # Materialize only source files, not another build cache. A full-directory
    # rsync of this snapshot gives deletions correct semantics even for untracked files.
    python3 - "$root" > "$tmp/files" <<'PY'
import os, subprocess, sys
root = sys.argv[1]
files = set(subprocess.check_output(['git', 'ls-files', '-z', '--cached', '--others', '--exclude-standard']).split(b'\0'))
for base, dirs, names in os.walk('out/web-poc'):
    dirs[:] = [d for d in dirs if d not in ('target', '.git', '.remote')]
    files.update(os.fsencode(os.path.join(base, name)) for name in names)
for path in sorted(files):
    if path and not {b'target', b'.git', b'.remote'}.intersection(path.split(b'/')) and os.path.lexists(path):
        sys.stdout.buffer.write(path + b'\0')
PY
    mkdir "$tmp/source"
    rsync -a --safe-links --from0 --files-from="$tmp/files" "$root/" "$tmp/source/"
    rsync -az --safe-links --delete --exclude=target/ --exclude=.git/ --exclude=.remote/ \
        -e "$GPC_RSYNC_SSH" "$tmp/source/" "$host:$remote_root/"
fi
done_marker="GPC_DONE_$(python3 -c 'import secrets; print(secrets.token_hex(16))')"
python3 - "$done_marker" "$@" <<'PY' >&"$lock_in"
import json, sys
print(json.dumps({'done': sys.argv[1], 'args': sys.argv[2:]}))
PY
# Read complete lines instead of treating cargo's output as a status marker.
# A per-invocation marker cannot collide with ordinary command output.
done_seen=false
while IFS= read -r line <&"$lock_out" || [[ -n "$line" ]]; do
    if [[ "$line" == "$done_marker" ]]; then done_seen=true; break; fi
    printf '%s\n' "$line"
done
if ! "$done_seen"; then
    status=0; wait "$lock_pid" || status=$?; lock_pid=
    (( status != 0 )) || status=1
    exit "$status"
fi
case "$mode" in
    fetch) rsync -a -e "$GPC_RSYNC_SSH" "$host:$remote_root/$2" "$3" ;;
    web)
        mkdir -p -- "$4"
        # Preserve caller-managed notices/assets alongside bindgen's generated files.
        rsync -a -e "$GPC_RSYNC_SSH" "$host:$remote_root/.remote/pkg/$3/" "$4/"
        ;;
esac
printf 'RELEASE\n' >&"$lock_in"
status=0; wait "$lock_pid" || status=$?; lock_pid=
exit "$status"
