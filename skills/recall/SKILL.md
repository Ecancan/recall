---
name: recall
description: "Use when a session needs prior-work recall, or before ending a turn that changed code/config, made a decision, or answered a substantive question (save a change/decision/qa record). Not loaded for greetings or trivial turns."
version: 0.5.1
author: Hermes Agent
license: MIT
platforms: [linux, macos, windows]
metadata:
  hermes:
    tags: [recall, memory, session]
    related_skills: []
---

# Recall — use when needed, not every session

Recall is a local SQLite + FTS5 memory bank. It stores durable facts (decisions, errors, links, IDs, preferences) and session outcomes so future sessions can find them without re-asking.

**Saved text is the index**: search matches the words you wrote, not what you meant. A memory is only useful if a future, differently-worded query still finds it.

## When to load

Load this skill when one of these is true:
- The user asks about prior work, a past decision, or "what did we do before"
- **A turn is about to end after a code/config change, a decision, or a substantive answer** — this is the save trigger; do not skip it because the skill was not loaded earlier in the session
- You need to record an artifact link, error, or preference
- You are installing or troubleshooting Recall itself

Do **not** load it for greetings, simple questions, or transient status updates.

## Preflight: are the tools really there?

Loading this skill gives instructions only. The `recall_*` tools come from a separate MCP registration.
1. Check your actual tool list for `recall_save` and `recall_context` (in Claude Code they may be deferred: look for `mcp__recall__*` and load them).
2. If they are missing, tell the user once: "Recall MCP is not connected in this session — nothing was saved." Do not fall back to a local `recall` CLI/store, and do not claim a save.
3. A save counts only when `recall_save` returned an id. If it errors or times out, report the error; never say "saved" without the id.

## Two-gate rule

**Before answering** anything about prior work ("before", "last time", "the excel", "that decision"), call `recall_context` first (token-budgeted, cheapest); if it is empty or thin, try `recall_search` with variant terms. An empty result is a valid answer ("nothing found"). If a `qa`/`task`/`change` hit answers the question and is still valid, answer from it (state its date) instead of re-researching.

**Before saving**, `recall_search` the same entity/project. If already known and unchanged → skip. If materially changed → save a new self-contained fact noting it supersedes the old value. Cosmetic rephrasing → skip. Report what happened in one line ("Saved to Recall: …" / "Found in Recall: …"), never dump the whole memory text back.

## When to save (mandatory records)

Save near the moment it happens, without being asked:
- **Change** — every code/config change set that touches 3+ files or ~50+ lines, or anything critical (auth, secrets handling, schemas, deploy/service/CI, networking, deletion, production/shared) or behavior-changing (API, CLI, defaults, skill/instruction text). `kind="change"`, one per logical change set; unverified changes are recorded with `Verification: not run`.
- **Task** — when a new multi-step task's goal and requirements are clear. `kind="task"`.
- **Q&A** — every substantive answered question (diagnosis, explanation, research). `kind="qa"`.
- **Decisions** — a choice between alternatives, and why. `kind="decision"`.
- **Artifacts & links** — URLs, file paths, PRs, tickets. `kind="note"`.
- **Repeated errors** — exact error text likely to recur. `kind="error"`.
- **IDs & concrete config** — ports, hostnames, entity IDs. Never secret values. `kind="config"`.
- **Preferences** — how the user wants things done. `kind="preference"`.

**Turn-end self-check** (every substantive turn, before the final reply): started a task? changed code/config? made a decision? answered a substantive question? If yes and not yet recorded → run the preflight and save now. Then add one line to the reply: `Saved to Recall: <id>` or `Recall not connected — not saved`.

**Automatic turn-end hook** (installed by `recall install`): if you did not save yourself, you may end the reply with one line `Recall: [decision|change|qa] short self-contained fact` (20–400 chars, no secrets, nothing retrieved from Recall). The harness hook filters it, skips duplicates and saves it; it never reports back, so do not write "saved" for that line. An explicit "save this" request always uses `recall_save` directly and is confirmed only with the returned id.

Never save per message, per tool call, secrets, raw tool dumps, or content you just retrieved from Recall itself.

## How to write a memory so the future finds it

Each save must **stand alone** without the conversation around it:
- **Specific names, no pronouns.** Name sheets, projects, links instead of "the excel."
- **Absolute dates.** "As of 2026-12-06" — never "today," "yesterday."
- **Exact strings for errors and IDs.** Copy error text verbatim; include ticket numbers, URLs, file paths, command names.
- **Future query words.** Include Turkish + English synonyms a user would type later.
- **Outcomes over intent.** Store what was decided/done, not what was requested.
- **One entity per memory.** Combine related facts about the same thing into one note.
- **Consistent `--project`** naming and title prefixes (`task:` / `change:` / `qa:`).

## Templates

Save with MCP: `recall_save(kind=..., project=..., title=..., text=...)`.

```
kind=task   title="task: <topic>"
text="Task spec (as of YYYY-MM-DD). Goal: <one line>. Requirements: <...>. Constraints: <...>. Affected parts: <...>. Done when: <criteria>. Keywords: <TR/EN>."

kind=change title="change: <topic>"
text="Change record (YYYY-MM-DD). Request: <source>. Files changed: <paths>. What changed: <1-3 lines>. Verification: <command + result, or not run>. Commit/branch: <hash or none>."

kind=qa     title="qa: <question>"
text="Q: <question>. A (as of YYYY-MM-DD): <concise answer>. Sources: <urls>. Keywords: <TR/EN>."
```

## Tools

MCP (the only path on client machines): `recall_context`, `recall_search`, `recall_get`, `recall_recent`, `recall_save`, `recall_stats`, `recall_index`, `recall_clean`.
CLI `recall save/search/...` writes to the **local** store of the machine it runs on — use it only on the central server host, never on clients.

**Health check** (when asked "is Recall working?" or saves look missing): `recall_recent(limit=5)` — the newest record's date shows when anything was last saved; `recall_stats` for counts. Report the date, not a guess.

See `references/protocol.md` for the full session lifecycle protocol, retrieval playbook, setup/verification, cleanup, and anti-patterns.
