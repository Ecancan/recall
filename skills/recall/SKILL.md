---
name: recall
description: Use when working with the Recall local memory (MCP tools recall_* or the recall CLI) — when to search before answering, when to proactively save durable facts from a session (decisions, artifact links, errors, IDs, preferences), and how to format a saved memory so vague future questions ("the Excel we shared before") still find it.
---

# Recall — remember & retrieve correctly

Recall is a local SQLite + FTS5 memory bank. `file` docs come from indexed vaults/directories (Obsidian etc.); `note`, `decision`, `error`, `config` and `preference` docs are what agents save during sessions. **Saved text is the index**: search matches the words you wrote, not what you meant. A memory is only useful if a future, differently-worded query still finds it.

Tools (MCP): `recall_search`, `recall_context`, `recall_get`, `recall_recent`, `recall_save`, `recall_index`, `recall_stats`. CLI equivalents: `recall search/context/get/recent/save/index/stats`.

## Two-gate rule: before you answer, before you save

**Before answering about prior work** — if the user's phrasing suggests something already happened ("before", "last time", "the excel", "that decision", "we did this before", a project/task name from an earlier session), call `recall_context` or `recall_search FIRST`, before relying on memory or asking the user. Empty result is a valid answer ("nothing found"), not a reason to skip. Vague queries are normal: translate the description into likely nouns (project name, tool, artifact type) and search with 2-4 keyword variants; widen with `recall_get` when a hit looks right but the decisive detail is deeper in the note.

**When a generalizable fact lands** — save it proactively (see triggers below); do not wait to be asked. One-line self-check before saving: *"Will I, or someone else, plausibly want this in a future session where the details are gone?"* If yes, save. If no, skip.

**Before saving, search first (novelty gate — mem0 memory-triage):** `recall_search` the same entity/project. If already known and unchanged → skip. If materially changed → save a new self-contained fact noting it supersedes the old value. Only a cosmetic rephrasing → skip. This is what prevents the store filling with 50-60% junk copies (measured in audits of default extraction).

Both directions: report what happened in one line ("Saved to Recall: …" / "Found in Recall: …"), never dump the whole memory text back.

## When to save (triggers)

Save when the session produces something that should outlive it:

- **Decisions** — a choice between alternatives was made, and why (and what was rejected). `kind="decision"`.
- **Artifacts & links** — Excel/Sheet, Figma, doc, ticket, PR, URL, file path the user shared or you produced. Put the **bare URL/path** in the text; the future query is often "the Excel link". `kind="note"` (or `decision` if it also records a choice).
- **Repeated errors** — an error string, stack fragment, or failed approach that cost time or is likely to recur. Include the **exact error text**. `kind="error"`.
- **IDs & concrete config** — task/ticket numbers, entity IDs, ports, hostnames, service names, "this lives in X". `kind="config"`. **Never the secret value** — save that it exists and where it lives, not the credential.
- **Preferences & working style** — how the user wants things done, naming, tone, location conventions. `kind="preference"`.
- **Session outcomes** — at the end of a substantive piece of work, one note summarizing what was done and the key outcomes (not the plan, the result).

## When NOT to save

- Secrets, keys, tokens, passwords (privacy redaction catches patterns, but do not rely on it — never paste credentials).
- Transient status: "deploy is running", "file created at 14:32", one-off progress updates.
- Content you just retrieved from Recall itself (avoid copy-loops).
- Raw tool output / log dumps — extract the durable sentence, not the dump.
- Anything already in the indexed vault that is already searchable — do not duplicate `file` content as a `note`. (The vault is the source of truth for documents; notes are for session-only facts that never entered a document.)

## How to write a memory so the future finds it

Each save must **stand alone** without the conversation around it:

- **Specific names, no pronouns.** "the excel" → name the sheet, the project, the link. "Decided to use X over Y for the Salon TV pairing, because …" not "We decided Y."
- **Absolute dates.** "As of 2026-12-06, …" — never "today", "yesterday", "recently".
- **Exact strings for errors and IDs.** Copy the error text verbatim; include ticket numbers, URLs, file paths, command names.
- **The words a future query would use.** Search is Turkish-aware stemmed FTS; include likely synonyms/abbreviations a user would type later ("excel / sheet / tablo / spreadsheet", "figma / tasarım"). A topic label ("Plant collection") is unfindable; a searchable sentence ("Shared the Salon TV Excel (https://…) on 2026-12-06 for the B65LA config") is findable.
- **Outcomes over intent.** Store what *was* decided/done, not what was requested.
- **One entity per memory.** Do not split one decision/work item across several saves; combine related facts about the same thing into one note. (Store dedups identical text, and `recall_save` returns `dup` if the same text exists.)
- **Keep the user's own wording** when it carries the searchable term; paraphrase around it, don't steamroller it.

Example save (artifact link, the user's case):

```
title: Salon TV Excel link — B65LA config
kind: note
text: "On 2026-12-06 user shared the Salon TV config Excel: https://docs.google.com/spreadsheets/d/… — contains the B65LA (webOS 26) settings we used for the TV pairing work. Keywords: excel, tablo, spreadsheet, figma değil."
```

Example save (decision):

```
title: Chose python -m over bash wrapper for launchd unit
kind: decision
text: "As of 2026-12-06, decided the launchd/systemd unit calls python -m recall directly instead of the bash wrapper, because launchd TCC blocks the wrapper's cd into ~/Documents. Rejected: keeping the wrapper (silent TCC failure)."
```

## Retrieval playbook for vague questions

"Give me the Excel we shared before / summarize what we did and which decisions we made" — the user often has no task number. 

1. `recall_context(query)` with the descriptive nouns from the request (artifact type + project/topic words). 
2. If empty or thin: `recall_search` with variant terms (synonyms, Turkish/English, abbreviations), then `recall_get` on the best hit for the full text.
3. If still nothing: try `recall_recent` (recent saves, newest first) and check the relevant `kind` (`decision`/`error`/`config` are usually session saves; `file` hits are vault docs).
4. Answer from what was found, citing the doc id/title; if nothing matches, say so plainly and offer to save the missing piece now. **Never fabricate a link or decision.**

Remember `recall_context` returns only matching sentences under a token budget — good for "what was decided?", weak for "show me the whole note". Use `recall_get` when completeness matters.

## Corrections & history

If facts change, save the new value as a new memory; Recall keeps the old one as history (do not edit in place via save without a new text — identical text returns `dup`, changed text on the same id supersedes). When a stored fact is wrong, prefer a fresh save stating the correction ("Corrected: …, supersedes earlier note") over silently overwriting.

## Setup (if Recall is not wired yet)

- MCP server: `recall mcp` (stdio). Universal installer: `recall install all` wires hooks/snippets + MCP registration into Claude/Codex/Hermes/OpenCode and installs the web UI autostart service (launchd on macOS, systemd user on Linux, auto-detected). Skip the service with `--no-service`.
- Index a vault/dir: `recall index <path>` (incremental; respects privacy front-matter). Web UI: `recall serve --port 8765`.
- If MCP tools are unavailable in a harness, fall back to the CLI (`recall save/search/context/...`) — same DB, same results.

## Session-end sweep

Before closing a substantive session, run `recall_recent` and distill anything durable you missed into `recall_save` (decisions, artifact links, errors, preferences), then `recall_stats` to audit that the store isn't bloating. This mirrors Basic Memory's `memory-reflect` maintenance skill and Letta's sleep-time consolidation: curation is a deliberate pass, not an automatic spill from the live turn stream. Curated saves (`recall_save`) and the raw indexed corpus (`recall_index`) stay separate systems — `recall_index` ingests files; it does not replace curated saves.

## Anti-patterns

- Saving everything ("helpful" noise buries the signal; the saved-tokens metric exists to keep delivered context lean).
- Saving only when asked — by then the session detail is gone; that is the exact failure this skill exists to prevent.
- Retrieving with the user's exact vague words only once, getting nothing, and concluding "not found" without trying variants.
- Injecting memory every turn without a query — retrieval is on-demand (context/search when the question implies prior work), not a per-message dump.
