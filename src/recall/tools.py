"""Tool integration: hooks for Claude Code / Codex / Hermes-style clients + generic CLI tool adapters."""
import hashlib
import json
import os
import re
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
If the harness exposes MCP tools, prefer `recall_context` / `recall_search` / `recall_save` over the CLI.

When to save proactively (do not wait to be asked): save a decision or its rationale, an artifact/link (Excel, Figma, doc, ticket, PR, file path) with the bare URL/path, a repeated error with its exact text, concrete IDs/ports/hostnames, and user preferences — each as ONE self-contained memory (specific names, no pronouns, absolute date, exact strings, outcome not request; never secrets — say where a credential lives, not its value). One-line self-check: "Will someone want this in a future session where the details are gone?" If yes, save it and tell the user in one line what you saved. Do not save transient status, raw tool dumps, content you just read from Recall, or secrets.
When to retrieve: whenever the user's words imply prior work ("before", "last time", "the excel", "that decision"), call `recall_context`/`recall_search` FIRST; try 2-4 keyword variants (synonyms, TR/EN) before concluding not found, and never fabricate a link or decision.
Full protocol: the `recall` skill (SKILL.md in this repo under skills/recall/, also installed to ~/.hermes/skills/recall/ for Hermes).

Popularity & cleaning: every real retrieval (`get` / delivered `context` hit) increments that memory's `uses` counter; saves never count as uses. Memories with many uses are the important, reused ones — `recall stats` shows top-used and never-used counts. Memories that were saved but never retrieved again are cleaned with `recall clean` (dry-run by default; `--execute` deletes, default: >90 days old AND zero uses; vault `file` docs and superseded history are never deleted). Run it periodically so the store stays valuable, not bloated.
"""


def recall_exe():
    return shutil.which("recall")


def install_skill(remove=False):
    """Install the bundled `recall` skill (SKILL.md) for every harness that reads skills.
    Source: <repo>/skills/recall/SKILL.md. Destinations (created where the harness
    already has a skills dir, or always for Hermes):
      ~/.hermes/skills/recall/, ~/.claude/skills/recall/,
      ~/.codex/skills/recall/, ~/.config/opencode/skills/recall/
    Best-effort list of (path, changed). Opencode reads AGENTS.md too; the snippet
    already carries the short routine there, so the skill dir is belt-and-braces."""
    src = Path(__file__).resolve().parents[2] / "skills" / "recall" / "SKILL.md"
    dsts = [Path.home() / ".hermes" / "skills" / "recall" / "SKILL.md",
            Path.home() / ".claude" / "skills" / "recall" / "SKILL.md",
            Path.home() / ".codex" / "skills" / "recall" / "SKILL.md",
            Path.home() / ".config" / "opencode" / "skills" / "recall" / "SKILL.md"]
    if remove:
        out = []
        for dst in dsts:
            try:
                dst.unlink()
                out.append((dst, True))
            except FileNotFoundError:
                out.append((dst, False))
        return out
    if not src.exists():
        return []
    content = src.read_text()
    out = []
    for dst in dsts:
        if dst.exists() and dst.read_text() == content:
            out.append((dst, False))
            continue
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_text(content)
        out.append((dst, True))
    return out


_HEADING_RE = re.compile(r"^#{1,2} ")


def _block_tail(rest):
    """rest begins at the marker line. Return everything after the Recall block ends:
    the next heading of level 1 or 2, or end of file. The block itself is cut out."""
    lines = rest.splitlines(keepends=True)
    offset = 0
    cut = len(rest)  # default: block runs to EOF
    for i, ln in enumerate(lines):
        if i == 0:
            offset = len(ln)  # skip the marker line itself
            continue
        if _HEADING_RE.match(ln):
            cut = offset
            break
        offset += len(ln)
    return rest[cut:]


def _join(*parts):
    cleaned = [str(p).strip("\n") for p in parts if p is not None]
    body = "\n\n".join(c for c in cleaned if c.strip())
    return (body + "\n") if body else ""


def install_snippet(path, remove=False):
    """Append the instruction block to AGENTS.md / CLAUDE.md style files (Codex, Hermes, OpenCode read these).
    If the block exists but is stale (no proactively-save line), replace it instead of skipping.
    Removal/rewrite cuts only the block (marker to the next level 1-2 heading or EOF) and keeps
    any text that follows it, so user sections below the Recall block are never lost."""
    path = Path(path).expanduser()
    text = path.read_text() if path.exists() else ""
    marker = "## Shared memory (Recall)"
    if marker in text:
        if not remove:
            if "Popularity & cleaning" in text:
                return path, False
        head, _, rest = text.partition(marker)
        tail = _block_tail(rest)
        if remove:
            new_text = _join(head, tail)
        else:
            new_text = _join(head, SNIPPET, tail)
        if path.exists():
            path.with_suffix(path.suffix + ".recall-bak").write_text(text)
        path.write_text(new_text)
        return path, True
    if remove:
        return path, False
    if path.exists():
        path.with_suffix(path.suffix + ".recall-bak").write_text(text)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text((text.rstrip() + "\n\n" if text else "") + SNIPPET)
    return path, True


def _hermes_config_path():
    return Path.home() / ".hermes" / "config.yaml"


def _read_lines(path):
    return path.read_text().splitlines() if path.exists() else []


def _write_lines(path, lines):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(lines) + "\n")


def install_mcp_hermes(remove=False):
    """Ensure a `recall` stdio MCP server entry in ~/.hermes/config.yaml mcp_servers.
    Uses the `recall` CLI on PATH; falls back to python -m recall with PYTHONPATH."""
    cfg = _hermes_config_path()
    lines = _read_lines(cfg)
    out, skipping = [], False
    for ln in lines:
        stripped = ln.strip()
        indent = len(ln) - len(ln.lstrip())
        if indent == 2 and stripped.startswith("recall:"):
            skipping = True
            continue
        if skipping and indent > 2:
            continue
        skipping = False
        out.append(ln)
    lines = out
    if not remove:
        exe = recall_exe()
        if exe:
            entry = ["  recall:", f"    command: {exe}", "    args:", "      - mcp",
                     "    enabled: true"]
        else:
            py = sys.executable
            src = str(Path(__file__).resolve().parents[1])
            entry = ["  recall:", f"    command: {py}", "    args:", "      - -m", "      - recall",
                     "      - mcp", "    env:", f"      PYTHONPATH: {src}", "    enabled: true"]
        # find mcp_servers block
        start = next((i for i, l in enumerate(lines) if l.startswith("mcp_servers:")), None)
        if start is None:
            lines += ["", "mcp_servers:"] + entry
        else:
            end = next((i for i in range(start + 1, len(lines))
                        if lines[i] and not lines[i][0].isspace() and not lines[i].startswith("#")), len(lines))
            lines[end:end] = entry
    if cfg.exists():
        cfg.with_suffix(".yaml.recall-bak").write_text(cfg.read_text())
    _write_lines(cfg, lines)
    return cfg


def install_mcp_codex(remove=False):
    cfg = Path.home() / ".codex" / "config.toml"
    lines = _read_lines(cfg)
    if remove:
        pat = "[mcp_servers.recall]"
        keep, skip = [], False
        for ln in lines:
            if ln.strip() == pat:
                skip = True
                continue
            if skip and ln.startswith("["):
                skip = False
            if not skip:
                keep.append(ln)
        lines = keep
    else:
        if any(l.strip() == "[mcp_servers.recall]" for l in lines):
            return cfg
        exe = recall_exe() or f'{sys.executable} -m recall'
        block = ["", "[mcp_servers.recall]", f'command = "{exe}"', 'args = ["mcp"]']
        if not exe.startswith('"') and " " in exe:
            parts = shlex.split(exe)
            block = ["", "[mcp_servers.recall]", f'command = "{parts[0]}"',
                     "args = [" + ", ".join(f'"{p}"' for p in parts[1:] + ["mcp"]) + "]"]
        lines += block
    if cfg.exists():
        cfg.with_suffix(".toml.recall-bak").write_text(cfg.read_text())
    _write_lines(cfg, lines)
    return cfg


def install_mcp_claude(remove=False):
    """Claude Code reads MCP servers from ~/.claude.json mcpServers (user scope).
    Also mirrors the entry into ~/.claude/settings.json for visibility; `claude mcp add`
    is NOT used (its CLI can crash), we write the JSON files directly."""
    entry = None
    exe = recall_exe()
    if exe:
        entry = {"type": "stdio", "command": exe, "args": ["mcp"], "env": {}}
    else:
        entry = {"type": "stdio", "command": sys.executable,
                 "args": ["-m", "recall", "mcp"],
                 "env": {"PYTHONPATH": str(Path(__file__).resolve().parents[1])}}

    cj = Path.home() / ".claude.json"
    try:
        data = json.loads(cj.read_text()) if cj.exists() else {}
    except ValueError:
        data = {}
    if cj.exists():
        cj.with_suffix(".json.recall-bak").write_text(cj.read_text())
    servers = data.setdefault("mcpServers", {})
    if remove:
        servers.pop("recall", None)
    else:
        servers["recall"] = entry
    cj.parent.mkdir(parents=True, exist_ok=True)
    cj.write_text(json.dumps(data, indent=2, ensure_ascii=False))

    p = Path.home() / ".claude" / "settings.json"
    try:
        sdata = json.loads(p.read_text()) if p.exists() else {}
    except ValueError:
        return cj
    if p.exists():
        p.with_suffix(".json.recall-bak").write_text(p.read_text())
    sservers = sdata.setdefault("mcpServers", {})
    entry2 = {k: v for k, v in entry.items() if k != "type"}
    if remove:
        sservers.pop("recall", None)
    else:
        sservers["recall"] = entry2
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(json.dumps(sdata, indent=2, ensure_ascii=False))
    return cj


def install_mcp_opencode(remove=False):
    p = Path.home() / ".config" / "opencode" / "opencode.json"
    try:
        data = json.loads(p.read_text()) if p.exists() else {}
    except ValueError:
        return p
    if p.exists():
        p.with_suffix(".json.recall-bak").write_text(p.read_text())
    mcp = data.setdefault("mcp", {})
    entry = {"type": "local", "command": [recall_exe() or sys.executable, "mcp"], "enabled": True}
    if not recall_exe():
        entry["command"] = [sys.executable, "-m", "recall", "mcp"]
        entry["environment"] = {"PYTHONPATH": str(Path(__file__).resolve().parents[1])}
    if remove:
        mcp.pop("recall", None)
    elif "recall" not in mcp:
        mcp["recall"] = entry
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(json.dumps(data, indent=2, ensure_ascii=False))
    return p


# ------------------------------------------------- web UI service (OS-detected autostart)
def _serve_cmd(prefer_cli=True):
    """Command that launches the Recall web UI (recall serve --port 8765).
    For launchd/systemd units we deliberately use `python -m recall` so the unit
    does not depend on a bash wrapper that cd's into the repo (launchd TCC denies
    ~/Documents access from a shell-script interpreter)."""
    if prefer_cli:
        exe = recall_exe()
        if exe:
            return [exe, "serve", "--port", "8765"]
    return [sys.executable, "-m", "recall", "serve", "--port", "8765"]


def install_service(remove=False):
    """Install the Recall web UI as an autostart service for the current OS.

    - macOS (darwin): launchd LaunchAgent (~/Library/LaunchAgents/com.ecancan.recall.plist)
    - Linux with systemd user manager: ~/.config/systemd/user/recall-serve.service
      (daemon-reload + enable --now + linger best-effort)
    Returns (ok, message). Platform detection via sys.platform; never guesses.
    """
    cmd = _serve_cmd(prefer_cli=False)
    home = Path.home()
    if sys.platform == "darwin":
        plist = home / "Library" / "LaunchAgents" / "com.ecancan.recall.plist"
        if remove:
            subprocess.run(["launchctl", "bootout", f"gui/{os.getuid()}/com.ecancan.recall"],
                           capture_output=True)
            plist.unlink(missing_ok=True)
            return True, f"removed {plist}"
        plist.parent.mkdir(parents=True, exist_ok=True)
        # PYTHONPATH must point at the parent of the `recall` package, i.e. repo/src.
        # parents[1] of tools.py is <repo>/src/recall? No: tools.py is src/recall/tools.py,
        # parents[0]=src/recall, parents[1]=src, parents[1]=repo root. Use parents[1].
        src = str(Path(__file__).resolve().parents[1])
        env = (f'<key>EnvironmentVariables</key><dict><key>PYTHONPATH</key>'
               f'<string>{src}</string></dict>')
        args = "".join(f"<string>{a}</string>" for a in cmd)
        content = f"""<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>com.ecancan.recall</string>
