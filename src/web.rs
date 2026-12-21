//! Web UI server (port of recall/web.py): prebuilt dashboard in web_dist/ + read-only JSON API.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::response::Response;
use axum::Router;
use rusqlite::types::Value as SqlValue;
use serde_json::{json, Map, Value};

use crate::store::{now, query_maps, query_value, Res, SearchOpts, Store};

const DOC_COLS: &str = "id, title, source, kind, project, tags, tool, tokens, size, created, updated, uses, last_used";

type Qs = HashMap<String, Vec<String>>;

/// urllib.parse.parse_qs (blank values dropped).
fn parse_qs(q: &str) -> Qs {
    let mut out: Qs = HashMap::new();
    for pair in q.split(['&', ';']) {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let dec = |s: &str| percent_encoding::percent_decode_str(&s.replace('+', " ")).decode_utf8_lossy().into_owned();
        let v = dec(v);
        if v.is_empty() {
            continue;
        }
        out.entry(dec(k)).or_default().push(v);
    }
    out
}

fn first<'a>(qs: &'a Qs, k: &str) -> &'a str {
    qs.get(k).and_then(|v| v.first()).map(String::as_str).unwrap_or("")
}

fn qs_int(qs: &Qs, k: &str, default: i64, lo: i64, hi: i64) -> i64 {
    match qs.get(k).and_then(|v| v.first()) {
        None => default.clamp(lo, hi),
        Some(s) => s.trim().parse::<i64>().map(|n| n.clamp(lo, hi)).unwrap_or(default),
    }
}

fn pairs(st: &Store, sql: &str, args: &[SqlValue]) -> Res<Map<String, Value>> {
    let mut stmt = st.db.prepare(sql)?;
    let rows = stmt.query_map(rusqlite::params_from_iter(args.iter()), |r| {
        Ok((crate::store::value_of(r.get_ref(0)?), crate::store::value_of(r.get_ref(1)?)))
    })?;
    let mut m = Map::new();
    for row in rows {
        let (k, v) = row?;
        let key = match k {
            Value::String(s) if !s.is_empty() => s,
            Value::Null | Value::String(_) => "-".into(),
            other => other.to_string(),
        };
        m.insert(key, v);
    }
    Ok(m)
}

