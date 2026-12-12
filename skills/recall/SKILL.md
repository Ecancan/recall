---
name: recall
description: "Recall memory bank (remote MCP: recall_search, recall_context, recall_get, recall_recent, recall_save). Do NOT auto-load this skill at session start or on every message. Default without loading: when a prior decision, earlier work, or user preference could change the answer, run one short recall_search; when a new durable decision or verified result appears, save one short note with recall_save. Load the full skill only when the task needs (1) a detailed session record: session/task/change/qa records with project and related linking, lifecycle logging, session-end sweep; (2) a handoff to another agent or session; or (3) maintenance: indexing vaults, popularity counter and recall_clean, corrections/history, fixing or deduplicating records, wiring Recall into a new client. The skill covers the two-gate rule (search before answering, check before saving), save triggers and non-triggers, how to word memories so differently phrased future queries find them, a retrieval playbook for vague questions, and anti-patterns."
---

# Recall — remember & retrieve correctly

Recall is a local SQLite + FTS5 memory bank. `file` docs come from indexed vaults/directories (Obsidian etc.); session saves are what agents write during work. **Saved text is the index**: search matches the words you wrote, not what you meant. A memory is only useful if a future, differently-worded query still finds it.

Beyond facts, Recall is the **session log**: every substantive task started, code/config change made, and question answered should land here as a structured record (`task` / `change` / `qa`), so the next session can reconstruct *why* something exists and *what changed* — not just facts. The older kinds (`note`, `decision`, `error`, `config`, `preference`) still apply; `turn` is auto-saved by tools and is not a substitute for curated records.

Tools (MCP): `recall_search`, `recall_context`, `recall_get`, `recall_recent`, `recall_save`, `recall_index`, `recall_stats`, `recall_clean`. CLI equivalents: `recall search/context/get/recent/save/index/stats/clean`. `kind` is a free-text label — use the exact spellings in this skill (`session`, `task`, `change`, `qa`, `note`, `decision`, `error`, `config`, `preference`); retrieval filters by exact kind string. Recommended save form: `recall save --kind <kind> --project <project> --title "<title>" "<text>"` (MCP `recall_save`: same `kind`/`project`/`title` fields).

## Session note taker (every session, no exceptions)

You are this session's note taker. Every session ends up in Recall, linked to what Recall already knows. Do this without being asked. It applies even to a short one-question session (then steps 1 and 4 collapse into a single save).

**1. Match — first turn, before working.** Run `recall_search` / `recall_context` with 2-4 keyword variants (TR + EN) from the user's request. Open the best hits with `recall_get`. Then pick:
- `project`: reuse the existing project name of a matching record. For a `file` hit, use the project the note is about, not its folder label (`10-Projects`). Create a new short name only if nothing matches.
- `related`: the ids of the 1-3 records that really are about this work. If none, write `none`. Never force a match.

**2. Open — right after matching.** `recall_save` with `kind="session"`, title `session: <YYYY-MM-DD HHMM> <topic> — start`:

```
Session <YYYY-MM-DD HHMM> (<agent>@<host>). Goal: <user's words>. Related: <ids + titles, or none>. Prior context: <1-2 lines of what was already known>. Keywords: <TR/EN>.
```

The `<YYYY-MM-DD HHMM> <topic>` part is the **session key**. Use it unchanged in every later title of this session.

**3. Note — during the session, at milestones.** Save a short checkpoint when something happens that a future session needs: a finding or root cause, a decision, a completed change, an error that cost time, the user correcting you or changing the goal. Save it before moving on. Title `session: <key> — <what happened>`, same `project`. Write only what is new since the last note:

```
Session <key>. <What happened, with exact paths/commands/errors>. Verified: <how, or not verified>. Related: <ids>.
```

Use `kind="change"`, `"decision"`, `"error"` or `"qa"` instead of `session` when the note is one of those (formats below), still with the session key in the text. One event = one record; do not save it twice. Do not save per message or per tool call.

