# Recall CLI/MCP behavior parity: Python vs Rust

Scope: smoke parity on identical fixture inputs. Fresh scratch dirs under $HOME/.hermes/cache/scratch/parity.$$;
live data ($HOME/.recall) never touched. No code changes to rust/ — findings are reported only.

## Fixture
29 memories saved via the Python CLI (text/project/title/tool/kind varied), then the directory was
byte-copied as the Rust fixture state so ids/timestamps are identical at command time.

## Normalization (documented per command)
- save: UUIDs replaced with `<id>` (id schemes differ between implementations).
- search --json: hit `id` stripped, hits sorted by title, compared as JSON.
- context: raw text compared (no ids/timestamps in the block).
- show: raw text compared; same id on both sides (state copied).
- recent: relative `ago` column stripped (wall-clock dependent), remaining columns compared.
- stats --json / export: wall-clock-dependent fields (`last_used`, `search_avg_ms`) stripped, then compared as sorted JSON.
- export: full `SELECT * FROM docs` dump; `id`/`created`/`updated` (insert wall-clock) and `last_used` stripped, sorted, compared as JSON.
- correct / forget: raw text compared (ids identical).

## CLI results

### save: PASS  (py rc=0, rs rc=0)

### search: PASS  (py rc=0, rs rc=0)

### context: PASS  (py rc=0, rs rc=0)

### show: PASS  (py rc=0, rs rc=0)

### recent: PASS  (py rc=0, rs rc=0)

### stats: PASS  (py rc=0, rs rc=0)

### export: PASS  (py rc=0, rs rc=0)

### correct: PASS  (py rc=0, rs rc=0)

### forget: PASS  (py rc=0, rs rc=0)

