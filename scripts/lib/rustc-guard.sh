#!/usr/bin/env bash
# RUSTC_WRAPPER does not affect Cargo fingerprints (unlike RUSTC_WORKSPACE_WRAPPER).
set -euo pipefail
if [[ -n "${CARGO_MANIFEST_DIR:-}" ]]; then
    manifest_dir=$(cd -- "$CARGO_MANIFEST_DIR" && pwd -P)
    case "$manifest_dir/" in
        "$GPC_CARGO_ROOT/"*) ;;
        *)
            printf '%s\n' "${CARGO_PKG_NAME:-$manifest_dir}" > "$GPC_CARGO_REFUSED"
            printf 'cargo.sh: dependency compilation deferred: %s\n' "$manifest_dir" >&2
            exit 86
            ;;
    esac
fi
exec "$@"