fn overview(st: &Store) -> Res<Value> {
    let db = &st.db;
    let now = now();
    let mut s = st.stats()?;
    db.execute("CREATE VIRTUAL TABLE IF NOT EXISTS vocab USING fts5vocab(fts, 'row')", [])?;
    let arr = |v: Vec<Map<String, Value>>| Value::Array(v.into_iter().map(Value::Object).collect());
    s.insert(
        "days".into(),
        arr(query_maps(
            db,
            "SELECT date(ts,'unixepoch','localtime') day, \
             SUM(kind='search') searches, SUM(kind='context') contexts, \
             SUM(CASE WHEN kind='context' THEN out_tokens ELSE 0 END) delivered, \
             SUM(CASE WHEN kind='context' THEN full_tokens ELSE 0 END) full_tokens \
             FROM events WHERE ts>=? GROUP BY day ORDER BY day",
            &[SqlValue::Real(now - 90.0 * 86400.0)],
        )?),
    );
    s.insert("by_project".into(), Value::Object(pairs(st, "SELECT project, COUNT(*) FROM docs WHERE status='active' GROUP BY project ORDER BY 2 DESC", &[])?));
    // by_kind keys are never blanked in Python (no `or "-"`)
    let by_kind = {
        let mut stmt = db.prepare("SELECT kind, COUNT(*) FROM docs WHERE status='active' GROUP BY kind ORDER BY 2 DESC")?;
        let rows = stmt.query_map([], |r| Ok((crate::store::value_of(r.get_ref(0)?), crate::store::value_of(r.get_ref(1)?))))?;
        let mut m = Map::new();
        for row in rows {
            let (k, v) = row?;
            m.insert(match k { Value::String(s) => s, Value::Null => "null".into(), o => o.to_string() }, v);
        }
        m
    };
    s.insert("by_kind".into(), Value::Object(by_kind));
    s.insert("events_by_tool".into(), Value::Object(pairs(st, "SELECT tool, COUNT(*) FROM events GROUP BY tool ORDER BY 2 DESC", &[])?));
    s.insert(
        "recent_queries".into(),
        arr(query_maps(db, "SELECT ts, tool, kind, q, hits, out_tokens, full_tokens, cached, ms FROM events ORDER BY ts DESC LIMIT 300", &[])?),
    );
    s.insert(
        "top_queries".into(),
        arr(query_maps(
            db,
            "SELECT q, COUNT(*) n, ROUND(AVG(hits),1) hits, MAX(ts) last, GROUP_CONCAT(DISTINCT tool) tools \
             FROM events GROUP BY q ORDER BY n DESC, last DESC LIMIT 8",
            &[],
        )?),
    );
    s.insert(
        "zero_hit".into(),
        arr(query_maps(db, "SELECT q, COUNT(*) n, MAX(ts) last FROM events WHERE hits=0 GROUP BY q ORDER BY last DESC LIMIT 8", &[])?),
    );
    s.insert(
        "recent_docs".into(),
        arr(query_maps(
            db,
            "SELECT id, title, kind, project, tool, tokens, updated FROM docs WHERE status='active' ORDER BY updated DESC LIMIT 6",
            &[],
        )?),
    );
    s.insert(
        "largest".into(),
        arr(query_maps(db, "SELECT id, title, kind, project, tokens FROM docs WHERE status='active' ORDER BY tokens DESC LIMIT 6", &[])?),
    );
    s.insert("vocab".into(), query_value(db, "SELECT COUNT(*) FROM vocab", &[])?);
    s.insert("events_total".into(), query_value(db, "SELECT COUNT(*) FROM events", &[])?);
    s.insert("first_event".into(), query_value(db, "SELECT MIN(ts) FROM events", &[])?);
    s.insert("tokens_total".into(), query_value(db, "SELECT COALESCE(SUM(tokens),0) FROM docs WHERE status='active'", &[])?);
    s.insert("last_update".into(), query_value(db, "SELECT MAX(updated) FROM docs", &[])?);
    s.insert(
        "added_7d".into(),
        query_value(db, "SELECT COUNT(*) FROM docs WHERE status='active' AND created>=?", &[SqlValue::Real(now - 7.0 * 86400.0)])?,
    );
    Ok(Value::Object(s))
}

/// Notes saved with a chat session id (source `session:<tool>:<id>`), oldest first so the UI reads like a chat.
fn sessions(st: &mut Store, qs: &Qs) -> Res<Value> {
    let limit = qs_int(qs, "limit", 2000, 1, 5000);
    let sql = format!("SELECT {DOC_COLS}, text FROM docs WHERE status='active' AND source LIKE 'session:%' ORDER BY created ASC LIMIT ?");
    Ok(Value::Array(query_maps(&st.db, &sql, &[SqlValue::Integer(limit)])?.into_iter().map(Value::Object).collect()))
}

fn docs(st: &mut Store, qs: &Qs) -> Res<Value> {
    let q = first(qs, "q").trim().to_string();
    let kind = Some(first(qs, "kind")).filter(|s| !s.is_empty()).map(String::from);
    let project = Some(first(qs, "project")).filter(|s| !s.is_empty()).map(String::from);
    let limit = qs_int(qs, "limit", 100, 1, 1000);
    if !q.is_empty() {
        let o = SearchOpts { limit: limit.min(30), project: project.as_deref(), kinds: kind.clone().map(|k| vec![k]), tool: "web", ..Default::default() };
        let hits = st.search(&q, &o)?;
        if hits.is_empty() {
            return Ok(json!([]));
        }
        let ids: Vec<SqlValue> = hits.iter().map(|h| SqlValue::Text(h["id"].as_str().unwrap_or("").into())).collect();
        let sql = format!("SELECT {DOC_COLS} FROM docs WHERE id IN ({})", vec!["?"; ids.len()].join(","));
        let meta: HashMap<String, Map<String, Value>> = query_maps(&st.db, &sql, &ids)?
            .into_iter()
            .map(|r| (r["id"].as_str().unwrap_or("").to_string(), r))
            .collect();
        let out: Vec<Value> = hits
            .iter()
            .map(|h| {
                let mut m = meta.get(h["id"].as_str().unwrap_or("")).cloned().unwrap_or_default();
                m.insert("score".into(), h["score"].clone());
                m.insert("coverage".into(), h["coverage"].clone());
                m.insert("head".into(), h["head"].clone());
                let snip: String = h["text"].as_str().unwrap_or("").chars().take(320).collect();
                m.insert("snippet".into(), json!(snip));
                Value::Object(m)
            })
            .collect();
        return Ok(Value::Array(out));
    }
    let mut sql = format!("SELECT {DOC_COLS}, substr(text,1,320) snippet FROM docs WHERE status='active'");
    let mut args = vec![];
    if let Some(k) = kind {
        sql += " AND kind=?";
        args.push(SqlValue::Text(k));
    }
    if let Some(p) = project {
        sql += " AND project=?";
        args.push(SqlValue::Text(p));
    }
    sql += " ORDER BY updated DESC LIMIT ?";
    args.push(SqlValue::Integer(limit));
    Ok(Value::Array(query_maps(&st.db, &sql, &args)?.into_iter().map(Value::Object).collect()))
}

