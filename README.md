# Recall: a shared memory for every AI tool (CLI, hooks, web UI)

## Architecture & Flow

Recall is a local, privacy-first memory layer that sits between your knowledge sources (Obsidian vaults, notes, CLI saves) and every AI tool you use. One SQLite database (`~/.recall/recall.db`) holds everything; there are no external dependencies and no network calls.

### System overview

```mermaid
flowchart TB
    subgraph Sources["Knowledge sources"]
        OBS["Obsidian vault<br/>.md files"]
        NOTES["Notes folders<br/>.md / .txt"]
        CLI_SAVE["recall save<br/>manual facts"]
    end

    subgraph RecallCore["Recall core (src/recall/)"]
        INGEST["Ingestion<br/>store.index_dir / store.add"]
        PRIV["Privacy filter<br/>privacy.redact + frontmatter"]
        CHUNK["Chunking<br/>clean_md + split_chunks<br/>90-word paragraphs"]
        DB[("SQLite DB<br/>~/.recall/recall.db<br/>docs · chunks · FTS5<br/>cache · events · ledger")]
        SEARCH["Search<br/>FTS5 BM25 +<br/>TR/EN normalization"]
        CTX["Context builder<br/>context.build<br/>token-budgeted snippets"]
    end

    subgraph Consumers["Consumers"]
        CLI["CLI<br/>recall search / context / stats"]
        HOOKS["Agent hooks<br/>Claude Code · Hermes<br/>OpenCode · Codex"]
        TOOLS["Registered tools<br/>recall run"]
        WEB["Web UI<br/>recall serve<br/>:8765"]
    end

    OBS --> INGEST
    NOTES --> INGEST
    CLI_SAVE --> INGEST
    INGEST --> PRIV
    PRIV --> CHUNK
    CHUNK --> DB
    DB --> SEARCH
    SEARCH --> CTX
    CTX --> CLI
    CTX --> HOOKS
    CTX --> TOOLS
    DB --> WEB
```

### How a note becomes retrievable (indexing flow)

```mermaid
flowchart LR
    A[".md file<br/>Obsidian vault"] --> B{"Sensitive path?<br/>private/secret/...<br/>privacy.sensitive_path"}
    B -- yes --> X["skipped"]
    B -- no --> C{"Frontmatter<br/>private: true ?<br/>privacy.is_private"}
    C -- yes --> X
    C -- no --> D["Redact secrets<br/>privacy.redact<br/>keys · tokens · JWT · passwords"]
    D --> E["Clean markdown<br/>store.clean_md<br/>[[links]] · tables · checkboxes"]
    E --> F["Split into chunks<br/>store.split_chunks<br/>~90 words, heading-aware"]
    F --> G[("docs + chunks<br/>+ FTS5 index")]
    G --> H{"mtime+size<br/>unchanged?"}
    H -- yes --> I["skip (incremental)"]
    H -- no / new --> G
```

Key guarantees at ingestion:
- **Secrets are redacted in place** (`[REDACTED:key]`, `[REDACTED:token]`, ...) before anything is stored — private keys, GitHub/AWS tokens, JWTs, `password: ...` assignments.
- **Private notes never enter the DB**: folders matching `private|secret|şifre|gizli|...`, or frontmatter `private: true` / `gizli: true`.
- **Retired notes are skipped**: frontmatter `status: superseded|retired|eski|...`.
- **Incremental**: unchanged files (same mtime+size+hash) are skipped on re-index.

### How a question becomes context (retrieval flow)

```mermaid
flowchart TB
    Q["User / agent prompt<br/>\"mutfak ışıkları hangi entity?\""] --> NORM["Normalize<br/>text.groups + norm<br/>TR-fold + EN-fold variants"]
    NORM --> CACHE{"Cache hit?<br/>per write-generation"}
    CACHE -- yes --> HIT["cached ranked hits"]
    CACHE -- no --> FTS["FTS5 BM25 search<br/>unicode61, diacritics off<br/>typo-tolerant expansion"]
    FTS --> RANK["Rank: best chunk per doc<br/>+ coverage filter<br/>min_coverage = 0.5"]
    RANK --> SNIP["Snippet extraction<br/>context.snippet<br/>best-matching sentences only"]
    SNIP --> BUDGET{"Within token budget?<br/>default 350 tokens<br/>est_tokens ≈ len/3.6"}
    BUDGET -- no --> TRIM["drop / clip<br/>lowest-ranked hits first"]
    BUDGET -- yes --> OUT["Compact context block<br/>- Title › Heading: sentence..."]
    TRIM --> OUT
    OUT --> AGENT["Injected into agent prompt<br/>or printed by `recall context`"]
    OUT --> LOG[("events table<br/>tokens delivered vs whole-note<br/>→ token-savings stats")]
```

