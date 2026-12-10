"""recall CLI: short commands, short output."""
import argparse
import json
import os
import sys
import time

from . import __version__, context as ctx, tools
from .store import HOME, Store


def _ago(ts):
    d = max(0, time.time() - ts)  # clamp future timestamps (clock skew)
    return f"{int(d // 86400)}d" if d >= 86400 else f"{int(d // 3600)}h" if d >= 3600 else f"{int(d // 60)}m"


def build_parser():
    p = argparse.ArgumentParser(prog="recall", description="Shared local memory for every AI tool.")
    p.add_argument("--home", default=str(HOME), help="data dir (env RECALL_HOME, default ~/.recall)")
    # help reformats long descriptions with line breaks; avoid the artifact
    p.formatter_class = lambda prog: argparse.RawTextHelpFormatter(prog, width=200)
    p.add_argument("-V", "--version", action="version", version=f"recall {__version__}")
    sub = p.add_subparsers(dest="cmd")

    def cmd(name, help, *args):
        s = sub.add_parser(name, help=help)
        for a, kw in args:
            s.add_argument(a, **kw)
        return s

    cmd("save", "save a fact/note", ("text", {}), ("--project", {"default": ""}), ("--title", {}),
        ("--tool", {"default": ""}), ("--kind", {"default": "note"}))
    cmd("search", "search memory (ranked, 1 line per hit)", ("query", {}), ("-n", {"type": int, "default": 5}),
        ("--project", {}), ("--strict", {"action": "store_true"}), ("--json", {"action": "store_true"}))
    cmd("context", "compact block to paste into a prompt", ("query", {}), ("--budget", {"type": int, "default": 350}),
        ("--project", {}), ("--tool", {"default": "cli"}))
    cmd("show", "print one memory", ("id", {}))
    cmd("recent", "latest memories", ("-n", {"type": int, "default": 8}), ("--project", {}))
    cmd("index", "index a notes folder (incremental)", ("path", {}), ("--no-prune", {"action": "store_true"}))
    cmd("correct", "replace a wrong memory (old is kept as history)", ("id", {}), ("text", {}))
    cmd("forget", "delete a memory", ("id", {}))
    cmd("add-tool", "register any CLI as a tool; use {prompt}", ("name", {}), ("command", {}))
    cmd("run", "run a registered tool with memory", ("tool", {}), ("query", {}), ("--budget", {"type": int, "default": 350}),
        ("--no-save", {"action": "store_true"}))
    cmd("tools", "list registered tools")
    cmd("hook", "hook entry for agents (reads JSON on stdin)", ("tool", {}), ("event", {"choices": ["prompt", "stop"]}))
    cmd("install", "wire Recall into an agent (hook/snippet + MCP server)", ("target", {"choices": ["claude", "codex", "hermes", "opencode", "all", "service"]}),
            ("--remove", {"action": "store_true"}), ("--no-service", {"action": "store_true", "help": "with 'all': skip the web UI autostart service"}))
    cmd("stats", "usage, speed and token savings", ("--json", {"action": "store_true"}))
    cmd("doctor", "check health, find duplicates and stale notes", ("--fix", {"action": "store_true"}))
    cmd("clean", "delete saved-but-never-used memories (dry-run by default)",
        ("--days", {"type": int, "default": 90, "help": "only clean docs older than this many days"}),
        ("--never-used", {"action": "store_true", "help": "only docs with zero retrieval uses (default)"}),
        ("--min-uses", {"type": int, "default": 0, "help": "also clean docs used at most this many times; requires --execute"}),
        ("--kind", {"action": "append", "help": "limit to a kind (repeatable), e.g. --kind turn"}),
        ("--execute", {"action": "store_true", "help": "actually delete (without this flag it is a dry-run)"}),
        ("--json", {"action": "store_true"}))
    cmd("export", "dump all memories as JSON", ("--out", {}))
    cmd("serve", "tiny local web UI", ("--port", {"type": int, "default": 8765}))
    cmd("mcp", "run as MCP server (stdio; --http for streamable HTTP over TCP)",
        ("--http", {"action": "store_true", "help": "serve Streamable HTTP instead of stdio"}),
        ("--host", {"default": "127.0.0.1", "help": "bind address for --http (loopback or tailnet IP)"}),
        ("--port", {"type": int, "default": 8767, "help": "port for --http"}),
        ("--token-file", {"default": "", "help": "file with a bearer token required from HTTP clients"}),
        ("--remote", {"default": "", "help": "stdio shim: forward MCP to this remote HTTP URL"}))
    return p


