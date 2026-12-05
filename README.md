# AI Memory Harness

Every AI tool on your machine (Claude Code, Codex, Hermes, custom scripts) shares **one local memory**.
Goal: low token cost, high speed, zero dependencies.

## Features
- **BM25 search** — local, offline, Turkish + English optimized (Turkish-aware casing, light stemmers, stopwords), Unicode-safe for other languages.
- **Shared cache** — SQLite query cache, auto-invalidated when memory changes.
- **Token optimizer** — dedup + whitespace compaction + hard token budget for injected context.
- **Tool adapters** — register any CLI as a tool; it gets memory context and its answer is saved back.
- **Plugins** — add extra search backends via the `Plugin` ABC.
- Pure Python stdlib, data in `~/.ai-memory-harness/` (override with `MEMORY_HARNESS_HOME`).

## Install
```bash
pip install -e .
```

## Usage
```bash
memory-harness index ~/ObsidianVault           # index notes
memory-harness save "Kararlar: BM25 + SQLite"   # save a memory
memory-harness search "otomasyon kurulumu"      # search
memory-harness context "n8n workflow" --budget 300   # compact block to paste into any prompt

# Plug in any AI CLI ({prompt}/{query}/{context} placeholders, or prompt via stdin)
memory-harness add-tool claude 'claude -p {prompt}'
memory-harness add-tool codex  'codex exec {prompt}'
memory-harness run claude "Dünkü konuya devam et"
memory-harness stats
```
Continue a topic in another tool: run it via `memory-harness run <tool> ...` — previous answers from any tool are in the same memory.

## Python
```python
from ai_memory_harness import AIHarness
h = AIHarness("~/.ai-memory-harness")
h.save("note", source="my-tool")
print(h.context("question", budget_tokens=300))
```

## Layout
```
src/ai_memory_harness/
  language.py   # detection, TR/EN tokenization + stemming
  bm25.py       # Okapi BM25 over SQLite
  cache.py      # query cache + token optimizer
  harness.py    # AIHarness, Plugin, ToolAdapter, CommandLineToolAdapter
  cli.py        # memory-harness CLI
```

## Test
```bash
python3 tests/test_basic.py
```
