#!/usr/bin/env bash
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
[[ $# = 3 && $(uname -s) = Linux ]] || { echo 'usage (Linux): verify.sh parity|bench PYTHON_SOURCE_ROOT RUST_RELEASE_BINARY' >&2; exit 2; }
exec node "$here/verify.mjs" "$@"