def main(argv=None):
    a = build_parser().parse_args(argv)
    if not a.cmd:
        build_parser().print_help()
        return 0
    s = Store(a.home)
    try:
        return run(a, s)
    finally:
        s.close()


def run(a, s):
    c = a.cmd
    if c == "save":
        id, state = s.add(a.text, kind=a.kind, project=a.project, title=a.title, tool=a.tool, source="cli")
        print({"new": f"saved {id}", "dup": f"already known: {id}", "updated": f"updated {id}",
               "same": f"unchanged {id}", "empty": "nothing to save"}[state])
    elif c == "search":
        hits = s.search(a.query, limit=a.n, project=a.project, strict=a.strict, tool="cli")
        if a.json:
            print(json.dumps(hits, ensure_ascii=False, indent=2))
        for h in ([] if a.json else hits):
            print(f"{h['score']:6.2f}  {h['title'][:40]:40}  {h['text'][:90].replace(chr(10), ' ')}")
            print(f"        {h['id']}")
        if not hits and not a.json:
            print("no match")
    elif c == "context":
        text, _ = ctx.build(s, a.query, budget=a.budget, project=a.project, tool=a.tool)
        print(text)
    elif c == "show":
        d = s.get(a.id)
        if not d:
            print("not found"); return 1
        print(f"# {d['title']}  [{d['kind']}/{d['status']}] {d['project']}\n{d['text']}")
    elif c == "recent":
        for d in s.recent(a.project, a.n):
            print(f"{_ago(d['updated']):>4}  {d['kind']:5}  {d['title'][:50]:50}  {d['id']}")
    elif c == "index":
        r = s.index_dir(a.path, prune=not a.no_prune)
        print("  ".join(f"{k}={v}" for k, v in r.items() if v))
    elif c == "correct":
        nid = s.correct(a.id, a.text)
        print(f"corrected -> {nid}" if nid else "not found")
    elif c == "forget":
        print("forgotten" if s.forget(a.id) else "not found")
    elif c == "add-tool":
        tools.save_tool(s, a.name, a.command)
        print(f"tool {a.name} ready")
    elif c == "run":
        cmdline = tools.load_tools(s).get(a.tool)
        if not cmdline:
            print(f"unknown tool {a.tool}; see: recall tools"); return 1
        try:
            print(tools.run_tool(s, cmdline, a.query, a.budget, save=not a.no_save, tool=a.tool))
        except (RuntimeError, OSError, ValueError) as e:
            print(f"error: {e}"); return 1
    elif c == "tools":
        for n, v in tools.load_tools(s).items():
            print(f"{n}: {v}")
    elif c == "hook":
        tools.run_hook(s, a.tool, a.event)
    elif c == "install":
        if a.target == "service":
            return install_service_only(a)
        return install(a)
    elif c == "stats":
        st = s.stats()
        if a.json:
            print(json.dumps(st, indent=2))
        else:
            print(f"memories {st['docs']} ({st['chunks']} chunks, {st['db_mb']} MB)  history {st['retired']}")
            print("by kind   " + "  ".join(f"{k}={v}" for k, v in st["by_kind"].items()))
            print("by tool   " + "  ".join(f"{k}={v}" for k, v in st["by_tool"].items()))
            print(f"search    {st['searches']} runs, {st['search_cache_hits']} cached, avg {st['search_avg_ms']} ms")
            print(f"tokens    delivered {st['tokens_delivered']} vs {st['tokens_if_full_notes']} if whole notes "
                  f"-> saved {st['tokens_saved']} ({st['saved_percent']}%)")
            print(f"usage     never used {st['never_used']} · used ≥1 {st['used_once_plus']}")
            if st.get("top_used"):
                print("top used  " + ", ".join(
                    f"{t['title'][:30] or t['id']} ({t['uses']}×)" for t in st["top_used"][:5]))
    elif c == "doctor":
        return doctor(s, a.fix)
    elif c == "clean":
        never = a.never_used or a.min_uses == 0
        r = s.clean(days=a.days, never_used=never, min_uses=a.min_uses,
                    kinds=a.kind or None, execute=a.execute)
        if a.json:
            print(json.dumps(r, ensure_ascii=False, indent=2))
        else:
            for row in r["rows"][:20]:
                verb = "del" if a.execute else "would delete"
                print(f"{verb}  {row['kind']:10} uses={row['uses']}  "
                      f"{(row['title'] or '')[:60]}  {row['id']}")
            if r["deleted"]:
                print(f"cleaned {r['deleted']} doc(s) (>{a.days}d old, "
                      f"{'never used' if never else f'uses<={a.min_uses}'})")
            elif r["candidates"]:
                print(f"dry-run: {r['candidates']} candidate(s) — add --execute to delete")
            else:
                print("nothing to clean")
    elif c == "export":
        data = [dict(r) for r in s.db.execute("SELECT * FROM docs")]
        out = json.dumps(data, ensure_ascii=False, indent=1)
        if a.out:
            with open(a.out, "w") as f:
                f.write(out)
            print(f"exported {len(data)} -> {a.out}")
        else:
            print(out)
    elif c == "serve":
        from .web import serve
        serve(s.home, a.port)
    elif c == "mcp":
        token = None
        tf = a.token_file or os.environ.get("RECALL_MCP_TOKEN_FILE", "")
        if tf:
            with open(os.path.expanduser(tf), encoding="utf-8") as fh:
                token = fh.read().strip() or None
        if getattr(a, "remote", ""):
            from .http_mcp import serve_stdio_bridge
            serve_stdio_bridge(a.remote, token)
        elif getattr(a, "http", False):
            from .http_mcp import serve_mcp_http
            serve_mcp_http(s.home, a.host, a.port, token)
        else:
            from .mcp import serve_mcp
            serve_mcp(s.home)
    return 0


