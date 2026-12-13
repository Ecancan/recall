# Recall — full session lifecycle protocol

This is the detailed protocol behind the condensed SKILL.md. Load it only when you need the step-by-step session note-taker, lifecycle logging, retrieval playbook, setup, cleanup, or anti-patterns.

## Session note taker

Every substantive session ends up in Recall, linked to what Recall already knows.

**1. Match — first turn, before working.** Run recall_context first, then recall_search with 2-4 keyword variants if thin (TR + EN) from the user request. Open the best hits with recall_get. Then pick:
- project: reuse the existing project name of a matching record. For a file hit, use the project the note is about, not its folder label. Create a new short name only if nothing matches.
- related: the ids of the 1-3 records that really are about this work. If none, write none. Never force a match.

**2. Open — right after matching.** recall_save with kind=session, title session: <YYYY-MM-DD HHMM> <topic> — start:
Session <YYYY-MM-DD HHMM> (agent@host). Goal: user words. Related: ids + titles, or none. Prior context: 1-2 lines of what was already known. Keywords: TR/EN.
The YYYY-MM-DD HHMM topic part is the session key. Use it unchanged in every later title of this session.

**3. Note — during the session, at milestones.** Save a short checkpoint when something happens that a future session needs: a finding or root cause, a decision, a completed change, an error that cost time, the user correcting you or changing the goal. Save it before moving on. Title session: <key> — <what happened>, same project. Write only what is new since the last note:
Session <key>. What happened, with exact paths/commands/errors. Verified: how, or not verified. Related: ids.
Use kind=change, decision, error or qa instead of session when the note is one of those (formats below), still with the session key in the text. One event = one record; do not save it twice. Do not save per message or per tool call.

**Code changes — mandatory change record.** Save a change record as soon as a change set is done and checked, without being asked, when any of these is true:
- Large: the change set touches 3+ files, or roughly 50+ changed lines, or adds/removes a module, endpoint, command or dependency.
- Critical: it touches auth/permissions, secrets handling, data storage or schemas/migrations, deploy/service/CI config, networking/ports/proxies, billing, deletion/cleanup logic, or anything running in production or shared by other agents/users.
- Behavior: it changes what users or other agents see or rely on (API, CLI flags, defaults, file formats, skill/instruction text).

One record per logical change set, not per edit or tool call. A change that was not verified is still recorded, with Verification: not run.

**Topic switch — hand off, then classify.** When the user moves to a different goal before the current one is closed, before working on the new topic:
1. Hand off the old topic. Save kind=session, title session: <key> — handoff: <old topic> with topic, status, done so far, left off at, next step, open items, related ids.
2. Classify the new topic: a question -> qa record in current session; same project -> task record, keep current key; completely different -> new session with new key, put previous key in Related:.

**4. Close — when a topic is finished.** Each session key gets its own summary. Title session: <key> — summary:
Session <key> summary. Goal: .... Done: results. Changed: files/services, or nothing. Open: unfinished, pending decisions. Related: ids. Keywords: TR/EN.

Rules: recall_save only adds records, so never re-save the whole history; add the delta. Never include secret values. Tell the user in one line what was saved. If Recall is unreachable, say so once and do not claim anything was saved.

## Two-gate rule: before you answer, before you save

Before answering — for anything about prior work (before, last time, the excel, that decision, we did this before, a project/task name) and for any substantive question that may have been answered before, call recall_context FIRST (then recall_search for variants), before relying on memory or asking the user. Empty result is a valid answer (nothing found), not a reason to skip. Vague queries are normal: translate the description into likely nouns (project name, tool, artifact type) and search with 2-4 keyword variants; widen with recall_get when a hit looks right but the decisive detail is deeper in the note. Cache rule: if a qa/task/change hit answers the question and is still valid, answer from it (state its date) instead of re-researching; if the topic is freshness-prone (prices, versions, live state, current), verify against the present, and if the answer changed, save an updated record that supersedes the old one.