<key>ProgramArguments</key><array>{args}</array>
{env}
<key>WorkingDirectory</key><string>{home}</string>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key><true/>
<key>ThrottleInterval</key><integer>10</integer>
<key>StandardOutPath</key><string>{home}/.recall/serve.out.log</string>
<key>StandardErrorPath</key><string>{home}/.recall/serve.err.log</string>
</dict></plist>
"""
        plist.write_text(content)
        uid = os.getuid()
        r = subprocess.run(["launchctl", "bootstrap", f"gui/{uid}", str(plist)],
                           capture_output=True, text=True)
        if r.returncode != 0:
            return False, (f"plist written to {plist} but bootstrap failed "
                           f"({(r.stderr or r.stdout).strip()[:200]}); run manually: "
                           f"launchctl bootstrap gui/{uid} {plist}")
        return True, f"launchd service installed from {plist}"
    if sys.platform.startswith("linux"):
        unit = home / ".config" / "systemd" / "user" / "recall-serve.service"
        if remove:
            subprocess.run(["systemctl", "--user", "disable", "--now", "recall-serve.service"],
                           capture_output=True)
            unit.unlink(missing_ok=True)
            subprocess.run(["systemctl", "--user", "daemon-reload"], capture_output=True)
            return True, f"removed {unit}"
        unit.parent.mkdir(parents=True, exist_ok=True)
        exec_line = " ".join(cmd)
        src = str(Path(__file__).resolve().parents[1])
        env_line = f"\nEnvironment=PYTHONPATH={src}"
        unit.write_text(f"""[Unit]
Description=Recall web UI (127.0.0.1:8765)
After=network.target

[Service]
Type=simple
ExecStart={exec_line}{env_line}
Restart=on-failure
RestartSec=3
WorkingDirectory={home}

[Install]
WantedBy=default.target
""")
        subprocess.run(["systemctl", "--user", "daemon-reload"], capture_output=True)
        subprocess.run(["loginctl", "enable-linger", home.name], capture_output=True)
        r = subprocess.run(["systemctl", "--user", "enable", "--now", "recall-serve.service"],
                           capture_output=True, text=True)
        if r.returncode != 0:
            return False, (f"unit written to {unit} but enable failed "
                           f"({(r.stderr or '').strip()[:200]}); run: "
                           "systemctl --user enable --now recall-serve.service")
        return True, f"systemd user service installed from {unit}"
    return False, f"autostart service not supported on platform {sys.platform!r} (manual: recall serve --port 8765)"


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
