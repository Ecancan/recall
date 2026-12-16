//! MCP JSON-RPC handler (port of recall/mcp.py). Transport-independent.

use std::io::{BufRead, Write};
use std::path::Path;

use serde_json::{json, Map, Value};

use crate::{context, hub};
use crate::store::{AddOpts, Res, SearchOpts, Store};

pub struct McpServer {
    pub store: Store,
}

/// Python int(x) for JSON values.
fn py_int(v: Option<&Value>, default: i64) -> Result<i64, String> {
    match v {
        None => Ok(default),
        Some(Value::Number(n)) => n.as_i64().or_else(|| n.as_f64().map(|f| f.trunc() as i64)).ok_or_else(|| format!("invalid int: {n}")),
        Some(Value::Bool(b)) => Ok(*b as i64),
        Some(Value::String(s)) => s.trim().parse::<i64>().map_err(|_| format!("invalid literal for int() with base 10: '{s}'")),
        Some(Value::Null) => Err("int() argument must be a string, a bytes-like object or a real number, not 'NoneType'".into()),
        Some(other) => Err(format!("int() argument must be a string or a number, not {other}")),
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}

/// `args.get(k) or None` for string-ish args.
fn opt_str(args: &Map<String, Value>, k: &str) -> Option<String> {
    match args.get(k) {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        _ => None,
    }
}

fn str_or(args: &Map<String, Value>, k: &str, default: &str) -> String {
    match args.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => default.to_string(),
        Some(v) => v.to_string(),
    }
}

fn py_str(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        None | Some(Value::Null) => "None".into(),
        Some(v) => v.to_string(),
    }
}

fn pretty(v: &Value) -> String {
    serde_json::to_string_pretty(v).unwrap_or_default()
}

fn text(t: impl Into<String>, is_error: bool) -> Value {
    let mut out = json!({"content": [{"type": "text", "text": t.into()}]});
    if is_error {
        out["isError"] = json!(true);
    }
    out
}

fn err(id: Value, code: i64, msg: impl Into<String>) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": msg.into()}})
}

pub fn tools() -> Value {
    json!([
        {"name": "recall_search",
         "description": "Search shared memory (vault notes, saved facts, turns). Returns ranked hits with snippets. Use after recall_context for browsing or variant queries, and for the novelty check before saving.",
         "inputSchema": {"type": "object", "properties": {
             "query": {"type": "string", "description": "Search query"},
             "limit": {"type": "integer", "default": 5},
             "project": {"type": "string"},
             "scope": {"type": "string", "enum": ["local", "hub", "all"], "default": "local",
                       "description": "local = your memory; hub = notes other people shared on the Recall hub; all = both"}}, "required": ["query"]}},
        {"name": "recall_context",
         "description": "Default first lookup: a compact, token-budgeted context block for a question (cheaper than recall_search, and counted in token savings). Empty when nothing relevant.",
         "inputSchema": {"type": "object", "properties": {
             "query": {"type": "string"},
             "budget": {"type": "integer", "default": 350},
             "project": {"type": "string"}}, "required": ["query"]}},
        {"name": "recall_get", "description": "Fetch one memory by id (full text).",
         "inputSchema": {"type": "object", "properties": {"id": {"type": "string"}}, "required": ["id"]}},
        {"name": "recall_recent", "description": "List most recently updated memories, newest first; age_h = hours since last update. Use it to check when Recall last received a save.",
         "inputSchema": {"type": "object", "properties": {
             "limit": {"type": "integer", "default": 5}, "project": {"type": "string"}}}},
        {"name": "recall_save", "description": "Save one durable, self-contained record to shared memory. Call it before ending a turn that changed code/config (kind=change), made a decision (decision), started a multi-step task (task) or answered a substantive question (qa). recall_search first to avoid duplicates; never include secrets. Returns the saved id: report it, and if this call fails tell the user nothing was saved.",
         "inputSchema": {"type": "object", "properties": {
             "text": {"type": "string"},
             "project": {"type": "string", "default": ""},
             "title": {"type": "string"},
             "kind": {"type": "string", "default": "note"}}, "required": ["text"]}},
        {"name": "recall_publish",
         "description": "Share one of your memories with everyone on the Recall hub. User-initiated only: never publish on your own initiative. Step 1 (no confirm) returns the redacted preview and a confirm token; nothing is shared. Show the preview to the user, and only after they approve call again with the same id and confirm.",
         "inputSchema": {"type": "object", "properties": {
             "id": {"type": "string", "description": "local memory id (from recall_search / recall_save)"},
             "space": {"type": "string", "description": "hub space, default public"},
             "title": {"type": "string", "description": "override the title"},
             "confirm": {"type": "string", "description": "token from the preview; only after the user approved it"}}, "required": ["id"]}},
        {"name": "recall_unpublish", "description": "Withdraw a note you shared on the Recall hub.",
         "inputSchema": {"type": "object", "properties": {"id": {"type": "string", "description": "hub id (hub:...)"}}, "required": ["id"]}},
        {"name": "recall_index", "description": "Index a folder of .md/.txt notes (incremental, vault).",
         "inputSchema": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}},
        {"name": "recall_stats", "description": "Usage stats: memory count, token savings, search performance.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "recall_clean",
         "description": "Clean saved-but-never-used memories (dry-run by default; execute=True to delete). File/vault docs and superseded history are never deleted.",
         "inputSchema": {"type": "object", "properties": {
             "days": {"type": "integer", "description": "Only clean docs older than this many days", "default": 90},
             "execute": {"type": "boolean", "description": "Actually delete (default false = dry-run list only)", "default": false},
             "min_uses": {"type": "integer", "description": "Also clean docs used at most this many times", "default": 0},
             "kind": {"type": "string", "description": "Limit to one kind, e.g. turn"}}}}
    ])
}