Why it's cheap: BM25 runs inside SQLite (nothing loaded into RAM), and only the winning sentences per note are delivered — typically **92–95% fewer tokens** than pasting whole notes.

### Agent hook flow (zero-action memory)

```mermaid
sequenceDiagram
    participant U as User
    participant A as Agent<br/>(Claude Code / Hermes / OpenCode / Codex)
    participant R as Recall hook<br/>(python3 -m recall hook)
    participant S as Store<br/>(SQLite FTS5)

    U->>A: ask a question about past work
    A->>R: hook event "prompt" (JSON on stdin)
    R->>S: context.build(prompt, budget=350)
    S-->>R: ranked hits + snippets (or empty)
    R-->>A: context block (if relevant)
    A->>U: answer, now informed by Recall
    Note over A,R: hooks are installed once via<br/>`recall install claude|hermes|...`
```

When nothing is relevant, Recall returns an empty string — **zero tokens spent**.

### Module map

| Module | Responsibility |
|---|---|
| `store.py` | SQLite schema (`docs`, `chunks`, FTS5 `fts`, `cache`, `events`, `ledger`), ingestion, search, dedupe/correct/forget, per-doc `uses` tracking + `clean` for never-used docs |
| `privacy.py` | Secret redaction patterns, sensitive-path detection, frontmatter parsing (`private` / retired filtering) |
| `text.py` | Turkish/English normalization & folding, synonym groups, tokenization |
| `context.py` | Token-budgeted snippet building (`build`, `snippet`); delivered hits count as uses |
| `cli.py` | Argument parsing & command dispatch (`save`, `search`, `context`, `index`, `hook`, `install`, `stats`, `doctor`, `clean`, `show`, `recent`, `serve`, ...) |
| `tools.py` | Registered CLI tools (`add-tool` / `run`): injects context, runs the command, saves the result back |
| `web.py` | Tiny local web UI served by `recall serve` |

### Data model (single SQLite file)

```mermaid
erDiagram
    docs ||--o{ chunks : "split into"
    docs {
        string id PK
        string title
        string source
        string kind
        string project
        string status "active | superseded"
        string replaces "FK -> docs.id (correction chain)"
        string hash "content hash (dedupe)"
        int tokens
        float mtime
        float created
        float updated
        int uses "retrieval count (get/context delivery)"
        float last_used "last retrieval time"
        string text "full cleaned text"
    }
    chunks {
        int id PK
        string doc FK
        int n "chunk index"
        string head "heading"
        string text "chunk body (~90 words)"
    }
    fts {
        string title
        string body "chunk text, BM25-indexed"
    }
    cache {
        string key "query hash"
        int gen "write generation"
        string val "serialized hits"
    }
    events {
        float ts
        string tool
        string q
        int hits
        int out_tokens
        int full_tokens
        int cached
        float ms
    }
```

- `docs` — one row per memory (note or saved fact). Corrections don't delete: `correct` creates a new doc with `replaces` pointing at the old one and marks the old `superseded`. Each doc also carries `uses` / `last_used` retrieval counters (incremented on `get` and on context delivery, never on save) that power popularity ranking and `recall clean`.
- `chunks` + virtual table `fts` (FTS5, `tokenize='unicode61 remove_diacritics 0'`) — BM25 search runs entirely in SQLite.
- `cache` — results cached per write-generation; any write bumps the generation and invalidates stale entries.
| `events` | Every context delivery logged (tokens delivered vs. whole-note tokens) → powers `recall stats`. Delivered hits also increment each doc's `uses` counter. |
| `ledger` | Idempotency keys for hook/tool runs. |

## Features
- SQLite FTS5 BM25 across any language, accent‑insensitive for Turkish & English
- **Token‑budgeted retrieval**: only the sentences that answer, not whole notes – cuts tokens 92‑95%
- Hidden‑content filter for private notes, SSH keys, API tokens, passwords (never stored)
- Shared cache across all tools (cache per write‑generation), searches <50ms after warm
- Dedupe, replace, history kept (no deletions, only supersede) — except `recall clean` (below)
- **Popularity tracking**: `uses` counter per doc (incremented on `get` / delivered context hits, never on save); frequently retrieved memories are the important ones — they get a small ranking boost and appear in `recall stats` top-used
- **`recall clean`**: deletes memories that were saved but never (or rarely) retrieved again (dry-run by default; `--execute` deletes; default: >90 days old AND zero uses; vault `file` docs and superseded history are never deleted)
- CLI: `recall save`, `recall context`, `recall search`, `recall stats`, `recall doctor`, `recall clean`, `recall show`, `recall recent`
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

# 6. Periodically remove saved-but-never-used memories (dry-run first, then --execute)
recall clean --days 90
recall clean --days 90 --execute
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
result = store.clean(days=90, execute=False)   # dry-run: saved-but-never-used, older than 90d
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
All 18 unit tests pass:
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