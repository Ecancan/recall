"""Core harness: shared memory + cache + pluggable tool adapters."""
import abc
import json
import os
import shlex
import subprocess
import time
from pathlib import Path

from .bm25 import UniversalBM25
from .cache import Cache, TokenOptimizer

DEFAULT_HOME = Path(os.environ.get("MEMORY_HARNESS_HOME", Path.home() / ".ai-memory-harness"))


class Plugin(abc.ABC):
    """Extra memory/search backends implement this."""
    @abc.abstractmethod
    def search(self, query: str, **kw): ...

    @abc.abstractmethod
    def save(self, content: str, metadata=None) -> str: ...


class ToolAdapter(abc.ABC):
    """Any AI tool: Claude Code, Codex, Hermes, a custom script..."""
    def __init__(self, name: str, config=None):
        self.name, self.config = name, config or {}

    @abc.abstractmethod
    def execute(self, query: str, context: str = "") -> str: ...


class CommandLineToolAdapter(ToolAdapter):
    """Runs a CLI. Supports {query}/{context}/{prompt} placeholders, else sends prompt on stdin."""
    def execute(self, query: str, context: str = "") -> str:
        cmd = self.config["command"]
        prompt = f"Context from shared memory:\n{context}\n\nTask: {query}" if context else query
        timeout = self.config.get("timeout", 600)
        if any(p in cmd for p in ("{query}", "{context}", "{prompt}")):
            args = [a.replace("{query}", query).replace("{context}", context).replace("{prompt}", prompt)
                    for a in shlex.split(cmd)]
            r = subprocess.run(args, capture_output=True, text=True, timeout=timeout)
        else:
            r = subprocess.run(shlex.split(cmd), input=prompt, capture_output=True, text=True,
                               timeout=timeout)
        if r.returncode != 0:
            raise RuntimeError(f"{self.name} failed: {r.stderr.strip()[:500]}")
        return r.stdout.strip()


class AIHarness:
    def __init__(self, home=None):
        self.home = Path(home).expanduser() if home else None
        if self.home:
            self.home.mkdir(parents=True, exist_ok=True)
            mem_db, cache_db = str(self.home / "memory.db"), str(self.home / "cache.db")
        else:
            mem_db = cache_db = ":memory:"
        self.memory_engine = UniversalBM25(mem_db)
        self.cache = Cache(cache_db)
        self.token_optimizer = TokenOptimizer()
        self.plugins = {}
        self.tool_adapters = {}
        self._load_tools()

    # ---- tool registry (persisted as JSON so every CLI call / tool sees it) ----
    @property
    def _tools_file(self):
        return self.home / "tools.json" if self.home else None

    def _load_tools(self):
        if self._tools_file and self._tools_file.exists():
            for name, cfg in json.loads(self._tools_file.read_text()).items():
                self.tool_adapters[name] = CommandLineToolAdapter(name, cfg)

    def register_tool(self, name: str, adapter: ToolAdapter):
        self.tool_adapters[name] = adapter
        if self._tools_file:
            data = {n: a.config for n, a in self.tool_adapters.items()
                    if isinstance(a, CommandLineToolAdapter)}
            self._tools_file.write_text(json.dumps(data, indent=2))

    def register_plugin(self, name: str, plugin: Plugin):
        self.plugins[name] = plugin
        self.cache.invalidate()

    # ---- memory ----
    def save(self, content: str, doc_id=None, lang="auto", source="manual") -> str:
        doc_id = doc_id or f"{source}-{int(time.time() * 1000)}"
        self.memory_engine.add_document(doc_id, content, lang, source)
        self.cache.invalidate()
        return doc_id

    def search(self, query: str, lang="auto", limit=10):
        params = {"lang": lang, "limit": limit, "plugins": sorted(self.plugins)}
        cached = self.cache.get(query, params)
        if cached is not None:
            return cached
        results = self.memory_engine.search(query, lang=lang, limit=limit)
        for p in self.plugins.values():
            results += p.search(query, lang=lang, limit=limit)
        results = sorted(results, key=lambda r: r.get("score", 0), reverse=True)[:limit]
        self.cache.set(query, results, params)
        return results

    def context(self, query: str, budget_tokens=400) -> str:
        return self.token_optimizer.build_context(self.search(query, limit=8), budget_tokens)

    def index_dir(self, path: str, exts=(".md", ".txt")) -> int:
        n = 0
        root = Path(path).expanduser()
        for f in root.rglob("*"):
            rel = f.relative_to(root).parts
            if f.suffix in exts and f.is_file() and not any(p.startswith(".") for p in rel):
                self.memory_engine.add_document(str(f), f.read_text(errors="ignore"), "auto", "file")
                n += 1
        self.cache.invalidate()
        return n

    # ---- run a tool with shared memory context, then store the answer ----
    def run_tool(self, tool_name: str, query: str, budget_tokens=400) -> str:
        adapter = self.tool_adapters.get(tool_name)
        if not adapter:
            raise ValueError(f"Tool not found: {tool_name}")
        out = adapter.execute(query, self.context(query, budget_tokens))
        self.save(f"Q: {query}\nA: {out}", source=tool_name)
        return out

    def get_stats(self):
        return {"memory_docs": len(self.memory_engine.docs), "plugins": list(self.plugins),
                "tools": list(self.tool_adapters), "cache": self.cache.stats()}