**Code changes — mandatory `change` record.** Save a `change` record (format under *Session lifecycle logging*) as soon as a change set is done and checked, without being asked, when **any** of these is true:
- **Large:** the change set touches 3+ files, or roughly 50+ changed lines, or adds/removes a module, endpoint, command or dependency.
- **Critical:** it touches auth/permissions, secrets handling, data storage or schemas/migrations, deploy/service/CI config, networking/ports/proxies, billing, deletion/cleanup logic, or anything running in production or shared by other agents/users.
- **Behavior:** it changes what users or other agents see or rely on (API, CLI flags, defaults, file formats, skill/instruction text).

One record per logical change set, not per edit or tool call: several edits for the same fix = one record; a follow-up fix that changes the picture = a new record that says what it supersedes. Small edits that meet none of the rules above go into the topic's checkpoint or summary instead. A change that was not verified is still recorded, with `Verification: not run`.

**Topic switch — hand off, then classify.** A topic switch is when the user moves to a different goal before the current one is closed (different project/system, or a different problem in the same project). Signals: a new request unrelated to the current task, "şimdi şuna bakalım", "başka bir konu", "bu arada", a question about another system. A follow-up on the same goal (clarification, next step, fixing what you just did) is not a switch. When it happens, before working on the new topic:

1. **Hand off the old topic.** Save `kind="session"`, title `session: <key> — handoff: <old topic>`:

   ```
   Session <key> handoff. Topic: <old topic>. Status: done | paused | blocked. Done so far: <results>. Left off at: <exact last step, file/command/state>. Next: <what to do to resume>. Open: <pending decisions/questions>. Related: <ids of this topic's records>.
   ```

   Skip it only if the old topic already has a summary or handoff and nothing happened since. A single answered question needs no handoff — its `qa` record is enough.
