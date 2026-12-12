#!/usr/bin/env bash
# rust-anything whole-app record (Python original) + replay (Rust binary) for the Recall CLI.
# Isolated: every case runs against a scratch store reset from a fixture; live ~/.recall is never used.
#   cli-replay.sh PYTHON_SOURCE_ROOT RUST_RELEASE_BINARY [WORK_DIR]
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
src=$(cd "$1/src" && pwd); bin=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
ra=$(command -v "${RUST_ANYTHING:-rust-anything}")
work=${3:-$(mktemp -d "${TMPDIR:-/tmp}/recall-cli-replay.XXXX")}
mkdir -p "$work"; work=$(cd "$work" && pwd)
repo=$work/repo; fixture=$work/fixture; home=$work/home
rm -rf "$repo" "$fixture"; mkdir -p "$repo/rust" "$fixture"
cp "$here/cli-run.sh" "$repo/cli-run.sh"
# fixture store built by the ORIGINAL implementation
for i in $(seq 1 30); do
  RECALL_HOME=$fixture PYTHONPATH=$src python3 -m recall save "fixture fact $i about topic-$((i % 10))" \
    --project "$([ $((i % 3)) = 0 ] && echo other || echo bench)" --title "fixture title $i" >/dev/null
done
export RECALL_VERIFY_HOME=$home RECALL_VERIFY_SRC=$src RECALL_VERIFY_BINARY=$bin
reset="rm -rf '$home' && cp -R '$fixture' '$home'"
dump="sqlite3 '$home/recall.db' \"select id,title,kind,project,status,replaces,text from docs order by id\""
"$ra" app record "$repo" --inputs "$here/cli.jsonl" --no-traps --timeout 20 \
  --db-reset "$reset" --db-dump "$dump" \
  --normalize 'ago=\b[0-9]+[smhd] ago\b' --normalize 'ms=[0-9]+(\.[0-9]+)? ?ms' \
  --normalize 'ts=\b1[0-9]{9}(\.[0-9]+)?\b' -- ./cli-run.sh python
"$ra" app replay "$repo" --build "./cli-run.sh rust"
echo "report: $repo/rust/app-cases"
