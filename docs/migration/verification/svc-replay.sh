#!/usr/bin/env bash
# rust-anything whole-app HTTP record (Python original) + replay (Rust) for the MCP and web servers.
#   svc-replay.sh PYTHON_SOURCE_ROOT RUST_RELEASE_BINARY [WORK_DIR]
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
src=$(cd "$1/src" && pwd); bin=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
ra=$(command -v "${RUST_ANYTHING:-rust-anything}")
work=${3:-$(mktemp -d "${TMPDIR:-/tmp}/recall-svc-replay.XXXX")}
mkdir -p "$work"; work=$(cd "$work" && pwd)
fixture=$work/fixture; home=$work/home
rm -rf "$fixture"; mkdir -p "$fixture"
for i in $(seq 1 12); do
  RECALL_HOME=$fixture PYTHONPATH=$src python3 -m recall save "fixture fact $i about topic-$((i % 5))" \
    --project "$([ $((i % 3)) = 0 ] && echo other || echo bench)" --title "fixture title $i" >/dev/null
done
# Python builds the FTS vocab table lazily on a zero-hit search; warm it so both start equal
RECALL_HOME=$fixture PYTHONPATH=$src python3 -m recall search "zzzqqqnothing" >/dev/null || true
printf 'recall-verification-fixture\n' > "$work/token"
export RECALL_VERIFY_HOME=$home RECALL_VERIFY_SRC=$src RECALL_VERIFY_BINARY=$bin RECALL_VERIFY_TOKEN=$work/token
status=0
for svc in mcp web; do
  repo=$work/$svc; rm -rf "$repo"; mkdir -p "$repo/rust"; cp "$here/svc-run.sh" "$repo/"
  export RECALL_VERIFY_SERVICE=$svc
  ready='GET /health'; [ $svc = web ] && ready='GET /api/overview'
  printf '\n== %s ==\n' "$svc"
  "$ra" app record "$repo" --http --ready "$ready" --ready-timeout 15 --timeout 15 --no-traps \
    --normalize key-order --normalize 'ms="search_avg_ms": ?[0-9.]+' --normalize 'ts=\b1[0-9]{9}(\.[0-9]+)?\b' \
    --normalize 'sid=[0-9a-f]{32}' \
    --db-reset "rm -rf '$home' && cp -R '$fixture' '$home'" \
    --inputs "$here/$svc.jsonl" -- ./svc-run.sh python || status=1
  "$ra" app replay "$repo" --build "./svc-run.sh rust" || status=1
done
exit $status