impl McpServer {
    pub fn open(home: &Path) -> Res<McpServer> {
        Ok(McpServer { store: Store::open(home)? })
    }

    /// One JSON-RPC message -> optional response (None for notifications).
    pub fn handle(&mut self, req: &Value) -> Option<Value> {
        let obj = req.as_object()?;
        let method = obj.get("method").and_then(Value::as_str).unwrap_or("");
        let id = obj.get("id").cloned().unwrap_or(Value::Null);
        let empty = Value::Object(Map::new());
        let params = match obj.get("params") {
            Some(p) if truthy(Some(p)) => p,
            _ => &empty,
        };
        let result = match method {
            "initialize" => Ok(json!({
                "protocolVersion": "2024-11-05",
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "recall", "version": env!("CARGO_PKG_VERSION")},
            })),
            "notifications/initialized" | "notifications/cancelled" => return None,
            "tools/list" => Ok(json!({"tools": tools()})),
            "tools/call" => match params.as_object() {
                None => Err("'params' must be an object".to_string()),
                Some(p) => {
                    let name = p.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                    let args = match p.get("arguments") {
                        Some(Value::Object(a)) => a.clone(),
                        Some(v) if truthy(Some(v)) => return Some(err(id, -32603, "'arguments' must be an object")),
                        _ => Map::new(),
                    };
                    self.call(&name, &args).map_err(|e| e.to_string())
                }
            },
            "ping" => Ok(json!({})),
            _ => return Some(err(id, -32601, format!("Method not found: {method}"))),
        };
        match result {
            Err(e) => Some(err(id, -32603, e)),
            Ok(_) if id.is_null() => None,
            Ok(r) => Some(json!({"jsonrpc": "2.0", "id": id, "result": r})),
        }
    }

    fn call(&mut self, name: &str, args: &Map<String, Value>) -> Res<Value> {
        let s = &mut self.store;
        Ok(match name {
            "recall_search" => {
                let project = opt_str(args, "project");
                let limit = py_int(args.get("limit"), 5)?;
                let query = str_or(args, "query", "");
                let scope = str_or(args, "scope", "local");
                if !["local", "hub", "all"].contains(&scope.as_str()) {
                    return Ok(text("scope must be local, hub or all", true));
                }
                let mut slim: Vec<Value> = Vec::new();
                if scope != "hub" {
                    let o = SearchOpts { limit, project: project.as_deref(), tool: "mcp", ..Default::default() };
                    for h in s.search(&query, &o)? {
                        let t: String = h.get("text").and_then(Value::as_str).unwrap_or("").chars().take(400).collect();
                        let mut v = json!({"id": h["id"], "title": h["title"], "score": h["score"], "text": t});
                        if scope == "all" {
                            v["source"] = json!("local");
                        }
                        slim.push(v);
                    }
                }
                if scope != "local" {
                    let hub = match hub::Hub::from_env() {
                        Ok(Some(h)) => h,
                        Ok(None) => return Ok(text(hub::NOT_CONFIGURED, true)),
                        Err(e) => return Ok(text(e.to_string(), true)),
                    };
                    match hub.search(&query, limit, project.as_deref(), None) {
                        Ok(hits) => slim.extend(hits.into_iter().map(|h| json!({
                            "id": h["id"], "title": h["title"], "score": h["score"], "text": h["snippet"],
                            "source": "hub", "author": h["author"], "space": h["space"]}))),
                        Err(e) if scope == "all" => slim.push(json!({"source": "hub", "error": e.to_string()})),
                        Err(e) => return Ok(text(e.to_string(), true)),
                    }
                }
                text(pretty(&Value::Array(slim)), false)
            }
            "recall_publish" => {
                let hub = match hub::Hub::required() {
                    Ok(h) => h,
                    Err(e) => return Ok(text(e.to_string(), true)),
                };
                let id = str_or(args, "id", "");
                let body = match hub::publish_body(s, &hub, &id, args) {
                    Ok(b) => b,
                    Err(e) => return Ok(text(e.to_string(), true)),
                };
                match hub.publish(&body) {
                    Ok(v) => text(hub::describe(&v), false),
                    Err(e) => text(e.to_string(), true),
                }
            }
            "recall_unpublish" => {
                let hub = match hub::Hub::required() {
                    Ok(h) => h,
                    Err(e) => return Ok(text(e.to_string(), true)),
                };
                match hub.unpublish(&str_or(args, "id", "")) {
                    Ok(v) => text(format!("{}: {}", v["status"].as_str().unwrap_or("revoked"), v["id"].as_str().unwrap_or("")), false),
                    Err(e) => text(e.to_string(), true),
                }
            }
            "recall_context" => {
                let project = opt_str(args, "project");
                let (t, _) = context::build(s, &str_or(args, "query", ""), py_int(args.get("budget"), 350)?, project.as_deref(), "mcp")?;
                text(if t.is_empty() { "(no relevant memory)".into() } else { t }, false)
            }
            "recall_get" => match s.get(&str_or(args, "id", ""), true)? {
                None => text("not found", true),
                Some(d) => text(
                    format!(
                        "# {} [{}/{}] {}\n{}",
                        py_str(d.get("title")),
                        py_str(d.get("kind")),
                        py_str(d.get("status")),
                        py_str(d.get("project")),
                        py_str(d.get("text"))
                    ),
                    false,
                ),
            },
            "recall_recent" => {
                let project = opt_str(args, "project");
                let rows = s.recent(project.as_deref(), py_int(args.get("limit"), 5)?)?;
                let now = crate::store::now();
                let slim: Vec<Value> = rows.iter().map(|r| {
                    let age_h = r["updated"].as_f64().map(|u| ((now - u) / 360.0).round() / 10.0);
                    json!({"id": r["id"], "title": r["title"], "kind": r["kind"], "age_h": age_h})
                }).collect();
                text(pretty(&Value::Array(slim)), false)
            }
            "recall_save" => {
                let o = AddOpts {
                    kind: Some(str_or(args, "kind", "note")),
                    project: match args.get("project") {
                        Some(Value::Null) => None,
                        _ => Some(str_or(args, "project", "")),
                    },
                    title: args.get("title").and_then(Value::as_str).map(String::from),
                    tool: Some("mcp".into()),
                    source: Some("mcp".into()),
                    ..Default::default()
                };
                let (id, state) = s.add_commit(&str_or(args, "text", ""), o)?;
                text(format!("{state}: {}", id.unwrap_or_else(|| "None".into())), false)
            }
            "recall_index" => {
                let r = s.index_dir(&str_or(args, "path", ""))?;
                text(serde_json::to_string(&r)?.replace(",\"", ", \"").replace("\":", "\": "), false)
            }
            "recall_stats" => text(pretty(&Value::Object(s.stats()?)), false),
            "recall_clean" => {
                let kinds = opt_str(args, "kind").map(|k| vec![k]);
                let min_uses = py_int(args.get("min_uses"), 0)?;
                let r = s.clean(py_int(args.get("days"), 90)?, min_uses == 0, min_uses, kinds, truthy(args.get("execute")))?;
                text(pretty(&Value::Object(r)), false)
            }
            _ => text(format!("unknown tool: {name}"), true),
        })
    }
}

/// stdio transport: newline-delimited JSON-RPC.
pub fn serve_stdio(home: &Path) -> Res<()> {
    let mut srv = McpServer::open(home)?;
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(req) = serde_json::from_str::<Value>(line) else { continue };
        if let Some(resp) = srv.handle(&req) {
            writeln!(out, "{}", serde_json::to_string(&resp)?)?;
            out.flush()?;
        }
    }
    Ok(())
}
