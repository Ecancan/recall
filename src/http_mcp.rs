//! MCP over Streamable HTTP, stateless (port of recall/http_mcp.py).
//!   POST /mcp    -> JSON-RPC message(s), answers application/json
//!   GET  /mcp    -> 405 (no server->client SSE stream)
//!   DELETE /mcp  -> 204
//!   GET  /health -> liveness probe

use std::path::PathBuf;
use std::sync::Arc;

use axum::body::{to_bytes, Body};
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::Response;
use axum::Router;
use serde_json::{json, Value};

use crate::mcp::McpServer;

const MCP_PATH: &str = "/mcp";
const PROTOCOL_VERSION: &str = "2025-03-26";
const MAX_BODY: usize = 8 * 1024 * 1024;

struct Cfg {
    home: PathBuf,
    authorization: Option<String>,
    /// One long-lived connection; SQLite serializes writers anyway.
    srv: std::sync::Mutex<Option<McpServer>>,
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn send(code: StatusCode, payload: Option<Value>, req_headers: &HeaderMap, extra: &[(&str, &str)], head: bool) -> Response {
    let body = payload.map(|p| serde_json::to_vec(&p).unwrap_or_default()).unwrap_or_default();
    let mut b = Response::builder().status(code);
    if !body.is_empty() {
        b = b.header("Content-Type", "application/json; charset=utf-8");
    }
    b = b
        .header("Content-Length", body.len().to_string())
        .header("Connection", "close")
        .header("MCP-Protocol-Version", PROTOCOL_VERSION)
        .header("Server", "recall-mcp/1.0");
    if let Some(s) = req_headers.get("mcp-session-id") {
        b = b.header("Mcp-Session-Id", s.clone());
    }
    for (k, v) in extra {
        b = b.header(*k, HeaderValue::from_str(v).unwrap());
    }
    b.body(if head { Body::empty() } else { Body::from(body) }).unwrap()
}

fn error(code: StatusCode, msg: &str, h: &HeaderMap, extra: &[(&str, &str)]) -> Response {
    send(code, Some(json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32000, "message": msg}})), h, extra, false)
}

async fn handle(State(cfg): State<Arc<Cfg>>, req: Request) -> Response {
    let (parts, body) = req.into_parts();
    let h = parts.headers;
    let path = parts.uri.path();
    let authorized = || match &cfg.authorization {
        None => true,
        Some(t) => {
            let got = h.get("authorization").map(|v| v.as_bytes()).unwrap_or(b"");
            ct_eq(got, t.as_bytes())
        }
    };
    let unauthorized = |h: &HeaderMap| error(StatusCode::UNAUTHORIZED, "unauthorized", h, &[("WWW-Authenticate", "Bearer realm=\"recall\"")]);
    match parts.method {
        Method::GET => {
            if path == "/health" {
                return send(StatusCode::OK, Some(json!({"ok": true, "server": "recall-mcp", "protocol": PROTOCOL_VERSION})), &h, &[], false);
            }
            if path != MCP_PATH {
                return error(StatusCode::NOT_FOUND, "not found", &h, &[]);
            }
            // 405 before auth: a GET probe must not read as an auth failure, it only means "no SSE"
            error(StatusCode::METHOD_NOT_ALLOWED, "SSE stream not supported; POST JSON-RPC to /mcp", &h, &[("Allow", "POST, DELETE")])
        }
        Method::OPTIONS => send(StatusCode::NO_CONTENT, None, &h, &[("Allow", "POST, GET, DELETE, OPTIONS")], false),
        Method::DELETE => {
            if path != MCP_PATH {
                return error(StatusCode::NOT_FOUND, "not found", &h, &[]);
            }
            if !authorized() {
                return unauthorized(&h);
            }
            send(StatusCode::NO_CONTENT, None, &h, &[], false)
        }
        Method::POST => {
            if path != MCP_PATH {
                return error(StatusCode::NOT_FOUND, "not found", &h, &[]);
            }
            if !authorized() {
                return unauthorized(&h);
            }
            let raw = match to_bytes(body, MAX_BODY).await {
                Ok(b) => b,
                Err(_) => return error(StatusCode::BAD_REQUEST, "oversized body", &h, &[]),
            };
            if raw.is_empty() {
                return error(StatusCode::BAD_REQUEST, "empty body", &h, &[]);
            }
            let Ok(payload) = std::str::from_utf8(&raw).map_err(|_| ()).and_then(|s| serde_json::from_str::<Value>(s).map_err(|_| ())) else {
                return error(StatusCode::BAD_REQUEST, "invalid JSON", &h, &[]);
            };
            let is_batch = payload.is_array();
            let messages: Vec<Value> = match payload {
                Value::Array(a) => a,
                other => vec![other],
            };
            if messages.is_empty() || !messages.iter().all(Value::is_object) {
                return error(StatusCode::BAD_REQUEST, "expected JSON-RPC object or array", &h, &[]);
            }
            let cfg2 = cfg.clone();
            let res = tokio::task::spawn_blocking(move || -> Result<Vec<Value>, String> {
                let mut guard = cfg2.srv.lock().unwrap_or_else(|p| p.into_inner());
                if guard.is_none() {
                    *guard = Some(McpServer::open(&cfg2.home).map_err(|e| e.to_string())?);
                }
                let srv = guard.as_mut().unwrap();
                srv.store.reset_aliases();
                Ok(messages.iter().filter_map(|m| srv.handle(m)).collect())
            })
            .await;
            let responses = match res {
                Ok(Ok(r)) => r,
                Ok(Err(e)) => return error(StatusCode::INTERNAL_SERVER_ERROR, &format!("store error: {e}"), &h, &[]),
                Err(e) => return error(StatusCode::INTERNAL_SERVER_ERROR, &format!("internal error: {e}"), &h, &[]),
            };
            if responses.is_empty() {
                return send(StatusCode::ACCEPTED, None, &h, &[], false);
            }
            let out = if is_batch { Value::Array(responses) } else { responses.into_iter().next().unwrap() };
            send(StatusCode::OK, Some(out), &h, &[], false)
        }
        _ => {
            // BaseHTTPRequestHandler answers unknown methods with 501
            let body = format!("Unsupported method ('{}')", parts.method);
            Response::builder()
                .status(StatusCode::NOT_IMPLEMENTED)
                .header("Content-Type", "text/plain; charset=utf-8")
                .header("Connection", "close")
                .body(Body::from(body))
                .unwrap()
        }
    }
}

pub async fn serve(home: PathBuf, host: &str, port: u16, token: Option<String>) -> std::io::Result<()> {
    let auth = if token.is_some() { "bearer token required" } else { "NO AUTH (bind to loopback/tailnet only)" };
    let cfg = Arc::new(Cfg { home, authorization: token.map(|t| format!("Bearer {t}")), srv: std::sync::Mutex::new(None) });
    let app = Router::new().fallback(handle).with_state(cfg);
    let listener = tokio::net::TcpListener::bind((host, port)).await?;
    let p = listener.local_addr()?.port();
    println!("Recall MCP (streamable HTTP, rust): http://{host}:{p}{MCP_PATH}  [{auth}]");
    axum::serve(listener, app).with_graceful_shutdown(crate::shutdown()).await
}