Before saving, search first (novelty gate): recall_search the same entity/project. If already known and unchanged skip. If materially changed save a new self-contained fact noting it supersedes the old value. Only a cosmetic rephrasing skip. Identical text returns dup instead of double-storing.

Both directions: report what happened in one line (Saved to Recall: / Found in Recall: ), never dump the whole memory text back.

## Session lifecycle logging (mandatory)

Three record types form the spine of every substantive session. Save each near the moment it happens, not only at session end.

1. Task record — at task start (kind=task). As soon as a new task goal and requirements are clear, before or alongside starting implementation. Content: goal in the user own words, requirements, constraints, affected systems/parts, and what done looks like. If the spec changes materially mid-task, save an updated spec noting it supersedes the previous one.
2. Change record — immediately after each change set (kind=change). Every large, critical or behavior-changing code/config change gets a record right after it is made (and ideally verified); one record per logical change set: which request it came from, which files/modules/sections were affected, what actually changed (1-3 lines), how it was verified (test/command + result, or not run), commit/branch if any, date, project. Config edits count — env files, service definitions, automations, settings. Never include secret values: say rotated the key in ~/.config/ without the key.
3. Q&A record — after answering (kind=qa). Every substantive answered question gets a record: the question (user wording or faithful normalization), the answer (concise, self-contained), as-of date, sources/links, and likely future query words in Turkish + English.

Task spec, change records, and Q&A answers are three distinct artifacts three saves, sharing project and a recognizable title prefix (task: / change: / qa:). Turn-end self-check for every substantive turn: started a task? changed code/config? answered a question? if yes and not yet recorded, save now.

## Retrieval playbook for vague questions

Give me the Excel we shared before / summarize what we did and which decisions we made / why did we change X? the user often has no task number.

1. recall_context(query) with the descriptive nouns from the request (artifact type + project/topic words).
2. If empty or thin: recall_search with variant terms (synonyms, Turkish/English, abbreviations), then recall_get on the best hit for the full text.
3. Kind-targeted passes when the question implies one: what was the task/spec? -> task; what changed / why did we change it? -> change + decision; what was the answer/price? -> qa.
4. If still nothing: try recall_recent (recent saves, newest first) and check the relevant kind.
5. Answer from what was found, citing the doc id/title (and its date for qa); if nothing matches, say so plainly and offer to save the missing piece now. Never fabricate a link, decision, or past change.

recall_context returns only matching sentences under a token budget good for what was decided?, weak for show me the whole note. Use recall_get when completeness matters.

## Corrections & history

If facts change, save the new value as a new memory; Recall keeps the old one as history (identical text returns dup, changed text on the same id supersedes). When a stored fact is wrong, prefer a fresh save stating the correction (Corrected: , supersedes earlier note) over silently overwriting. The same applies to task specs (scope changed), change records (a follow-up fix alters the picture), and qa records (answer changed new as-of date, old one kept as history).

## Popularity & cleaning (uses counter)

Each memory carries a uses counter that measures how often it was actually retrieved — incremented on recall_get and when a memory snippets are delivered by recall_context/recall_search hits, never on save. This is the store value signal: the more a memory is retrieved, the more necessary it is; a memory retrieved zero times is a speculative save that did not pay off.

- Check: recall stats shows usage never used used 1 and the top used list.
- Clean periodically: recall clean lists saved-but-never-used memories older than days (default 90) a dry-run unless execute is passed. Vault file docs and superseded history are never deleted. Widen with min-uses N or kind kind.
- First-run note: existing stores start at uses=0 for everything — the first clean run should stay dry-run until counters have had time to accrue; do not execute against a store whose counters just started at zero.
- Never execute a clean you have not reviewed.

## Setup (if Recall is not wired yet)