fn doc(st: &Store, qs: &Qs) -> Res<Option<Value>> {
    // viewing in the UI is not a retrieval
    let Some(mut d) = st.get(first(qs, "id"), false)? else { return Ok(None) };
    let id = d["id"].as_str().unwrap_or("").to_string();
    let chunks = query_maps(&st.db, "SELECT n, head, length(text) chars FROM chunks WHERE doc=? ORDER BY n", &[SqlValue::Text(id)])?;
    d.insert("chunks".into(), Value::Array(chunks.into_iter().map(Value::Object).collect()));
    Ok(Some(Value::Object(d)))
}

struct Cfg {
    home: PathBuf,
    dist: Option<PathBuf>,
    store: std::sync::Mutex<Option<Store>>,
    api_slot: tokio::sync::Semaphore,
}

/// serde_json formatter matching Python's `json.dumps(obj, ensure_ascii=False)` separators (", " and ": ").
struct PyFormatter;
impl serde_json::ser::Formatter for PyFormatter {
    fn begin_array_value<W: ?Sized + std::io::Write>(&mut self, w: &mut W, first: bool) -> std::io::Result<()> {
        if first { Ok(()) } else { w.write_all(b", ") }
    }
    fn begin_object_key<W: ?Sized + std::io::Write>(&mut self, w: &mut W, first: bool) -> std::io::Result<()> {
        if first { Ok(()) } else { w.write_all(b", ") }
    }
    fn begin_object_value<W: ?Sized + std::io::Write>(&mut self, w: &mut W) -> std::io::Result<()> {
        w.write_all(b": ")
    }
}

fn py_json(v: &Value) -> Vec<u8> {
    let mut buf = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, PyFormatter);
    let _ = serde::Serialize::serialize(v, &mut ser);
    buf
}

