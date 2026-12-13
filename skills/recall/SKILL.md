---
name: recall
description: "Use when a session needs prior-work recall, durable decisions, change logs, or Q&A records. Not loaded every session by default."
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

Load this skill only when one of these is true:
- The user asks about prior work, a past decision, or "what did we do before"
- A task just finished and produced a durable result worth saving
- You need to record a decision, artifact link, error, or preference
- You are installing or troubleshooting Recall itself

Do **not** load it for greetings, simple questions, or transient status updates.

## Two-gate rule

**Before answering** anything about prior work ("before", "last time", "the excel", "that decision"), call `recall_context` first (token-budgeted, cheapest); if it is empty or thin, try `recall_search` with variant terms. An empty result is a valid answer ("nothing found"). If a `qa`/`task`/`change` hit answers the question and is still valid, answer from it (state its date) instead of re-researching.

**Before saving**, `recall_search` the same entity/project. If already known and unchanged → skip. If materially changed → save a new self-contained fact noting it supersedes the old value. Cosmetic rephrasing → skip. Report what happened in one line ("Saved to Recall: …" / "Found in Recall: …"), never dump the whole memory text back.

## When to save

Save one self-contained record when:
- **Decisions** — a choice between alternatives was made, and why. `kind="decision"`.
- **Artifacts & links** — URLs, file paths, PRs, tickets. Put the bare URL/path in the text. `kind="note"`.
- **Repeated errors** — exact error text likely to recur. `kind="error"`.
- **IDs & concrete config** — ticket numbers, entity IDs, ports, hostnames. Never secret values. `kind="config"`.
- **Preferences** — how the user wants things done. `kind="preference"`.
- **Session outcomes** — end-of-session summary of what was done.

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

```
recall save --kind task --project <proj> --title "task: <topic>" \
"Task spec (as of YYYY-MM-DD). Goal: <one line>. Requirements: <...>. Constraints: <...>. Affected parts: <...>. Done when: <criteria>. Keywords: <TR/EN>."

recall save --kind change --project <proj> --title "change: <topic>" \
"Change record (YYYY-MM-DD). Request: <source>. Files changed: <paths>. What changed: <1-3 lines>. Verification: <command + result, or not run>. Commit/branch: <hash or none>."

recall save --kind qa --project <proj> --title "qa: <question>" \
"Q: <question>. A (as of YYYY-MM-DD): <concise answer>. Sources: <urls>. Keywords: <TR/EN>."
```

## Tools

MCP: `recall_search`, `recall_context`, `recall_get`, `recall_recent`, `recall_save`, `recall_index`, `recall_stats`, `recall_clean`.
CLI: `recall save --kind <kind> --project <project> --title "<title>" "<text>"`.

Recommended save form: `recall save --kind <kind> --project <project> --title "<title>" "<text>"`

See `references/protocol.md` for the full session lifecycle protocol, retrieval playbook, setup, cleanup, and anti-patterns.
