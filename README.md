# Recall — Personal Knowledge Recall Assistant

**Recall** — **Personal knowledge recall assistant with vector search and web UI**.
A local-first **second brain** for your AI tools: **Claude Code**, **OpenAI Codex**,
**Hermes**, and **OpenCode** share one memory, in one SQLite database on your machine.
Search with **FTS5 BM25 + Turkish/English normalization**, inject only the sentences
that answer the question, and cut prompt tokens **92–95 %** versus pasting whole notes.

> **About line:** Recall — Personal Knowledge Recall Assistant | Second Brain for
> Claude Code, Codex, Hermes & OpenCode. Local-first memory, FTS5 vector search,
> Web UI. Privacy-first: SQLite DB, no cloud, no network calls.

One self-contained Rust binary (macOS · Linux · Windows, x86_64 + arm64) · no cloud, no network calls
during search/context delivery · secrets redacted before storage.

**Contents**

- [Overview](#overview)
- [Why Recall?](#why-recall)
- [Features](#features)
- [Installation](#installation)
- [Quick start](#quick-start)
- [Hook integration — Claude Code, Hermes, OpenCode, Codex](#hook-integration--claude-code-hermes-opencode-codex)
- [Commands](#commands)
- [Web UI](#web-ui)
- [Architecture & flow](#architecture--flow)
- [Data location](#data-location)
- [Upgrading](#upgrading)
- [Migrating from the Python version](#migrating-from-the-python-version)
- [Token budgeting](#token-budgeting)
- [Privacy](#privacy)
- [Performance](#performance)
- [Development](#development)
- [Future](#future)
- [FAQ](#faq)

## Overview

Every AI coding agent forgets between sessions. You re-explain the project, paths,
decisions, and IDs every time — and the model burns tokens re-reading whole notes.

Recall fixes that with a simple contract:

1. **Index** your Obsidian vault or notes folder (`recall index <path>`).
2. **Save** durable facts as you work — decisions, artifact links, errors, configs,
   preferences (`recall save "…"`).
3. **Retrieve** just the relevant sentences for a prompt
   (`recall context "…?"`), token-budgeted, typo-tolerant, Turkish-aware.
4. **Wire it in once** per agent (`recall install claude|hermes|opencode|codex`),
   and the agent injects context only when a question looks like it's about
   prior work. When nothing matches, Recall returns an empty string — **zero
   tokens spent**.

The same store is readable from the CLI, from agent hooks (Claude Code · Hermes ·
OpenCode · Codex), from the MCP server (`recall mcp`), and from the built-in
web UI (`recall serve`, default `http://127.0.0.1:8765`).

## Why Recall?

| Need | Without Recall | With Recall |
|---|---|---|
| Agent remembers past work | You re-paste notes and links | Token-budgeted snippets, only the answering sentences |
| Turkish + English queries | Accent mismatch, English-only stemming | TR/EN folding, typo-tolerant expansion |
| Secrets in notes | Stored verbatim, leak risk | Redacted at ingestion (`[REDACTED:…]`), private paths/frontmatter skipped |
| Cross-tool memory | Claude/Codex/Hermes/OpenCode each isolated | One SQLite file, shared by every tool |
| Corrections | Overwrite loses history | `correct` supersedes; old doc kept, `replaces` chain |
| Cost control | Whole-note context, 5–20× tokens | Best sentences only; **92–95 % fewer tokens** |

## Features

- **FTS5 BM25 search** inside SQLite (`unicode61 remove_diacritics 0`), accent‑
  insensitive for Turkish & English, typo‑tolerant query expansion.
- **Token‑budgeted retrieval** — only the sentences that answer, not the whole
  note (default budget 350 tokens; est. ≈ len/3.6).
- **Second‑brain ingestion** — Obsidian `.md` vaults and notes folders, chunked at
  ~90 words (heading-aware), cleaned of `[[wikilinks]]`, tables, checkboxes.
- **Privacy filter** — secrets (SSH keys, GitHub/AWS tokens, JWTs, `password: …`)
  redacted in place; folders matching `private|secret|şifre|gizli|…` and
  frontmatter `private: true` / `gizli: true` never enter the DB; retired
  notes (`status: superseded|retired|eski|…`) are skipped.
- **Incremental indexing** — unchanged files (mtime+size+hash) skipped on re-index.
- **Curated saves** — `recall save`, `--kind` (`note`, `decision`, `error`,
  `config`, `preference`), dedupe, `correct` (supersede, history kept), `forget`.
- **Usage tracking & cleanup** — per-memory `uses` counter; `recall clean`
  dry-run by default, `--execute` to delete never-used/low-use old saves
  (indexed `file` docs are never touched).
- **Agent hooks** — `recall install claude|hermes|opencode|codex` wires hooks +
  MCP registration in one command.
- **MCP server** — `recall mcp` (stdio, JSON-RPC 2.0): `recall_search`,
  `recall_context`, `recall_get`, `recall_recent`, `recall_save`,
  `recall_index`, `recall_stats`, `recall_clean`. Add `--http` to serve the same tools over
  Streamable HTTP so several machines/harnesses share one central memory
  (bind it to loopback or a private tailnet address). When MCP is unavailable
  in a harness, the CLI falls back to the same DB with identical results.
- **Register any CLI as a tool** — `recall add-tool NAME 'cmd {prompt}'` /
  `recall run NAME "…"`: injects context, runs the command, saves the result back.
- **Web UI** — `recall serve --port 8765` (local dashboard; build it once, see [Web UI](#web-ui)).
- **Zero runtime dependencies** — a single static-ish Rust binary (SQLite and the web UI are built in).

## Installation

Recall ships as **one self-contained binary** (Rust; web dashboard embedded, SQLite
bundled) for macOS, Linux and Windows on x86_64 and arm64. No runtime, no Node, no root.

```bash
# macOS / Linux
curl -fsSL https://github.com/Ecancan/recall/releases/latest/download/install.sh | sh
```

```powershell
# Windows
irm https://github.com/Ecancan/recall/releases/latest/download/install.ps1 | iex
```

The installer picks the right build, verifies it against `SHA256SUMS`, and puts
`recall` in `~/.local/bin` (Windows: `%LOCALAPPDATA%\Programs\recall`, added to PATH).
Without a matching release asset it falls back to
`cargo install --git https://github.com/Ecancan/recall recall`.

Installer options (macOS/Linux, after `sh -s --`): `--remote URL --token-file FILE`,
`--local`, `--dir DIR`, `--version vX.Y.Z`, `--from-source`. Environment:
`RECALL_VERSION`, `RECALL_INSTALL_DIR` (default `~/.local/bin`), `RECALL_REPO`,
`RECALL_BASE_URL`. Windows parameters: `-Remote`, `-TokenFile`, `-Local`, `-Version`,
`-Dir`.

Both installers **always run `recall migrate --apply`** after installing, so a machine
that still had the old Python Recall is converted automatically (see
[Migrating from the Python version](#migrating-from-the-python-version)).

### Wire every agent harness in one step

```bash
# Central server (recommended for several machines/agents): no local database is created
curl -fsSL https://github.com/Ecancan/recall/releases/latest/download/install.sh | \
  sh -s -- --remote https://your-host:8443/mcp --token-file ~/.config/recall/mcp.token

# Local store on this machine only
curl -fsSL https://github.com/Ecancan/recall/releases/latest/download/install.sh | sh -s -- --local
```

Same thing after install:

```bash
recall install all                                    # local store + hooks + autostart web UI (--no-service to skip)
recall install all --remote https://host:8443/mcp --token-file ~/.config/recall/mcp.token
recall install claude|codex|hermes|opencode [--remote URL] [--remove]
recall install service                                # only the autostart web UI (launchd / systemd user unit)
```

`recall install all` sets up the local store, MCP registration and turn hooks in
Claude Code/Codex/Hermes/OpenCode, the `recall` skill, an AGENTS.md snippet and the
autostart web UI service. `recall install` with no target does the same for every
harness it finds (config directory or binary on `PATH`).

`--remote` registers Recall's built-in stdio→HTTP bridge (`recall mcp --remote URL
--token-file FILE`) in Claude Code, Codex, Hermes and OpenCode, installs the
`recall` skill, a Recall block (`AGENTS.md`, or `~/.claude/CLAUDE.md` for Claude Code) and
the turn hooks for each; the hooks talk to the same central server.
The token stays in its file; it is never written into harness configs.

### Manual MCP registration (if you don't use `recall install`)

Every harness runs the same stdio bridge; the token stays in its file:

```bash
# Claude Code
claude mcp add --scope user recall -- recall mcp --remote https://host:8443/mcp --token-file ~/.config/recall/mcp.token
```

```toml
# Codex — ~/.codex/config.toml
[mcp_servers.recall]
command = "recall"
args = ["mcp", "--remote", "https://host:8443/mcp", "--token-file", "/home/me/.config/recall/mcp.token"]
```

```yaml
# Hermes — ~/.hermes/config.yaml
mcp_servers:
  recall:
    command: recall
    args: [mcp, --remote, "https://host:8443/mcp", --token-file, /home/me/.config/recall/mcp.token]
```

```json
// OpenCode — ~/.config/opencode/opencode.json
{"mcp": {"recall": {"type": "local", "enabled": true,
  "command": ["recall", "mcp", "--remote", "https://host:8443/mcp", "--token-file", "/home/me/.config/recall/mcp.token"]}}}
```

Then copy `skills/recall/` (SKILL.md + `references/`) into the harness's skills
directory and add the Recall block from `recall install` (or write it yourself):
the skill only loads on demand, so the always-loaded instruction file must carry
the **turn-end check** — "before the final reply of a turn that changed
code/config, made a decision or answered a substantive question, load the skill
and save a change/decision/qa record; report the id or say it was not saved".
Without it, agents search Recall but rarely save.

### Verify the install

Run these after installing and whenever saves look missing:

| Check | How | Healthy |
|---|---|---|
| Binary | `recall --version`, `recall doctor` | version prints, doctor clean |
| Registered | `claude mcp list` / harness MCP list | `recall` connected |
| Tools in session | tool list of a **new** session | `recall_context`, `recall_save`, … present |
| Server | `recall_stats` from the agent | counts, no auth error |
| Write path | `recall_save` then `recall_get(<id>)` | id returned and readable |
| Freshness | `recall_recent` | `age_h` of newest record matches recent work |
| Turn-end rule | grep `Automatic hook` in `~/.claude/CLAUDE.md`, `~/.hermes/AGENTS.md`, `~/.codex/AGENTS.md` | present |
| Hooks | `~/.claude/settings.json`, `~/.codex/hooks.json`, `hooks:` in `~/.hermes/config.yaml`, `~/.config/opencode/plugins/recall-hooks.js` | `recall … hook <agent> prompt/stop` present |

Loading the skill does not prove the tools exist: an agent without the MCP
registration can read the skill but cannot save. The skill tells agents to say
"Recall not connected — not saved" in that case instead of claiming a save.

### Build from source

```bash
git clone https://github.com/Ecancan/recall.git && cd recall
(cd web && npm ci && npm run build)          # embeds the dashboard (optional)
cargo build --release
./target/release/recall --help
```

Or `cargo install --git https://github.com/Ecancan/recall recall` — that build has no
embedded UI unless `web/dist` existed at compile time; serve a built dashboard with
`recall serve --dist DIR`.

### Server deployment

```bash
recall mcp --http --host 127.0.0.1 --port 8767 --token-file /etc/recall/mcp.token
recall serve --port 8765
```

systemd examples: [`deploy/recall-mcp.service`](deploy/recall-mcp.service) and
[`deploy/recall-web.service`](deploy/recall-web.service) (binary at
`/usr/local/bin/recall`, `RECALL_HOME=/var/lib/recall`, `User=hermes`). Expose them
privately, e.g. with `tailscale serve`.

## Quick start

```bash
# 1. Index your existing knowledge (Obsidian vault, notes folder)
recall index ~/path/to/ObsidianVault

# 2. Ask a question and get a compact, paste-ready block
recall context "mutfak ışıkları hangi entity kimliği"

# 3. Save anything you want to remember later
recall save "Wi‑Fi şifresi router etiketinde yazıyor" \
  --project ev --title "Wi-Fi password location"

# 4. Global search (tolerant to typos, Turkish/English normalization)
recall search "wifi sifresi" -n 3

# 5. Monitor performance and token savings
recall stats

# Health check — duplicates, stale notes, empty index
recall doctor
```

Save only durable, generalizable facts: decisions and why, artifact links
(bare URL/path), exact error text, IDs/ports/hostnames, working-style
preferences. Never save secret values — save *where* they live, not the creds.

## Hook integration — Claude Code, Hermes, OpenCode, Codex

Prompt and stop hooks capture up to five distinct HTTP(S) links per message as
searchable notes without a footer. Only the normalized URL, project and labels
are indexed, not surrounding prose. Query strings and fragments are discarded,
so query-dependent links may lose their destination. Common sensitive paths,
credentials, IP addresses and opt-out messages (“kaydetme”, “do not save”) are
skipped; this is a heuristic, not a guarantee that a URL is public. No link is fetched.
Use “Routewise repo linki” or search by host/path via recall_search. No history import.

- **Prompt hook** — when the prompt asks for links or points at earlier work ("önceki", "daha önce",
  "last time", "we decided", …) it calls `recall_context` and injects the result as
  untrusted reference context. Other prompts cost zero tokens.
- **Turn-end hook** — never archives the turn. Besides link extraction it checks a URL-free final reply line
  `Recall: [decision|change|qa] fact` written by the agent, drops it if it is too short or
  long, looks like a secret, or is already stored (`recall_search`), and otherwise calls
  `recall_save`. A save without a returned id counts as failed.
- **Manual save** — "save this" still goes straight to the `recall_save` MCP tool.

With `--remote` the hooks use the central server through the same bridge (4 s timeout,
fail-open); without it they use the local store.

| Agent | Hook events | Where |
|---|---|---|
| Claude Code | `UserPromptSubmit`, `Stop` | `~/.claude/settings.json` |
| Codex | `UserPromptSubmit`, `Stop` | `~/.codex/hooks.json` |
| Hermes | `pre_llm_call`, `post_llm_call` | `hooks:` in `~/.hermes/config.yaml` (approve once: `hermes --accept-hooks` or the first-use prompt) |
| OpenCode | `chat.message` + system transform, `session.idle` | `~/.config/opencode/plugins/recall-hooks.js` |

`recall install` (no target) wires every detected harness; `recall install <agent>` one;
`--remove` takes hooks, MCP entry, snippet and skill out again.

Manually invoke a hook (reads JSON on stdin):

```bash
echo '{"prompt":"what did we decide before about the db?","cwd":"/x"}' | recall hook claude prompt
echo '{"last_assistant_message":"…\nRecall: [decision] Project X uses SQLite for offline use."}' | recall hook claude stop
```

Two-gate discipline (built into the bundled skill):

- **Before answering** about prior work, search first (`recall_context` /
  `recall_search`); try synonym variants (Turkish/English, abbreviations).
- **Before saving**, search first (novelty gate) — skip if already known and
  unchanged; save a superseding note only when facts materially changed.

## Commands

```
recall [--home DIR] [-V] {save,search,context,show,recent,index,correct,
  forget,add-tool,run,tools,hook,install,stats,doctor,clean,export,serve,mcp,
  migrate,upgrade}
```

| Command | What it does |
|---|---|
| `recall save "text" [--title T] [--kind K] [--project P] [--source S]` | Save a fact/note (deduped by content hash) |
| `recall search "query" [-n N]` | Ranked search, one line per hit |
| `recall context "question" [-n N] [--budget TOKENS]` | Compact context block to paste into a prompt |
| `recall show <id\|title>` | Print one memory in full |
| `recall recent [-k KIND] [-n N]` | Latest memories, newest first |
| `recall index <path>...` | Index a notes folder (incremental) |
| `recall correct <id> "new text"` | Replace a wrong memory; old kept as history (`replaces` chain) |
| `recall forget <id\|title>` | Delete a memory |
| `recall add-tool NAME 'cmd {prompt}'` / `recall run NAME "…"` / `recall tools` | Register & run any CLI with memory injection |
| `recall hook <agent> <event>` | Hook entry point (JSON on stdin) |
| `recall install claude\|hermes\|opencode\|codex\|all [--no-service]` | Wire hooks + MCP (+ autostart service unless `--no-service`) |
| `recall install [all] --remote URL --token-file FILE` | Wire every (detected) harness to a central server via the built-in stdio bridge, hooks included; no local DB |
| `recall install <agent> --remove` / `recall install service` | Unwire one harness / install only the autostart web UI |
| `recall stats` | Usage, speed, token savings (from the `events` log) |
| `recall doctor` | Health check: duplicates, stale notes, DB sanity, leftover legacy (Python) references |
| `recall clean [--days N] [--never-used] [--min-uses N] [--kind K] [--execute]` | Delete saved-but-never-used (or low-use, old) memories. **Dry-run by default**; `--execute` deletes. Never touches indexed `file` docs |
| `recall export` | Dump all memories as JSON |
| `recall serve [--port 8765]` | Tiny local web UI |
| `recall mcp [--http --host H --port 8767 --token-file F]` | MCP server: stdio by default, `--http` = Streamable HTTP endpoint `/mcp` |
| `recall mcp --remote URL --token-file F` | stdio→HTTP bridge to a central server (what `install --remote` registers) |
| `recall migrate [--apply] [--system] [--json]` | Convert a legacy install to this binary. Dry-run plan by default |
| `recall upgrade [--version vX.Y.Z] [--check] [--force]` | Self-update from GitHub releases (checksum verified), then `migrate --apply`; `--check` exits 10 when a newer release exists |

Global options: `--home DIR` (default `~/.recall`, env `RECALL_HOME`), `-V/--version`.

## One central memory over a private network (MCP over HTTP)

The stdio server is per-process; when several machines (a laptop, a homelab box,
containers) should share **one** memory, run Recall once and expose the same
tools over Streamable HTTP:

```bash
# on the host that owns the data
recall mcp --http --host 127.0.0.1 --port 8767 --token-file ~/.recall/mcp.token

# any client: POST JSON-RPC to /mcp, bearer token in Authorization
curl -s http://127.0.0.1:8767/mcp -H "Authorization: Bearer $TOKEN" \
  -H 'content-type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
```

- Endpoint is `POST /mcp` (JSON-RPC single message or batch; notifications get
  `202`), `GET /health` for supervisors, `DELETE /mcp` is a no-op.
- `--token-file` makes every request require `Authorization: Bearer <token>`;
  without it the server trusts the network it is bound to, so bind it to
  loopback or a private tailnet/VPN address — never a public interface.
- Put it behind TLS when it leaves loopback (e.g. `tailscale serve` gives you
  `https://<host>.<tailnet>.ts.net` with a real certificate and no open port).
- Point every harness at that URL (registered as an HTTP MCP server) and they
  all read/write the same SQLite bank on the server.

## Web UI

```bash
recall serve                          # http://127.0.0.1:8765
```

The dashboard (React/Vite, in `web/`) is **embedded in the binary** at compile time.
Browse, search, and inspect the same SQLite store — no account, no network.

Developing the UI: run `recall serve` and, in another shell, `cd web && npm run dev`
— the Vite dev server proxies API calls to `127.0.0.1:8765`. `recall serve --dist DIR`
serves a dashboard build from disk instead of the embedded one.

## Architecture & flow

Recall is a local, privacy-first memory layer that sits between your knowledge
sources (Obsidian vaults, notes, CLI saves) and every AI tool you use. One
SQLite database (`~/.recall/recall.db`) holds everything; there are no external
dependencies and no network calls.

### System overview

```mermaid
flowchart TB
    subgraph Sources["Knowledge sources"]
        OBS["Obsidian vault<br/>.md files"]
        NOTES["Notes folders<br/>.md / .txt"]
        CLI_SAVE["recall save<br/>manual facts"]
    end

    subgraph RecallCore["Recall core (src/*.rs)"]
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
        MCP["MCP server<br/>recall mcp"]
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
    CTX --> MCP
    DB --> WEB
```

### How a note becomes retrievable (indexing flow)

```mermaid
flowchart LR
    A[".md file<br/>Obsidian vault"] --> B{"Sensitive path?<br/>private/secret/şifre/gizli<br/>privacy.sensitive_path"}
    B -- yes --> X["skipped"]
    B -- no --> C{"Frontmatter<br/>private: true / gizli: true ?<br/>privacy.is_private"}
    C -- yes --> X
    C -- no --> D{"Retired?<br/>status: superseded|retired|eski<br/>privacy.is_retired"}
    D -- yes --> X
    D -- no --> E["Redact secrets<br/>privacy.redact<br/>keys · tokens · JWT · passwords"]
    E --> F["Clean markdown<br/>store.clean_md<br/>[[links]] · tables · checkboxes"]
    F --> G["Split into chunks<br/>store.split_chunks<br/>~90 words, heading-aware"]
    G --> H[("docs + chunks<br/>+ FTS5 index")]
    H --> I{"mtime+size<br/>unchanged?"}
    I -- yes --> J["skip (incremental)"]
    I -- no / new --> H
```

Key guarantees at ingestion:

- **Secrets are redacted in place** (`[REDACTED:key]`, `[REDACTED:token]`, ...)
  before anything is stored — private keys, GitHub/AWS tokens, JWTs,
  `password: ...` assignments.
- **Private notes never enter the DB**: folders matching
  `private|secret|şifre|gizli|...`, or frontmatter `private: true` /
  `gizli: true`.
- **Retired notes are skipped**: frontmatter
  `status: superseded|retired|eski|...`.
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

Why it's cheap: BM25 runs inside SQLite (nothing loaded into RAM), and only
the winning sentences per note are delivered — typically **92–95 % fewer
tokens** than pasting whole notes.

### Agent hook flow (zero-action memory)

```mermaid
sequenceDiagram
    participant U as User
    participant A as Agent<br/>(Claude Code / Hermes / OpenCode / Codex)
    participant R as Recall hook<br/>(recall hook)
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
| `src/main.rs` | Entry point |
| `src/cli.rs` | Argument parsing & command dispatch (`save`, `search`, `context`, `index`, `hook`, `install`, `migrate`, `upgrade`, `doctor`, ...) |
| `src/store.rs` | SQLite schema (`docs`, `chunks`, FTS5 `fts`, `cache`, `events`, `ledger`), versioned schema upgrades, ingestion, search, dedupe/correct/forget |
| `src/text.rs` | Turkish/English normalization & folding, synonym groups, tokenization |
| `src/context.rs` | Token-budgeted snippet building |
| `src/privacy.rs` | Secret redaction, sensitive-path detection, frontmatter parsing (`private` / retired filtering) |
| `src/difflib.rs` | Close-match scoring (SequenceMatcher ratio) for typo-tolerant query expansion |
| `src/tools.rs` | Agent hooks, registered CLI tools (`add-tool` / `run`), `install` wiring |
| `src/mcp.rs` | MCP server over stdio (JSON-RPC 2.0) |
| `src/http_mcp.rs` | MCP over Streamable HTTP (`recall mcp --http`) |
| `src/remote.rs` | stdio→HTTP bridge to a central server (`recall mcp --remote`) |
| `src/web.rs` | Web UI server and API (`recall serve`), embedded dashboard |
| `build.rs` | Embeds `web/dist` and the `skills/recall` skill files into the binary |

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
        int uses "delivery count (cleanup targeting)"
        float mtime
        float created
        float updated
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

- `docs` — one row per memory (note or saved fact). Corrections don't delete:
  `correct` creates a new doc with `replaces` pointing at the old one and
  marks the old `superseded`.
- `chunks` + virtual table `fts` (FTS5, `tokenize='unicode61 remove_diacritics 0'`)
  — BM25 search runs entirely in SQLite.
- `cache` — results cached per write-generation; any write bumps the
  generation and invalidates stale entries.
- `events` — every context delivery is logged (tokens delivered vs.
  whole-note tokens) → powers `recall stats`.
- `ledger` — idempotency keys for hook/tool runs.

## Data location

- Database: `~/.recall/recall.db` (or `$RECALL_HOME`)
- Cache is inside the DB, no extra files.
- Settings: none. `tools.json` (registered tools) and `aliases.json` live next to the DB.
- The schema is versioned (`PRAGMA user_version`). A newer database refuses to open on
  an older binary with a clear message — no silent downgrade.

## Upgrading

```bash
recall upgrade --check        # is a newer release available?
recall upgrade                # download, verify SHA256, replace the binary, run migrate --apply
recall upgrade --version v0.5.0
```

Re-running the installer does the same. Before a version/schema change the database
is backed up to `~/.recall/backups/` (`VACUUM INTO`), integrity-checked and upgraded.

## Migrating from the Python version

Recall used to be a Python package. The Rust binary reads the **same database file**
and exposes identical CLI commands and MCP tools, so migrating is only about rewiring:

```bash
recall migrate                # dry-run: show what would change
recall migrate --apply        # rewrite harness configs, services, skills; back up the DB
sudo recall migrate --system --apply   # servers: also rewrite /etc/systemd/system/recall-*.service
```

The installers run `recall migrate --apply` automatically. Every edited config keeps a
`.recall-bak` copy. Step-by-step guides for every scenario (personal machine, central
server clients, servers, Windows) and rollback: **[docs/MIGRATION.md](docs/MIGRATION.md)**.

## Token budgeting

A `budget` parameter (default 350 tokens) controls how many tokens may be
spent on context. For each relevant memory, Recall picks just the
best-matching sentences within that budget — not the entire note. Tune with
`recall context "…" --budget 200`.

## Privacy

No private content is ever stored:

- SSH keys, API tokens, passwords, JWT tokens are redacted at ingestion
  (`[REDACTED]`)
- Files under `private` or `secret` directories are skipped by default
- Private YAML frontmatter (`private: true` / `gizli: true`) is filtered
- Whole note body never leaves storage except the sentences actually matched

## Performance

| Operation | Target |
|---|---|
| Index ~1,000 notes | < 1 s |
| Cache-hit search | < 50 ms |
| Cache-miss search | < 200 ms |
| RAM (1,000 notes) | < 100 MB |
| DB size | ~2.5 MB per 100 notes (Obsidian Markdown) |

Searches run in SQLite; the cache serves repeat queries at < 1 ms after warm.

Compared to the former Python implementation, the Rust binary runs CLI commands
**~5–6× faster**, and the production server's resident memory dropped from
**21.9 MB to 6.4 MB**. Behavioral parity was verified by replaying recorded sessions
against both versions: **CLI 19/19, MCP HTTP 15/15, web 6/6** identical. Reports:
[docs/migration/verification/](docs/migration/README.md).

## Development

```bash
(cd web && npm ci && npm run build)   # optional, embeds the dashboard
cargo test
cargo build --release
```

CI: [`.github/workflows/rust.yml`](.github/workflows/rust.yml) builds and tests on
every push/PR; [`.github/workflows/release.yml`](.github/workflows/release.yml) builds
release binaries for all platforms with `SHA256SUMS` and the installers. To release,
bump the version in `Cargo.toml` and push a `v*` tag (e.g. `git tag v0.5.1 && git push origin v0.5.1`).

## Future

- Hook for every platform (including OpenAI Chat Completions API)
- Optional embedding-based reranker
- Multi-user web UI (admin panel)
- Export/import formats (JSON, CSV, Obsidian)
- Backup/restore

## FAQ

**Is Recall cloud-based?** No. Everything stays in `~/.recall/recall.db` on
your machine. No network calls during indexing, search, or context delivery.

**Which agents does it work with?** Claude Code, OpenAI Codex, Hermes, and
OpenCode — via hooks and the MCP server (`recall mcp`). Any other tool can
call the CLI (`recall context …`) or the MCP server.

**Does it need an embedding model or API key?** No. Search is FTS5 BM25 with
Turkish/English normalization. An embedding reranker is on the roadmap as an
optional module.

**How does it handle Turkish characters?** TR-fold/EN-fold normalization and
`unicode61 remove_diacritics 0`: `sifresi` finds `şifresi`, typo-tolerant
expansion covers the rest.

**What counts as a secret and gets redacted?** Private keys, GitHub/AWS
tokens, JWTs, and `password: …` assignments are redacted to `[REDACTED:…]`
before storage. Paths matching `private|secret|şifre|gizli` and frontmatter
`private: true` are skipped entirely.

**Why not just paste the whole note into the prompt?** Token cost. Recall
delivers only the answering sentences — typically 92–95 % fewer tokens — and
logs delivered-vs-full tokens to `events` for `recall stats`.

**Dependencies?** None at runtime: one binary with SQLite and the web UI built in.
Building from source needs a Rust toolchain (and Node only to build the dashboard).

**I had the old version installed — what happens to my data?** Nothing; it stays in
the same `recall.db`. Run `recall migrate --apply` (the installer does it for you).
See [docs/MIGRATION.md](docs/MIGRATION.md).

## License

MIT — do whatever you want.
