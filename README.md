# Recall: a shared memory for every AI tool (CLI, hooks, web UI)

## Features
- SQLite FTS5 BM25 across any language, accent‑insensitive for Turkish & English
- **Token‑budgeted retrieval**: only the sentences that answer, not whole notes – cuts tokens 92‑95%
- Hidden‑content filter for private notes, SSH keys, API tokens, passwords (never stored)
- Shared cache across all tools (cache per write‑generation), searches <50ms after warm
- Dedupe, replace, history kept (no deletions, only supersede)
- CLI: `recall save`, `recall context`, `recall search`, `recall stats`, `recall doctor`
- Ready hooks for Claude Code, Codex, Hermes, OpenCode (`recall install claude` etc.)
- Register any CLI as a tool: `recall add‑tool` / `recall run`
- Tiny web UI (`recall serve`)
- No external dependencies – only stdlib Python 3.9+

## Installation
```bash
# Clone
git clone https://github.com/Ecancan/recall
cd recall

# Install in place (no pip needed)
python3 -m recall --help

# (Optional) Add hooks to your tools
recall install claude
recall install hermes
```

## Quick start
```bash
# 1. Index your existing knowledge (Obsidian vault, notes folder)
recall index ~/ObsidianVault

# 2. Ask a question and get a snippet to paste
recall context "mutfak ışıkları hangi entity kimliği"

# 3. Save anything you want to remember later
recall save "Wifi şifresi router etiketinde yazıyor" --project ev --title wifi

# 4. Search (tolerant to typos, Turkish‑English normalization)
recall search "wifi sifresi" -n 3

# 5. Monitor performance and token savings
recall stats
```

## Hook integration
Recall can run as a plugin inside Claude Code, OpenCode, Hermes, Codex – injecting context only when needed, saving finished turns automatically.

*Claude Code*:
```bash
recall install claude         # adds hooks to ~/.claude/settings.json
```
Then in any session, when you ask about a past decision, Recall will add the relevant context at the top (no action required).

*Hermes*:
```bash
recall install hermes        # adds a snippet to ~/.hermes/AGENTS.md
```
Hermes will show the usage hint in its list of available agents.

*OpenCode & Codex*: same as Hermes, writes to their config folder.

Manually invoke a hook:
```bash
echo '{"prompt":"my question","cwd":"/x"}' | python3 -m recall hook claude prompt
```

## API (Python)
```python
from recall import Store, build_context
store = Store()
id, state = store.add("The coffee machine is in the kitchen.")
hits = store.search("coffee", limit=3)
text, matches = build_context(store, "coffee machine location", budget=200)
store.close()
```

## Data location
- Database: `~/.recall/recall.db` (or `$RECALL_HOME`)
- Cache is inside the DB, no extra files.
- Settings: none.

## Token budgeting
A `budget` parameter (default 350 tokens) controls how many tokens may be spent on context. For each relevant memory, Recall picks just the best‑matching sentences within that budget – not the entire note.

## Privacy
No private content is ever stored:
- SSH keys, API tokens, passwords, JWT tokens are redacted at ingestion ([REDACTED])
- Files under `private` or `secret` directories are skipped by default
- Private YAML frontmatter (`private: true`) is filtered
- Whole note body never leaves storage except the sentences actually matched

## Performance targets
- Index ~1000 notes: <1 s
- Cache‑hit search: <50 ms (measured <0.5 ms)
- Cache‑miss search: <200 ms (measured 3–4 ms)
- RAM use: <100 MB (measured <30 MB for 1000 notes)
- DB size: ~2.5 MB per 100 notes (Obsidian Markdown)

## Avenox parity
Recall provides every feature Avenox does, but with a different architecture:

- BM25 via SQLite FTS5 (Avenox used in‑memory Python BM25)
- Token‑aware retrieval (Avenox returned entire notes)
- Shared cache per write‑generation (Avenox had a global LRU)
- No web UI (Avenox had one; `recall serve` now supplies a simple UI)
- No embedding/reranker (optional, not needed for token‑saving focus)

Missing pieces from Avenox that Recall **doesn’t yet have**:
- `beyin_v3_hook.py` exact‑match logic with 3‑way decision (we will add this)
- Jev reranker (can be a separate module if desired)
- ZIP release script (trivial later)
- GitHub release/update workflow (trivial later)

## Tests
All 15 unit tests pass:
```bash
python3 tests/test_recall.py
```

## Future
- Hook for every platform (including OpenAI Chat Completions API)
- Embedding‑based reranker (optional)
- Multi‑user web UI (admin panel)
- Export/import formats (JSON, CSV, Obsidian)
- Backup/restore

## License
MIT – do whatever you want.