def install(a):
    from pathlib import Path
    t = a.target
    if t == "all":
        for name in ("claude", "codex", "hermes", "opencode"):
            install_one(name, a.remove)
        if not a.remove:
            for sp, schanged in tools.install_skill():
                print(f"recall skill -> {sp} ({'installed' if schanged else 'already up to date'})")
        if not a.no_service:
            ok, msg = tools.install_service(remove=a.remove)
            print(f"web ui service: {msg}")
        print("all targets done")
        return 0
    return install_one(t, a.remove)


def install_service_only(a):
    ok, msg = tools.install_service(remove=a.remove)
    print(msg)
    return 0 if ok else 1


def install_one(t, remove=False):
    if t == "claude":
        try:
            p = tools.install_claude(remove=remove)
        except ValueError as e:
            print(f"error: {e}"); return 1
        print(f"{'removed from' if remove else 'hooks added to'} {p}")
        if not remove:
            mp = tools.install_mcp_claude()
            print(f"mcp server registered in {mp} (also mirrored to ~/.claude/settings.json)")
        return 0
    files = {"codex": "~/.codex/AGENTS.md", "hermes": "~/.hermes/AGENTS.md",
             "opencode": "~/.config/opencode/AGENTS.md"}
    p, changed = tools.install_snippet(files[t], remove)
    print(f"{p}: {'updated' if changed else 'already up to date'}")
    if not remove:
        fn = {"codex": tools.install_mcp_codex, "hermes": tools.install_mcp_hermes,
              "opencode": tools.install_mcp_opencode}[t]
        print(f"mcp server registered in {fn()}")
        if t == "hermes":
            for sp, schanged in tools.install_skill():
                print(f"recall skill -> {sp} ({'installed' if schanged else 'already up to date'})")
    else:
        fn = {"codex": tools.install_mcp_codex, "hermes": tools.install_mcp_hermes,
              "opencode": tools.install_mcp_opencode}[t]
        print(f"mcp server removed from {fn(remove=True)}")
    return 0


def doctor(s, fix):
    st = s.stats()
    print(f"ok  {st['docs']} memories, {st['db_mb']} MB")
    probs = 0
    dups = s.db.execute("SELECT hash, COUNT(*) n FROM docs WHERE status='active' GROUP BY hash HAVING n>1").fetchall()
    for d in dups:
        probs += 1
        ids = [r[0] for r in s.db.execute("SELECT id FROM docs WHERE hash=? ORDER BY updated DESC", (d["hash"],))]
        print(f"dup  {len(ids)}x  keep {ids[0]}")
        if fix:
            for i in ids[1:]:
                s.forget(i)
    import os
    gone = [r["id"] for r in s.db.execute("SELECT id, source FROM docs WHERE kind='file'") if not os.path.exists(r["source"])]
    for i in gone:
        probs += 1
        print(f"gone {i}")
        if fix:
            s.forget(i)
    empty = s.db.execute("SELECT COUNT(*) FROM docs WHERE id NOT IN (SELECT doc FROM chunks)").fetchone()[0]
    if empty:
        probs += 1
        print(f"warn {empty} memories without chunks")
    if fix:
        print(f"pruned {s.prune()} old log rows")
    print("clean" if not probs else f"{probs} issue(s)" + ("" if fix else "  (run: recall doctor --fix)"))
    return 0


if __name__ == "__main__":
    sys.exit(main())
