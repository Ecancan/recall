#!/usr/bin/env bash
# Server entry point for rust-anything `app record --http` / `app replay`:
#   svc-run.sh python|rust   (service from RECALL_VERIFY_SERVICE=mcp|web, port from $PORT)
set -euo pipefail
impl=$1; shift
export RECALL_HOME=$RECALL_VERIFY_HOME TZ=UTC LANG=C.UTF-8
case $RECALL_VERIFY_SERVICE in
  mcp) args=(mcp --http --host 127.0.0.1 --port "$PORT" --token-file "$RECALL_VERIFY_TOKEN") ;;
  web) args=(serve --port "$PORT") ;;
esac
case $impl in
  python) PYTHONPATH=$RECALL_VERIFY_SRC exec "${RECALL_VERIFY_PYTHON:-python3}" -m recall "${args[@]}" ;;
  rust) exec "$RECALL_VERIFY_BINARY" "${args[@]}" ;;
esac