- One central server, no local ones. Every agent connects over MCP to `https://agent-services.tail9917a4.ts.net:8443/mcp` with a bearer token from its own token file (tailnet only). Web UI: `https://agent-services.tail9917a4.ts.net:8444`.
- One-step client setup: `recall install all --remote https://agent-services.tail9917a4.ts.net:8443/mcp --token-file ~/.config/recall/mcp.token`. It registers the stdio bridge (`recall mcp --remote URL --token-file FILE`) in Claude Code (`~/.claude.json`), Codex (`~/.codex/config.toml`), Hermes (`~/.hermes/config.yaml` `mcp_servers.recall`) and OpenCode (`~/.config/opencode/opencode.json`), installs this skill, and writes the Recall block (with the turn-end check) to `~/.claude/CLAUDE.md` and each harness's `AGENTS.md`. Restart the harness afterwards; MCP servers are read at session start.
- On client machines never run `recall serve`, a plain `recall mcp`, `recall install` without `--remote`, or the data commands of the CLI (`save`, `search`, ...): they create or use a separate local database.
- Upgrade: `recall upgrade` (or `--check`). Legacy Python install: `recall migrate`, then `recall migrate --apply`.

## Verification (after setup, or when saves look missing)

A loaded skill is not a connected Recall. Check each layer and report what you actually saw:
1. **Tools present** — `recall_context` / `recall_save` are in this session's tool list (Claude Code: `claude mcp list` shows `recall ... ✓ Connected`; deferred tools appear as `mcp__recall__*`). Missing → registration or token problem; say "Recall not connected", do not save elsewhere.
2. **Server reachable** — `recall_stats` returns counts. An auth error means a wrong/missing token file; a timeout means the tailnet or `recall-mcp` service is down.
3. **Write path** — a real save returns an id; `recall_get(id)` reads it back.
4. **Freshness** — `recall_recent(limit=5)` shows `age_h` of the newest records. Many hours of work with no new record means the turn-end check is being skipped: confirm the Recall block exists in the harness instruction file (`~/.claude/CLAUDE.md`, `~/.hermes/AGENTS.md`, `~/.codex/AGENTS.md`) and that the installed SKILL.md is the current version.
5. **Server side** (on agent-services): `systemctl is-active recall-mcp recall-web`; `curl -s -o /dev/null -w '%{http_code}' http://127.0.0.1:8765/` → 200.

## Session-end sweep

Before closing a substantive session, run recall_recent and distill anything durable you missed into recall_save, then recall_stats to audit that the store is not bloating. Checklist:
1. Every new task started this session has a task record.
2. Every large, critical or behavior-changing code/config change set made this session has a change record.
3. Every topic the user left before it was closed has a handoff record; every topic switched to a new session has its own start and summary.
4. Every substantive question answered this session has a qa record.
5. Decisions, artifact links, errors, preferences from the session are saved.
6. No record contains a secret value; no duplicates slipped past the novelty gate.

## Anti-patterns

- Saving everything (helpful noise buries the signal).
- Saving only when asked by then the session detail is gone.
- Logging changes only at session end (or never).
- qa records as transcript dumps, and task records as conversation restatements.
- Retrieving with the user exact vague words only once, getting nothing, and concluding not found without trying variants.
- Injecting memory every turn without a query retrieval is on-demand, not a per-message dump.
- Re-researching a question that already has a fresh qa record cache first; verify only when freshness-prone or contradicted.

## Templates (full form)

recall save --kind task --project proj --title task: short topic
Task spec (as of YYYY-MM-DD). Goal: one line, user words. Requirements: . Constraints: . Affected parts: systems/files/repos. Done when: acceptance criteria. Keywords: TR/EN synonyms.

recall save --kind change --project proj --title change: short topic
Change record (YYYY-MM-DD). Request: user ask this came from. Files/modules changed: paths. What changed: 1-3 lines. Verification: command + result, or not run. Commit/branch: hash or branch, or none. Keywords:

recall save --kind qa --project proj --title qa: short question
Q: question as asked or faithfully normalized. A (as of YYYY-MM-DD): concise self-contained answer. Sources: urls. Keywords: TR/EN synonyms.
