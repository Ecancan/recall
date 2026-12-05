"""memory-harness CLI."""
import argparse
import json
import sys

from .harness import DEFAULT_HOME, AIHarness, CommandLineToolAdapter


def main(argv=None):
    p = argparse.ArgumentParser(prog="memory-harness", description="Shared AI memory for every tool")
    p.add_argument("--home", default=str(DEFAULT_HOME), help="Data dir (default ~/.ai-memory-harness)")
    sub = p.add_subparsers(dest="cmd")

    s = sub.add_parser("save", help="Save a memory")
    s.add_argument("text"); s.add_argument("--source", default="manual"); s.add_argument("--id")
    s = sub.add_parser("search", help="Search memory")
    s.add_argument("query"); s.add_argument("--limit", type=int, default=5)
    s.add_argument("--lang", default="auto"); s.add_argument("--json", action="store_true")
    s = sub.add_parser("context", help="Token-budgeted context block for a prompt")
    s.add_argument("query"); s.add_argument("--budget", type=int, default=400)
    s = sub.add_parser("index", help="Index a folder (e.g. Obsidian vault)"); s.add_argument("path")
    s = sub.add_parser("add-tool", help="Register a CLI tool")
    s.add_argument("name"); s.add_argument("command")
    s = sub.add_parser("run", help="Run a tool with shared memory")
    s.add_argument("tool"); s.add_argument("query")
    sub.add_parser("tools", help="List tools")
    sub.add_parser("stats", help="Stats")
    sub.add_parser("clear-cache", help="Clear cache")

    a = p.parse_args(argv)
    if not a.cmd:
        p.print_help()
        return 1
    h = AIHarness(a.home)

    if a.cmd == "save":
        print(h.save(a.text, doc_id=a.id, source=a.source))
    elif a.cmd == "search":
        res = h.search(a.query, lang=a.lang, limit=a.limit)
        if a.json:
            print(json.dumps(res, ensure_ascii=False, indent=2))
        else:
            for r in res:
                print(f"{r['score']:.2f}  [{r['id']}]  {r['content'][:160]}")
            if not res:
                print("(no results)")
    elif a.cmd == "context":
        print(h.context(a.query, a.budget))
    elif a.cmd == "index":
        print(f"indexed {h.index_dir(a.path)} files")
    elif a.cmd == "add-tool":
        h.register_tool(a.name, CommandLineToolAdapter(a.name, {"command": a.command}))
        print(f"registered {a.name}: {a.command}")
    elif a.cmd == "run":
        print(h.run_tool(a.tool, a.query))
    elif a.cmd == "tools":
        for n, t in h.tool_adapters.items():
            print(f"{n}: {t.config.get('command')}")
    elif a.cmd == "stats":
        print(json.dumps(h.get_stats(), ensure_ascii=False, indent=2))
    elif a.cmd == "clear-cache":
        h.cache.clear()
        print("cache cleared")
    return 0


if __name__ == "__main__":
    sys.exit(main())