/// Python http.server's `send_error(501)` page, byte for byte.
fn not_implemented(method: &str) -> Response {
    let body = format!(r#"<!DOCTYPE HTML PUBLIC "-//W3C//DTD HTML 4.01//EN"
        "http://www.w3.org/TR/html4/strict.dtd">
<html>
    <head>
        <meta http-equiv="Content-Type" content="text/html;charset=utf-8">
        <title>Error response</title>
    </head>
    <body>
        <h1>Error response</h1>
        <p>Error code: 501</p>
        <p>Message: Unsupported method ('{method}').</p>
        <p>Error code explanation: HTTPStatus.NOT_IMPLEMENTED - Server does not support this operation.</p>
    </body>
</html>
"#);
    Response::builder()
        .status(StatusCode::NOT_IMPLEMENTED)
        .header("Content-Type", "text/html;charset=utf-8")
        .header("Content-Length", body.len().to_string())
        .header("Connection", "close")
        .body(Body::from(body))
        .unwrap()
}

fn reply(code: StatusCode, data: Vec<u8>, ctype: &str) -> Response {
    let cache = if ctype.starts_with("application/json") { "no-store" } else { "max-age=300" };
    Response::builder()
        .status(code)
        .header("Content-Type", ctype)
        .header("Content-Length", data.len().to_string())
        .header("Cache-Control", cache)
        .body(Body::from(data))
        .unwrap()
}

fn api(st: &mut Store, path: &str, query: &str) -> Res<Option<Value>> {
    let qs = parse_qs(query);
    match path {
        "/api/overview" => Ok(Some(overview(st)?)),
        "/api/docs" => {
            st.reset_aliases();
            Ok(Some(docs(st, &qs)?))
        }
        "/api/doc" => doc(st, &qs),
        "/api/sessions" => Ok(Some(sessions(st, &qs)?)),
        _ => Ok(None),
    }
}

async fn handle(State(cfg): State<Arc<Cfg>>, req: Request) -> Response {
    if req.method() != axum::http::Method::GET {
        return not_implemented(req.method().as_str());
    }
    let path = req.uri().path().to_string();
    let query = req.uri().query().unwrap_or("").to_string();
    if matches!(path.as_str(), "/api/overview" | "/api/docs" | "/api/doc" | "/api/sessions") {
        let _slot = cfg.api_slot.acquire().await.expect("API semaphore is never closed");
        let state = cfg.clone();
        let res = tokio::task::spawn_blocking(move || -> Result<Option<Value>, String> {
            let mut store = state.store.lock().map_err(|_| "web store lock poisoned")?;
            if store.is_none() {
                *store = Some(Store::open(&state.home).map_err(|e| e.to_string())?);
            }
            api(store.as_mut().unwrap(), &path, &query).map_err(|e| e.to_string())
        }).await;
        return match res {
            Ok(Ok(out)) => {
                let code = if out.is_none() { StatusCode::NOT_FOUND } else { StatusCode::OK };
                let body = py_json(&out.unwrap_or(Value::Null));
                reply(code, body, "application/json; charset=utf-8")
            }
            Ok(Err(e)) => reply(StatusCode::INTERNAL_SERVER_ERROR, py_json(&json!({"error": e})), "application/json; charset=utf-8"),
            Err(e) => reply(StatusCode::INTERNAL_SERVER_ERROR, py_json(&json!({"error": e.to_string()})), "application/json; charset=utf-8"),
        };
    }
    let rel = percent_encoding::percent_decode_str(path.trim_start_matches('/')).decode_utf8_lossy().into_owned();
    let rel = if rel.is_empty() { "index.html".to_string() } else { rel };
    let Some(dist) = cfg.dist.as_ref() else { return embedded(&rel) };
    let dist = dist.canonicalize().unwrap_or_else(|_| dist.clone());
    let mut f = dist.join(&rel).canonicalize().unwrap_or_default();
    if !f.starts_with(&dist) || f == dist || !f.is_file() {
        // unknown paths fall back to the SPA shell
        f = dist.join("index.html");
    }
    match tokio::fs::read(&f).await {
        Ok(data) => {
            let mime = mime_guess::from_path(&f).first_raw().unwrap_or("application/octet-stream");
            reply(StatusCode::OK, data, mime)
        }
        Err(_) => reply(
            StatusCode::SERVICE_UNAVAILABLE,
            b"Recall UI is not built: run `npm ci && npm run build` in web/\n".to_vec(),
            "text/plain; charset=utf-8",
        ),
    }
}

mod assets {
    include!(concat!(env!("OUT_DIR"), "/web_assets.rs"));
}

/// True when the dashboard was compiled into this binary.
pub fn has_embedded() -> bool {
    assets::ASSETS.iter().any(|(p, _)| *p == "index.html")
}

fn embedded(rel: &str) -> Response {
    let hit = assets::ASSETS.iter().find(|(p, _)| *p == rel)
        .or_else(|| assets::ASSETS.iter().find(|(p, _)| *p == "index.html"));
    match hit {
        Some((p, data)) => {
            let mime = mime_guess::from_path(p).first_raw().unwrap_or("application/octet-stream");
            reply(StatusCode::OK, data.to_vec(), mime)
        }
        None => reply(
            StatusCode::SERVICE_UNAVAILABLE,
            b"Recall UI is not built into this binary: pass --dist <web/dist> or set RECALL_WEB_DIST\n".to_vec(),
            "text/plain; charset=utf-8",
        ),
    }
}

pub async fn serve(home: PathBuf, dist: Option<PathBuf>, host: &str, port: u16) -> std::io::Result<()> {
    let app = Router::new().fallback(handle).with_state(Arc::new(Cfg { home, dist, store: std::sync::Mutex::new(None), api_slot: tokio::sync::Semaphore::new(1) }));
    let listener = tokio::net::TcpListener::bind((host, port)).await?;
    println!("Recall UI (rust): http://{host}:{}", listener.local_addr()?.port());
    axum::serve(listener, app).with_graceful_shutdown(crate::shutdown()).await
}
