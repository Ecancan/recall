#!/usr/bin/env bash
# Entry point used by rust-anything `app record/replay` for the CLI:
#   cli-run.sh python ARGS...   -> original Python implementation
#   cli-run.sh rust ARGS...     -> Rust release binary
# RECALL_VERIFY_HOME (scratch store, reset before every case), RECALL_VERIFY_SRC, RECALL_VERIFY_BINARY.
set -euo pipefail
impl=$1; shift
export RECALL_HOME=$RECALL_VERIFY_HOME TZ=UTC LANG=C.UTF-8
case $impl in
  python) PYTHONPATH=$RECALL_VERIFY_SRC exec "${RECALL_VERIFY_PYTHON:-python3}" -m recall "$@" ;;
  rust) exec "$RECALL_VERIFY_BINARY" "$@" ;;
  *) echo "cli-run.sh: python|rust" >&2; exit 2 ;;
esac