2. **Classify the new topic** and record it:
   - **A question** (the user wants an answer, nothing gets changed) → no new session; answer, then save a `qa` record in the current session (session key in the text).
   - **Work on the same project or goal family** (next task in the same repo/system) → stay in the current session; save a `task` record for it and keep using the same key.
   - **A completely different topic** (other project/system, no link to the session's goal) → treat it as a new session: run step 1 (Match) for it and open a new `session ... — start` record with a new key (`<YYYY-MM-DD HHMM> <new topic>`). Put the previous key in `Related:` so both can be found. From then on use the new key; if the user returns to the old topic, go back to the old key and start from its handoff.

If you are unsure whether it is a switch or which class it is, pick the cheaper option: write the handoff (it costs one record) and keep the current key.

**4. Close — when a topic is finished (answered, or changed and verified), and again if more work follows.** Each session key gets its own summary. Title `session: <key> — summary`:

```
Session <key> summary. Goal: <...>. Done: <results>. Changed: <files/services, or nothing>. Open: <unfinished, pending decisions>. Related: <ids, including this session's records>. Keywords: <TR/EN>.
```

You may not get a warning before a session ends, so write the summary before your final report, not "later".

Rules: `recall_save` only adds records, so never re-save the whole history; add the delta. Never include secret values. Tell the user in one line what was saved. If Recall is unreachable, say so once and do not claim anything was saved.

## Two-gate rule: before you answer, before you save

**Before answering** — for anything about prior work ("before", "last time", "the excel", "that decision", "we did this before", a project/task name) **and for any substantive question that may have been answered before**, call `recall_context` or `recall_search` FIRST, before relying on memory or asking the user. Empty result is a valid answer ("nothing found"), not a reason to skip. Vague queries are normal: translate the description into likely nouns (project name, tool, artifact type) and search with 2-4 keyword variants; widen with `recall_get` when a hit looks right but the decisive detail is deeper in the note. **Cache rule:** if a `qa`/`task`/`change` hit answers the question and is still valid, answer from it (state its date) instead of re-researching; if the topic is freshness-prone (prices, versions, live state, "current…"), verify against the present, and if the answer changed, save an updated record that supersedes the old one.

**When a generalizable fact lands** — save it proactively (see triggers below); do not wait to be asked. One-line self-check before saving: *"Will I, or someone else, plausibly want this in a future session where the details are gone?"* If yes, save. If no, skip.

**Before saving, search first (novelty gate — mem0 memory-triage):** `recall_search` the same entity/project. If already known and unchanged → skip. If materially changed → save a new self-contained fact noting it supersedes the old value. Only a cosmetic rephrasing → skip. This is what prevents the store filling with 50-60% junk copies (measured in audits of default extraction). Identical text returns `dup` instead of double-storing.

Both directions: report what happened in one line ("Saved to Recall: …" / "Found in Recall: …"), never dump the whole memory text back.

## Session lifecycle logging (mandatory)

Three record types form the spine of every substantive session. Save each **near the moment it happens**, not only at session end — details blur fast, and a change record written an hour later is fiction-grade.

**1. Task record — at task start (`kind="task"`).** As soon as a new task's goal and requirements are clear (usually within the first turns), before or alongside starting implementation. Content: goal in the user's own words, requirements, constraints, affected systems/parts, and what "done" looks like. If the spec changes materially mid-task, save an updated spec noting it supersedes the previous one — do not silently edit history.

**2. Change record — immediately after each change set (`kind="change"`).** Every large, critical or behavior-changing code/config change (thresholds under *Session note taker → Code changes*) gets a record right after it is made (and ideally verified); one record per logical change set: which request it came from (quote/link the task), which files/modules/sections were affected, what actually changed (1-3 lines), how it was verified (test/command + result, or "not run"), commit/branch if any, date, project. Config edits count — env files, service definitions, automations, settings. Never include secret *values* in a change record: say "rotated the key in ~/.config/…" without the key.

**3. Q&A record — after answering (`kind="qa"`).** Every substantive answered question gets a record: the question (user's wording or a faithful normalization), the answer (concise, self-contained), as-of date, sources/links, and likely future query words in Turkish + English. This is the cache: when the user (or another agent) asks again, retrieval hits this record instead of redoing the research.

Task spec, change records, and Q&A answers are three distinct artifacts → three saves, sharing `--project` and a recognizable title prefix (`task:` / `change:` / `qa:`) so they are findable together. Within each record, keep everything in one text (one entity per memory — see below).

Turn-end self-check for every substantive turn: *started a task? changed code/config? answered a question?* — if yes and not yet recorded, save now.

## When to save (triggers)

The three lifecycle records above, plus when the session produces something that should outlive it:

- **Decisions** — a choice between alternatives was made, and why (and what was rejected). `kind="decision"`.
- **Artifacts & links** — Excel/Sheet, Figma, doc, ticket, PR, URL, file path the user shared or you produced. Put the **bare URL/path** in the text; the future query is often "the Excel link". `kind="note"` (or `decision` if it also records a choice).
- **Repeated errors** — an error string, stack fragment, or failed approach that cost time or is likely to recur. Include the **exact error text**. `kind="error"`.
- **IDs & concrete config** — task/ticket numbers, entity IDs, ports, hostnames, service names, "this lives in X". `kind="config"`. **Never the secret value** — save that it exists and where it lives, not the credential.
- **Preferences & working style** — how the user wants things done, naming, tone, location conventions. `kind="preference"`.
- **Session outcomes** — at the end of a substantive piece of work, one note summarizing what was done and the key outcomes (not the plan, the result).

## When NOT to save

- Secrets, keys, tokens, passwords (privacy redaction catches patterns, but do not rely on it — never paste credentials), even inside `task`/`change`/`qa` records.
- Transient status: "deploy is running", "file created at 14:32", one-off progress updates. (A *completed* change is not transient — that is a `change` record.)
- Content you just retrieved from Recall itself (avoid copy-loops).
- Raw tool output / log dumps — extract the durable sentence, not the dump. Q&A records get the distilled answer, not the transcript.
- Anything already in the indexed vault that is already searchable — do not duplicate `file` content as a `note`. (The vault is the source of truth for documents; notes are for session-only facts that never entered a document. A `task`/`change`/`qa` record about work is session knowledge, not vault duplication, even when it references a vault file.)

## How to write a memory so the future finds it

Each save must **stand alone** without the conversation around it:

- **Specific names, no pronouns.** "the excel" → name the sheet, the project, the link. "Decided to use X over Y for the Salon TV pairing, because …" not "We decided Y."
- **Absolute dates.** "As of 2026-12-06, …" — never "today", "yesterday", "recently". Mandatory in `qa` records (freshness) and `change` records (timeline).
- **Exact strings for errors and IDs.** Copy the error text verbatim; include ticket numbers, URLs, file paths, command names.
- **The words a future query would use.** Search is Turkish-aware stemmed FTS; include likely synonyms/abbreviations a user would type later ("excel / sheet / tablo / spreadsheet", "figma / tasarım"). A topic label ("Plant collection") is unfindable; a searchable sentence ("Shared the Salon TV Excel (https://…) on 2026-12-06 for the B65LA config") is findable.
- **Outcomes over intent.** Store what *was* decided/done, not what was requested — except `task` records, whose whole point is the request/spec.
- **One entity per memory.** Do not split one decision/work item across several saves of the same kind; combine related facts about the same thing into one note. (Store dedups identical text, and `recall_save` returns `dup` if the same text exists.) The `task`→`change`→`qa` trio is three artifacts, not one split three ways.
- **Keep the user's own wording** when it carries the searchable term; paraphrase around it, don't steamroller it.
- **Consistent `--project` naming** (repo/service name, e.g. `recall`, `salon-tv`) and title prefixes (`task:` / `change:` / `qa:`) make `recall_recent` scans and kind-filtered searches work.

Templates (fill every slot; drop a slot only if genuinely not applicable):

```
recall save --kind task --project <proj> --title "task: <short topic>" \
"Task spec (as of YYYY-MM-DD). Goal: <one line, user's words>. Requirements: <...>. Constraints: <...>. Affected parts: <systems/files/repos>. Done when: <acceptance criteria>. Keywords: <TR/EN synonyms>."
```

```
recall save --kind change --project <proj> --title "change: <short topic>" \
"Change record (YYYY-MM-DD). Request: <user ask this came from>. Files/modules changed: <paths>. What changed: <1-3 lines>. Verification: <command + result, or 'not run'>. Commit/branch: <hash or branch, or 'none'>. Keywords: <...>"
```

```
recall save --kind qa --project <proj> --title "qa: <short question>" \
"Q: <question as asked or faithfully normalized>. A (as of YYYY-MM-DD): <concise self-contained answer>. Sources: <urls>. Keywords: <TR/EN synonyms>."
```

Example save (artifact link, the user's case):

```
title: Salon TV Excel link — B65LA config
kind: note
text: "On 2026-12-06 user shared the Salon TV config Excel: https://docs.google.com/spreadsheets/d/… — contains the B65LA (webOS 26) settings we used for the TV pairing work. Keywords: excel, tablo, spreadsheet, figma değil."
```

Example save (decision):

```
title: Chose recall binary over shell wrapper for launchd unit
kind: decision
text: "As of 2026-12-06, decided the launchd/systemd unit calls the recall binary directly (~/.local/bin/recall serve) instead of a shell wrapper, because launchd TCC blocks the wrapper's cd into ~/Documents. Rejected: keeping the wrapper (silent TCC failure)."
```

## Retrieval playbook for vague questions

"Give me the Excel we shared before / summarize what we did and which decisions we made / why did we change X?" — the user often has no task number.

1. `recall_context(query)` with the descriptive nouns from the request (artifact type + project/topic words).
2. If empty or thin: `recall_search` with variant terms (synonyms, Turkish/English, abbreviations), then `recall_get` on the best hit for the full text.
3. Kind-targeted passes when the question implies one: "what was the task/spec?" → `task`; "what changed / why did we change it?" → `change` + `decision`; "what was the answer/price?" → `qa`. Use the tool's kind filter if exposed; otherwise include the kind word (`task`/`change`/`qa`) and topic words in the query — title prefixes tokenize to those words.
4. If still nothing: try `recall_recent` (recent saves, newest first) and check the relevant `kind` (`decision`/`error`/`config` are usually session saves; `file` hits are vault docs).
5. Answer from what was found, citing the doc id/title (and its date for `qa`); if nothing matches, say so plainly and offer to save the missing piece now. **Never fabricate a link, decision, or past change.**

Remember `recall_context` returns only matching sentences under a token budget — good for "what was decided?", weak for "show me the whole note". Use `recall_get` when completeness matters.

## Corrections & history

If facts change, save the new value as a new memory; Recall keeps the old one as history (do not edit in place via save without a new text — identical text returns `dup`, changed text on the same id supersedes). When a stored fact is wrong, prefer a fresh save stating the correction ("Corrected: …, supersedes earlier note") over silently overwriting. The same applies to `task` specs (scope changed), `change` records (a follow-up fix alters the picture), and `qa` records (answer changed — new as-of date, old one kept as history).

## Popularity & cleaning (uses counter)

Each memory carries a `uses` counter that measures how often it was **actually retrieved** — incremented on `recall_get` and when a memory's snippets are delivered by `recall_context`/`recall_search` hits, **never on save** (saving is not using). This is the store's value signal: the more a memory is retrieved, the more necessary it is; a memory retrieved zero times is a speculative save that didn't pay off.

- **Check**: `recall stats` shows `usage never used … · used ≥1 …` and the `top used` list. Frequently-used memories get a small ranking boost (popularity is a tiebreaker, not a substitute for match quality).
- **Clean periodically**: `recall clean` lists saved-but-never-used memories older than `--days` (default 90) — a **dry-run** unless `--execute` is passed. Vault `file` docs and superseded history are **never** deleted; fresh never-used docs are protected by the age gate. Widen with `--min-uses N` (also clean docs used ≤N times) or `--kind <kind>`.
- **First-run note**: existing stores start at `uses=0` for everything (the counter tracks retrievals from now on) — the first clean run should stay dry-run until counters have had time to accrue; don't execute against a store whose counters just started at zero.

## Setup (if Recall is not wired yet)

- **One central server, no local ones.** Every agent connects over MCP (streamable HTTP) to `https://agent-services.tail9917a4.ts.net:8443/mcp` with a bearer token from its own secret store (tailnet only). Web UI: `https://agent-services.tail9917a4.ts.net:8444`.
- On client machines never run `recall serve`, a plain `recall mcp`, `recall install` without `--remote`, or data commands of the `recall` CLI (`save`, `search`, ...): they create or use a separate local database. Where this skill shows a CLI command, call the matching MCP tool (`recall_save`, `recall_search`, ...).
- If the MCP tools are unavailable, say so. Do not fall back to a local store.
- **Skill loaded ≠ tools available ≠ tools used.** Loading this skill only gives instructions; the `recall_*` tools come from a separate MCP registration in *this* client. Check the actual tool list before claiming Recall works. When they are missing, say which layer you verified and which you did not, instead of a vague "not accessible": (1) server up and auth works (`/mcp` without token → `401`), (2) this client has the MCP registered and `Connected`, (3) the tools appear in this session's tool list, (4) a save/search round-trip succeeds, (5) the agent actually follows the note-taker rules in a real session. Each layer passing does not prove the next one.
- **Each client owns its own connection.** A proxied/worker agent does not inherit its supervisor's MCP tools: Codex-style workers get tools passed from the supervisor's request, Claude Code workers need their own user-scope MCP entry plus tool permissions. A host that cannot reach its own tailnet name should use the loopback MCP port instead.
- **Central install vs. local install:** `recall install` without `--remote` targets a local store. For agents joining the central memory use `recall install <harness|all> --remote ...` (below) or register only the remote MCP URL + this skill by hand; keep existing client config, and never echo the token.
- **One-step client setup:** `recall install all --remote https://agent-services.tail9917a4.ts.net:8443/mcp --token-file ~/.config/recall/mcp.token` wires every harness to the central server through the built-in stdio bridge (`recall mcp --remote URL --token-file FILE`). It never creates a local database and keeps the token only in its file. This is the only `recall install` form allowed on a client.
- **Check the install:** `recall --version` (Recall is a single Rust binary, v0.5.0+), then `recall doctor` — it reports health and any leftover references to the old Python version.
- **Upgrade:** `recall upgrade` (or `recall upgrade --check` to only look). It downloads the release, verifies the checksum and runs `recall migrate --apply` afterwards.
- **Legacy Python install** (doctor mentions it, or harness configs still call the old Python entry point): run `recall migrate` to see the dry-run plan, then `recall migrate --apply`. It rewrites harness configs to the binary (keeping local vs remote mode), leaves a `.recall-bak` copy of every edited file, and backs up the database before any schema change. On servers use `sudo recall migrate --system --apply`. Details: `docs/MIGRATION.md` in the Recall repo.

## Session-end sweep

Before closing a substantive session, run `recall_recent` and distill anything durable you missed into `recall_save`, then `recall_stats` to audit that the store isn't bloating. The sweep has a checklist, not just a vibe:

1. Every new task started this session has a `task` record (goal, requirements, constraints, affected parts).
2. Every large, critical or behavior-changing code/config change set made this session has a `change` record (request source, files affected, what changed, verification).
3. Every topic the user left before it was closed has a `handoff` record (status, where it stopped, next step); every topic switched to a new session has its own `start` and `summary`.
4. Every substantive question answered this session has a `qa` record (question, answer, as-of date, sources).
5. Decisions, artifact links, errors, preferences from the session are saved (existing triggers).
6. No record contains a secret value; no duplicates slipped past the novelty gate.

Fill any gap now, while the detail still exists. This mirrors Basic Memory's `memory-reflect` maintenance skill and Letta's sleep-time consolidation: curation is a deliberate pass, not an automatic spill from the live turn stream. Curated saves (`recall_save`) and the raw indexed corpus (`recall_index`) stay separate systems — `recall_index` ingests files; it does not replace curated saves.

**Store hygiene pass (periodic, not every session):** run `recall stats` and look at the usage lines — top-used memories are your proven value; never-used ones past the age threshold are clean candidates. Run `recall clean` (dry-run) to review, then `recall clean --execute` only when the candidate list looks right (and counters have had time to accrue — see the first-run note under Popularity & cleaning). Never execute a clean you haven't reviewed.

## Anti-patterns

- Saving everything ("helpful" noise buries the signal; the saved-tokens metric exists to keep delivered context lean). The lifecycle records are the exception that proves the rule: task/change/qa are structured and bounded, not per-message spill.
- Saving only when asked — by then the session detail is gone; that is the exact failure this skill exists to prevent.
- Logging changes only at session end (or never) — a `change` record reconstructed from memory an hour later gets files, scope, and verification wrong. Record at the moment of the change.
- `qa` records as transcript dumps, and `task` records as conversation restatements — spec = goal + requirements + constraints + affected parts + done criteria; answer = distilled conclusion. Keep both findable and short.
- Retrieving with the user's exact vague words only once, getting nothing, and concluding "not found" without trying variants.
- Injecting memory every turn without a query — retrieval is on-demand (context/search when the question implies prior work), not a per-message dump.
- Re-researching a question that already has a fresh `qa` record — cache first; verify only when freshness-prone or contradicted.
