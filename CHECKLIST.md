# Recall — comprehensive checklist

This is the repo's single quality gate. A change is done only when every box in
*[Before a PR]* and *[Before a release]* that applies here is checked, the full
test suite passes, and `tests/cov.py` reports **100.0%** line coverage.

Commands (from the repo root, no dependencies needed):

```bash
python3 tests/test_recall.py   # every unit test (includes the large-corpus speed check)
python3 tests/cov.py           # stdlib line coverage for src/recall; exit 1 if < 100%
python3 -m compileall -q src/recall
```

## Before a PR

- [x] `python3 tests/test_recall.py` → all tests pass, exit 0
- [x] `python3 tests/cov.py` → TOTAL 100.0%, every file 100.0%, exit 0  *(verified 2026-12-07: 42/42 tests, 1409 stmts, 0 miss)*
- [x] `python3 -m compileall -q src/recall` compiles clean
- [x] New behavior has a new test first (RED), then the smallest change (GREEN)
- [x] No production-code change without a failing test observed first
- [x] `git diff --stat` reviewed: no stray files, no local DB, no secrets
- [x] README updated when commands, defaults, or data model changed
- [x] `skills/recall/SKILL.md` updated when tools/commands/behavior changed,
      and synced (byte-identical) to `~/.hermes/skills/recall/SKILL.md`
- [x] Version bumped in both `src/recall/__init__.py` and `pyproject.toml`
- [x] Recall change recorded (`recall save --kind change --project recall ...`)

## Before a release

- [ ] All "Before a PR" boxes checked on the release commit
- [ ] `git log` shows a single, descriptive commit per logical change
- [ ] Tag the release: `git tag vX.Y.Z && git push origin vX.Y.Z`
- [ ] GitHub Actions `test` workflow green on the tagged commit
- [ ] Live-store migration verified on a *copy* of `~/.recall/recall.db` first
      (never run a first migration or `clean --execute` blind on the live DB)

## Coverage rules

- 100% is line coverage from `tests/cov.py` (stdlib tracer, no pip needed).
- Tests live in `tests/test_*.py` and register in `PASSED` via the `@test`
  decorator in `tests/test_recall.py` (or an equivalent new test module that
  `cov.py` picks up — it discovers `test_*.py` automatically).
- Every test gets a fresh temp dir and its own `Store`; never touch `~/.recall`.
- Mock only process boundaries (subprocess/launcher calls), never the code
  under test itself. Home-dir installers are tested with `HOME` pointed at a
  temp dir.
- `__main__.py`, serving loops, and OS-service installers are covered by
  calling their handlers with `sys.platform` / `subprocess.run` patched in
  the test — the coverage must come from real calls, not `pragma: no cover`.
- If a line genuinely cannot execute (dead code), delete the line and add a
  test proving behavior is unchanged — do not exclude it to fake 100%.

## Per-module test checklist

### `store.py`
- [ ] migrations add `uses`/`last_used` to an old-schema DB, idempotent
- [ ] `add`: new / dup / same / empty / updated states; file-kind dup bypass
- [ ] chunking: heading split, long-paragraph sentence cut, overflow flush
- [ ] vault indexing: private, sensitive-dir, retired, prune, unreadable file
- [ ] aliases (valid + corrupt file), `_groups` merges alias variants
- [ ] vocab typo-fix: known term, short term, unknown term with near match
- [ ] search: strict AND, OR, project/kind filters, empty query, error → []
- [ ] ranking: coverage gate, near-duplicate drop, score-cutoff, limit
- [ ] `get`/`_touch` usage counting (count_use on/off, missing id, dedup ids)
- [ ] `recent` filters project/kind/min_uses; `once` idempotency
- [ ] `stats` fields incl. never-used/top-used; `prune`; `clean` dry-run/execute

### `text.py` / `privacy.py`
- [ ] TR/EN detection, `xx` fallback, empty input
- [ ] stemming guards (short stems never stripped), stopword removal
- [ ] every secret pattern redacts; URL userinfo; clean text untouched
- [ ] frontmatter parse / missing / unterminated; private & retired flags

### `context.py`
- [ ] snippet: empty, no-match sentences, budget clipping, char-limit ellipsis
- [ ] build: empty hits, tiny budget, heading label, touch + usage log

### `cli.py`
- [ ] save/search/context/show/recent/index/correct/forget round-trips
- [ ] add-tool/run (success, unknown tool, failing tool), tools list
- [ ] stats (plain + JSON), clean (dry-run/execute/JSON), export (stdout/file)
- [ ] doctor clean/fix paths (dup, gone, chunkless, pruned)
- [ ] install targets (claude/codex/hermes/opencode/all/service), `--remove`
- [ ] no subcommand prints help and exits 0; `--version` works

### `tools.py` (hooks + installers)
- [ ] `_read_stdin`: valid / empty / invalid / unreadable
- [ ] `hook_prompt`: short, synthetic, matching, `user_prompt` fallback
- [ ] `_last_turn`: list content, bad lines, caveat/system skips, OSError
- [ ] `hook_stop`: skip, dup, transcript fallback, cwd project name
- [ ] `run_hook`: prompt/stop events; failure logs to `hook-errors.log`
- [ ] `install_claude`: add/remove/idempotent, invalid JSON raises
- [ ] `install_snippet`: first install, up-to-date, stale replace, remove
- [ ] `install_skill`: install / up-to-date / missing source / remove
- [ ] MCP config writers: hermes (in/out of block, exe fallback), codex
      (add/dup/remove, quoted exe), claude (both files), opencode
- [ ] `install_service`: darwin available/failed/removed, linux
      available/failed/removed, unsupported platform
- [ ] `run_tool`: stdin mode, placeholder mode, failure raises, save off
- [ ] `load_tools`/`save_tool`: missing file, corrupt JSON

### `mcp.py`
- [ ] initialize / notifications / tools/list / ping / unknown method
- [ ] every tool call: search, context (hit + miss), get (hit + miss),
      recent, save, index, stats, clean (dry-run/execute/kind/min_uses)
- [ ] unknown tool error; request without id → no reply; bad request type
- [ ] handler exception → JSON-RPC error object
- [ ] `serve_mcp` stdio loop: good lines, bad lines, clean EOF

### `web.py`
- [ ] `render` empty query (stats + recent) and query (hits / no match)
- [ ] handler GET: 200, HTML escaping, content headers, quiet logging
- [ ] `serve`: Ctrl+C path

### `__main__.py`
- [ ] `python -m recall --version` exits 0 with the version string

## Performance gate

- [ ] 3000-note corpus: search miss < 200 ms, cache hit < 50 ms (in-suite)

## Data-safety gate

- [ ] Tests never open the live `~/.recall` store
- [ ] `clean` defaults to dry-run everywhere (CLI, MCP, API)
- [ ] Vault `file` docs and superseded history are never cleaned
- [ ] Secrets are redacted on every write and in every test fixture
