"""Tool integration: hooks for Claude Code / Codex / Hermes-style clients + generic CLI tool adapters."""
import hashlib
import json
import os
import shlex
import shutil
import subprocess
import sys
import time
from pathlib import Path

from . import context as ctx

MIN_PROMPT = 12          # shorter prompts ("ok", "devam") never trigger a lookup
MAX_SAVE = 6000          # chars of one saved turn
# prompts no human typed: slash commands, system/agent notifications
SYNTHETIC = ("/", "<task-notification", "<system-reminder", "<agent-message", "<command-",
             "<local-command", "Another Claude session sent a message")


# ---------------------------------------------------------------- hook handlers
def _read_stdin():
    try:
        data = sys.stdin.read()
        return json.loads(data) if data.strip() else {}
    except (ValueError, OSError):
        return {}


def hook_prompt(store, payload, tool="claude", budget=350):
    """UserPromptSubmit: inject only relevant memory. Prints nothing when nothing matches."""
    prompt = (payload.get("prompt") or payload.get("user_prompt") or "").strip()
    if len(prompt) < MIN_PROMPT or prompt.startswith(SYNTHETIC):
        return ""
    text, _ = ctx.build(store, prompt[:600], budget=budget, tool=tool, min_coverage=0.5)
    return text


def _last_turn(path):
    """Last user prompt + final assistant text from a Claude-style JSONL transcript."""
    user = assistant = ""
    try:
        for line in Path(path).read_text(errors="ignore").splitlines()[-400:]:
            try:
                e = json.loads(line)
            except ValueError:
                continue
            msg = e.get("message") or {}
            role = msg.get("role") or e.get("type")
            c = msg.get("content")
            if isinstance(c, list):
                c = " ".join(p.get("text", "") for p in c if isinstance(p, dict) and p.get("type") == "text")
            if not isinstance(c, str) or not c.strip():
                continue
            if role == "user" and not c.startswith(("<", "Caveat")) and not c.startswith(SYNTHETIC):
                user, assistant = c, ""
            elif role == "assistant":
                assistant = c
    except OSError:
        pass
    return user.strip(), assistant.strip()


def hook_stop(store, payload, tool="claude"):
    """Stop: save the finished turn once (idempotent per session+content)."""
    user, assistant = payload.get("prompt", ""), payload.get("response", "")
    if payload.get("transcript_path") and not (user and assistant):
        user, assistant = _last_turn(payload["transcript_path"])
    if len(user) < MIN_PROMPT or len(assistant) < 40:
        return "skip"
    text = f"Q: {user[:1500]}\nA: {assistant[:MAX_SAVE]}"
    key = f"{tool}:{payload.get('session_id', '')}:{hashlib.sha1(text.encode()).hexdigest()[:16]}"
    if not store.once(key):
        return "dup"
    project = Path(payload.get("cwd") or os.getcwd()).name
    _, state = store.add(text, kind="turn", source=f"{tool}-session", project=project, tool=tool,
                         title=user[:80])
    return state


def run_hook(store, tool, event, budget=350):
    """Never raises and never blocks the agent: on any error it stays silent and logs the error."""
    try:
        _run_hook(store, tool, event, budget)
    except Exception as e:  # noqa: BLE001 - a memory hook must not break the user's turn
        try:
            with open(store.home / "hook-errors.log", "a") as f:
                f.write(f"{time.strftime('%Y-%m-%d %H:%M:%S')} {tool} {event}: {e!r}\n")
        except OSError:
            pass


def _run_hook(store, tool, event, budget):
    payload = _read_stdin()
    if event == "prompt":
        out = hook_prompt(store, payload, tool, budget)
        if out:
            # Claude Code / Codex read additionalContext from this JSON shape.
            print(json.dumps({"hookSpecificOutput": {"hookEventName": "UserPromptSubmit",
                                                     "additionalContext": out}}, ensure_ascii=False))
    elif event == "stop":
        hook_stop(store, payload, tool)


# ---------------------------------------------------------------- installers
def claude_settings_path():
    return Path.home() / ".claude" / "settings.json"


def install_claude(path=None, exe=None, remove=False):
    """Add (or remove) Recall hooks in a Claude Code settings.json. Keeps a .bak, never duplicates."""
    path = Path(path) if path else claude_settings_path()
    exe = exe or shutil.which("recall") or f"{shlex.quote(sys.executable)} -m recall"
    try:
        data = json.loads(path.read_text()) if path.exists() else {}
    except ValueError:
        raise ValueError(f"{path} is not valid JSON; fix it first, nothing was changed")
    if path.exists():
        path.with_suffix(".json.recall-bak").write_text(path.read_text())
    hooks = data.setdefault("hooks", {})
    for event, arg in (("UserPromptSubmit", "prompt"), ("Stop", "stop")):
        lst = hooks.setdefault(event, [])
        lst[:] = [g for g in lst if not any("recall" in h.get("command", "") and " hook " in h.get("command", "")
                                            for h in g.get("hooks", []))]
        if not remove:
            lst.append({"hooks": [{"type": "command", "timeout": 10,
                                   "command": f"{exe} hook claude {arg}"}]})
        if not lst:
            hooks.pop(event)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False))
    return path


SNIPPET = """## Shared memory (Recall)
Before answering questions about past work, decisions, setup or people, run:
`recall context "<short question>"` and use the result. Save durable facts with
`recall save "<fact>" --project <name>`. Fix wrong memories with `recall correct <id> "<new text>"`.
"""


def install_snippet(path, remove=False):
    """Append the instruction block to AGENTS.md / CLAUDE.md style files (Codex, Hermes, OpenCode read these)."""
    path = Path(path).expanduser()
    text = path.read_text() if path.exists() else ""
    marker = "## Shared memory (Recall)"
    if marker in text:
        if not remove:
            return path, False
        text = text.split(marker)[0].rstrip() + "\n"
        path.write_text(text)
        return path, True
    if remove:
        return path, False
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text((text.rstrip() + "\n\n" if text else "") + SNIPPET)
    return path, True


# ---------------------------------------------------------------- run any CLI with memory
def run_tool(store, command, query, budget=350, save=True, tool="tool", timeout=600):
    """Run `command` with memory context injected; optionally save the answer. {prompt}/{query}/{context}."""
    text, _ = ctx.build(store, query, budget=budget, tool=tool)
    prompt = f"{text}\n\nTask: {query}" if text else query
    if any(p in command for p in ("{prompt}", "{query}", "{context}")):
        args = [a.replace("{prompt}", prompt).replace("{query}", query).replace("{context}", text)
                for a in shlex.split(command)]
        r = subprocess.run(args, capture_output=True, text=True, timeout=timeout)
    else:
        r = subprocess.run(shlex.split(command), input=prompt, capture_output=True, text=True, timeout=timeout)
    if r.returncode != 0:
        raise RuntimeError(f"{tool} exited {r.returncode}: {r.stderr.strip()[:400]}")
    out = r.stdout.strip()
    if save and out:
        store.add(f"Q: {query}\nA: {out[:MAX_SAVE]}", kind="turn", source=f"{tool}-run", tool=tool, title=query[:80])
    return out


def tools_file(store):
    return store.home / "tools.json"


def load_tools(store):
    p = tools_file(store)
    try:
        return json.loads(p.read_text()) if p.exists() else {}
    except ValueError:
        return {}


def save_tool(store, name, command):
    t = load_tools(store)
    t[name] = command
    tools_file(store).write_text(json.dumps(t, indent=2))
