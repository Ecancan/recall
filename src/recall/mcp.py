"""MCP server for Recall: exposes shared memory to any MCP-capable harness.

Standard JSON-RPC 2.0 over stdio (newline-delimited). Tools:
  recall_search, recall_context, recall_get, recall_recent,
  recall_save, recall_index, recall_stats
"""
import json
import os
import sys
from pathlib import Path

from .store import HOME, Store
from . import context as ctx


class MCPServer:
    def __init__(self, home=None):
        self.store = Store(home or os.environ.get("RECALL_HOME", str(HOME)))

    def handle(self, req):
        if not isinstance(req, dict):
            return None
        method = req.get("method", "")
        req_id = req.get("id")
        params = req.get("params") or {}
        try:
            if method == "initialize":
                result = {
                    "protocolVersion": "2024-11-05",
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "recall", "version": "1.0.0"},
                }
            elif method in ("notifications/initialized", "notifications/cancelled"):
                return None
            elif method == "tools/list":
                result = {"tools": self._tools()}
            elif method == "tools/call":
                name = params.get("name", "")
                args = params.get("arguments") or {}
                result = self._call(name, args)
            elif method == "ping":
                result = {}
            else:
                return self._err(req_id, -32601, f"Method not found: {method}")
        except Exception as e:  # noqa: BLE001
            return self._err(req_id, -32603, str(e))
        if req_id is None:
            return None
        return {"jsonrpc": "2.0", "id": req_id, "result": result}

    def _err(self, req_id, code, msg):
        return {"jsonrpc": "2.0", "id": req_id, "error": {"code": code, "message": msg}}

    def _tools(self):
        return [
            {
                "name": "recall_search",
                "description": "Search shared memory (vault notes, saved facts, turns). Returns ranked hits with snippets.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": {"type": "string", "description": "Search query"},
                        "limit": {"type": "integer", "default": 5},
                        "project": {"type": "string"},
                    },
                    "required": ["query"],
                },
            },
            {
                "name": "recall_context",
                "description": "Get a compact, token-budgeted context block for a question. Empty when nothing relevant.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": {"type": "string"},
                        "budget": {"type": "integer", "default": 350},
                        "project": {"type": "string"},
                    },
                    "required": ["query"],
                },
            },
            {
                "name": "recall_get",
                "description": "Fetch one memory by id (full text).",
                "inputSchema": {
                    "type": "object",
                    "properties": {"id": {"type": "string"}},
                    "required": ["id"],
                },
            },
            {
                "name": "recall_recent",
                "description": "List most recently updated memories.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "limit": {"type": "integer", "default": 5},
                        "project": {"type": "string"},
                    },
                },
            },
            {
                "name": "recall_save",
                "description": "Save a durable fact/note to shared memory.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "text": {"type": "string"},
                        "project": {"type": "string", "default": ""},
                        "title": {"type": "string"},
                        "kind": {"type": "string", "default": "note"},
                    },
                    "required": ["text"],
                },
            },
            {
                "name": "recall_index",
                "description": "Index a folder of .md/.txt notes (incremental, vault).",
                "inputSchema": {
                    "type": "object",
                    "properties": {"path": {"type": "string"}},
                    "required": ["path"],
                },
            },
            {
                "name": "recall_stats",
                "description": "Usage stats: memory count, token savings, search performance.",
                "inputSchema": {"type": "object", "properties": {}},
            },
            {
                "name": "recall_clean",
                "description": "Clean saved-but-never-used memories (dry-run by default; execute=True to delete). File/vault docs and superseded history are never deleted.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "days": {"type": "integer", "description": "Only clean docs older than this many days", "default": 90},
                        "execute": {"type": "boolean", "description": "Actually delete (default false = dry-run list only)", "default": False},
                        "min_uses": {"type": "integer", "description": "Also clean docs used at most this many times", "default": 0},
                        "kind": {"type": "string", "description": "Limit to one kind, e.g. turn"},
                    },
                },
            },
        ]

    def _call(self, name, args):
        s = self.store
        if name == "recall_search":
            hits = s.search(args.get("query", ""), limit=int(args.get("limit", 5)),
                            project=args.get("project") or None, tool="mcp")
            slim = [{"id": h["id"], "title": h["title"], "score": h["score"],
                     "text": h["text"][:400]} for h in hits]
            return self._text(json.dumps(slim, ensure_ascii=False, indent=2))
        if name == "recall_context":
            text, _ = ctx.build(s, args.get("query", ""), budget=int(args.get("budget", 350)),
                                project=args.get("project") or None, tool="mcp")
            return self._text(text or "(no relevant memory)")
        if name == "recall_get":
            d = s.get(args.get("id", ""))
            if not d:
                return self._text("not found", is_error=True)
            return self._text(f"# {d['title']} [{d['kind']}/{d['status']}] {d.get('project','')}\n{d['text']}")
        if name == "recall_recent":
            rows = s.recent(project=args.get("project") or None, limit=int(args.get("limit", 5)))
            slim = [{"id": r["id"], "title": r["title"], "kind": r["kind"]} for r in rows]
            return self._text(json.dumps(slim, ensure_ascii=False, indent=2))
        if name == "recall_save":
            _id, state = s.add(args.get("text", ""), kind=args.get("kind", "note"),
                               project=args.get("project", ""), title=args.get("title"),
                               tool="mcp", source="mcp")
            return self._text(f"{state}: {_id}")
        if name == "recall_index":
            r = s.index_dir(args.get("path", ""))
            return self._text(json.dumps(r, ensure_ascii=False))
        if name == "recall_stats":
            return self._text(json.dumps(s.stats(), ensure_ascii=False, indent=2))
        if name == "recall_clean":
            kinds = [args["kind"]] if args.get("kind") else None
            r = s.clean(days=int(args.get("days", 90)),
                        never_used=int(args.get("min_uses", 0)) == 0 and not ("min_uses" in args and int(args["min_uses"]) > 0),
                        min_uses=int(args.get("min_uses", 0)),
                        kinds=kinds,
                        execute=bool(args.get("execute", False)))
            return self._text(json.dumps(r, ensure_ascii=False, indent=2))
        return {"content": [{"type": "text", "text": f"unknown tool: {name}"}], "isError": True}

    @staticmethod
    def _text(txt, is_error=False):  # type: ignore[no-untyped-def]
        out: dict = {"content": [{"type": "text", "text": txt}]}
        if is_error:
            out["isError"] = True
        return out


def serve_mcp(home=None):
    srv = MCPServer(home)
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except ValueError:
            continue
        resp = srv.handle(req)
        if resp is not None:
            sys.stdout.write(json.dumps(resp, ensure_ascii=False) + "\n")
            sys.stdout.flush()
    srv.store.close()