## MCP stdio results
### python (rc=0)
{"jsonrpc": "2.0", "id": 1, "result": {"protocolVersion": "2024-11-05", "capabilities": {"tools": {}}, "serverInfo": {"name": "recall", "version": "1.0.0"}}}
{"jsonrpc": "2.0", "id": 2, "result": {"tools": [{"name": "recall_search", "description": "Search shared memory (vault notes, saved facts, turns). Returns ranked hits with snippets.", "inputSchema": {"type": "object", "properties": {"query": {"type": "string", "description": "Search query"}, "limit": {"type": "integer", "default": 5}, "project": {"type": "string"}}, "required": ["query"]}}, {"name": "recall_context", "description": "Get a compact, token-budgeted context block for a question. Empty when nothing relevant.", "inputSchema": {"type": "object", "properties": {"query": {"type": "string"}, "budget": {"type": "integer", "default": 350}, "project": {"type": "string"}}, "required": ["query"]}}, {"name": "recall_get", "description": "Fetch one memory by id (full text).", "inputSchema": {"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}}, {"name": "recall_recent", "description": "List most recently updated memories.", "inputSchema": {"type": "object", "properties": {"limit": {"type": "integer", "default": 5}, "project": {"type": "string"}}}}, {"name": "recall_save", "description": "Save a durable fact/note to shared memory.", "inputSchema": {"type": "object", "properties": {"text": {"type": "string"}, "project": {"type": "string", "default": ""}, "title": {"type": "string"}, "kind": {"type": "string", "default": "note"}}, "required": ["text"]}}, {"name": "recall_index", "description": "Index a folder of .md/.txt notes (incremental, vault).", "inputSchema": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}}, {"name": "recall_stats", "description": "Usage stats: memory count, token savings, search performance.", "inputSchema": {"type": "object", "properties": {}}}, {"name": "recall_clean", "description": "Clean saved-but-never-used memories (dry-run by default; execute=True to delete). File/vault docs and superseded history are never deleted.", "inputSchema": {"type": "object", "properties": {"days": {"type": "integer", "description": "Only clean docs older than this many days", "default": 90}, "execute": {"type": "boolean", "description": "Actually delete (default false = dry-run list only)", "default": false}, "min_uses": {"type": "integer", "description": "Also clean docs used at most this many times", "default": 0}, "kind": {"type": "string", "description": "Limit to one kind, e.g. turn"}}}}]}}
{"jsonrpc": "2.0", "id": 3, "result": {"content": [{"type": "text", "text": "new: note:fb54953d844a"}]}}
{"jsonrpc": "2.0", "id": 4, "result": {"content": [{"type": "text", "text": "[\n  {\n    \"id\": \"note:fb54953d844a\",\n    \"title\": \"probe\",\n    \"score\": 6.6698,\n    \"text\": \"mcp probe fact\"\n  }\n]"}]}}

### rust (rc=0)
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05","capabilities":{"tools":{}},"serverInfo":{"name":"recall","version":"1.0.0"}}}
{"jsonrpc":"2.0","id":2,"result":{"tools":[{"name":"recall_search","description":"Search shared memory (vault notes, saved facts, turns). Returns ranked hits with snippets.","inputSchema":{"type":"object","properties":{"query":{"type":"string","description":"Search query"},"limit":{"type":"integer","default":5},"project":{"type":"string"}},"required":["query"]}},{"name":"recall_context","description":"Get a compact, token-budgeted context block for a question. Empty when nothing relevant.","inputSchema":{"type":"object","properties":{"query":{"type":"string"},"budget":{"type":"integer","default":350},"project":{"type":"string"}},"required":["query"]}},{"name":"recall_get","description":"Fetch one memory by id (full text).","inputSchema":{"type":"object","properties":{"id":{"type":"string"}},"required":["id"]}},{"name":"recall_recent","description":"List most recently updated memories.","inputSchema":{"type":"object","properties":{"limit":{"type":"integer","default":5},"project":{"type":"string"}}}},{"name":"recall_save","description":"Save a durable fact/note to shared memory.","inputSchema":{"type":"object","properties":{"text":{"type":"string"},"project":{"type":"string","default":""},"title":{"type":"string"},"kind":{"type":"string","default":"note"}},"required":["text"]}},{"name":"recall_index","description":"Index a folder of .md/.txt notes (incremental, vault).","inputSchema":{"type":"object","properties":{"path":{"type":"string"}},"required":["path"]}},{"name":"recall_stats","description":"Usage stats: memory count, token savings, search performance.","inputSchema":{"type":"object","properties":{}}},{"name":"recall_clean","description":"Clean saved-but-never-used memories (dry-run by default; execute=True to delete). File/vault docs and superseded history are never deleted.","inputSchema":{"type":"object","properties":{"days":{"type":"integer","description":"Only clean docs older than this many days","default":90},"execute":{"type":"boolean","description":"Actually delete (default false = dry-run list only)","default":false},"min_uses":{"type":"integer","description":"Also clean docs used at most this many times","default":0},"kind":{"type":"string","description":"Limit to one kind, e.g. turn"}}}}]}}
{"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"new: note:fb54953d844a"}]}}
{"jsonrpc":"2.0","id":4,"result":{"content":[{"type":"text","text":"[\n  {\n    \"id\": \"note:fb54953d844a\",\n    \"title\": \"probe\",\n    \"score\": 6.6698,\n    \"text\": \"mcp probe fact\"\n  }\n]"}]}}

### MCP findings
- MCP tools/list: tool names match (8 tools).
- initialize serverInfo: py={'name': 'recall', 'version': '1.0.0'} rs={'name': 'recall', 'version': '1.0.0'}
- recall_save: py='new: note:fb54953d844a' rs='new: note:fb54953d844a' PASS
- recall_search result text py==rs: True

### save state machine (dup/updated/empty)
- python: ['already known: note:80fd523e75ef', 'saved note:bb11bac8b636', 'nothing to save']
- rust: ['already known: note:80fd523e75ef', 'saved note:bb11bac8b636', 'nothing to save']
- state strings match: PASS

## Findings (behavioral gaps, reported, not fixed)
None recorded by harness.
