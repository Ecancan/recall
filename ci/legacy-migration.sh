#!/usr/bin/env bash
# End-to-end: legacy Python Recall install in a scratch HOME -> `recall migrate --apply`.
#   ci/legacy-migration.sh <python-final checkout>/src <path to rust recall binary>
# Asserts: configs/hooks rewired to the Rust binary (local and central modes), PATH
# entry point moved aside, store kept (same search output), backups made, idempotent.
set -euo pipefail
PYSRC=$(cd "$1" && pwd); RS=$2
S=$(cd "$(mktemp -d "${TMPDIR:-/tmp}/recall-legacy.XXXX")" && pwd -P); H=$S/home
fail() { echo "FAIL: $*" >&2; exit 1; }
mkdir -p "$H/.local/bin" "$H/.hermes" "$H/.codex" "$H/.config/opencode" "$H/.claude" "$S/newbin"
cat > "$H/.local/bin/recall" <<EOF
#!/bin/bash
PYTHONPATH="$PYSRC:\$PYTHONPATH" exec python3 -m recall "\$@"
EOF
chmod +x "$H/.local/bin/recall"
printf 'model: x\nmcp_servers:\n  other:\n    command: foo\n' > "$H/.hermes/config.yaml"
echo '{"theme":"dark"}' > "$H/.config/opencode/opencode.json"
printf '# my notes\n\n' > "$H/.codex/AGENTS.md"
SYS_PATH=$PATH
export PATH="$H/.local/bin:$SYS_PATH"

# --- legacy (Python) setup, as users did it
HOME=$H recall install claude >/dev/null
HOME=$H recall install codex >/dev/null
HOME=$H recall install hermes >/dev/null
HOME=$H PYTHONPATH=$PYSRC python3 -c "from recall import tools; tools.install_mcp_opencode()"
for i in 1 2 3 4 5; do HOME=$H recall save "legacy fact $i about migration topic-$((i % 2))" --project legacy >/dev/null; done
HOME=$H recall add-tool echoer 'echo {prompt}' >/dev/null
HOME=$H recall search "legacy migration" -n 5 > "$S/before.txt"
grep -q "python\|PYTHONPATH\|.local/bin/recall" "$H/.claude.json" || fail "legacy fixture not created"

# --- rust binary installed in another dir (legacy wrapper still first on PATH)
cp "$RS" "$S/newbin/recall"
R="$S/newbin/recall"
HOME=$H "$R" migrate --json > "$S/plan.json"
python3 - "$S/plan.json" <<'EOF'
import json, sys
d = json.load(open(sys.argv[1]))
areas = {i["area"] for i in d["items"] if i["status"] == "todo"}
missing = {"claude", "codex", "hermes", "opencode", "path", "store"} - areas
assert not missing, f"dry-run did not plan: {missing}"
EOF
HOME=$H "$R" migrate --apply > "$S/apply.txt" || { cat "$S/apply.txt"; fail "migrate --apply exit code"; }
cat "$S/apply.txt"

# --- assertions
for f in "$H/.claude.json" "$H/.claude/settings.json" "$H/.codex/config.toml" "$H/.hermes/config.yaml" "$H/.config/opencode/opencode.json"; do
  grep -q "$S/newbin/recall" "$f" || fail "$f not rewired"
  ! grep -q "PYTHONPATH\|python3\|-m recall\|\.local/bin/recall" "$f" || fail "$f still references Python"
done
grep -q "command: foo" "$H/.hermes/config.yaml" || fail "unrelated hermes server lost"
grep -q '"theme": "dark"' "$H/.config/opencode/opencode.json" || fail "unrelated opencode setting lost"
grep -q "# my notes" "$H/.codex/AGENTS.md" || fail "user AGENTS.md content lost"
[ "$(grep -c 'hook claude' "$H/.claude/settings.json")" = 3 ] || fail "claude hooks not exactly 3 (prompt, stop, pretool)"
grep -q 'hook claude pretool' "$H/.claude/settings.json" || fail "recall_publish PreToolUse hook missing"
[ -e "$H/.local/bin/recall.python-legacy" ] && [ ! -e "$H/.local/bin/recall" ] || fail "Python entry point not moved aside"
ls "$H/.recall/backups/"*.db >/dev/null || fail "no store backup"
[ "$(sqlite3 "$H/.recall/recall.db" 'pragma user_version')" -ge 1 ] || fail "schema not upgraded"
export PATH="$S/newbin:$SYS_PATH"
HOME=$H recall search "legacy migration" -n 5 > "$S/after.txt"
diff "$S/before.txt" "$S/after.txt" || fail "search output changed"
HOME=$H recall tools | grep -q echoer || fail "tools.json registry lost"
echo '{"prompt":"legacy migration fact nedir acaba","cwd":"/x"}' | HOME=$H recall hook claude prompt | grep -q "legacy fact" || fail "hook does not return context"
HOME=$H recall migrate | grep -q "nothing to migrate" || fail "second run not idempotent"
HOME=$H recall doctor | grep -q "^legacy" && fail "doctor still reports legacy items"

# --- central-server client that used the Python stdio bridge
H2=$S/home2; mkdir -p "$H2/.codex"
printf '[mcp_servers.recall]\ncommand = "%s"\nargs = ["-m", "recall", "mcp", "--remote", "https://central.example/mcp", "--token-file", "/etc/t"]\n' "$(command -v python3)" > "$H2/.codex/config.toml"
HOME=$H2 recall migrate --apply >/dev/null
grep -q -- '"--remote","https://central.example/mcp","--token-file","/etc/t"' "$H2/.codex/config.toml" || { cat "$H2/.codex/config.toml"; fail "central mode not preserved"; }
[ ! -e "$H2/.recall" ] || fail "client migration created a local store"
echo "legacy migration: all checks passed ($S)"
