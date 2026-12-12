//! Rust port of tests/test_http_mcp.py (tag python-final): MCP over Streamable HTTP,
//! driven against `recall mcp --http` with a raw std TcpStream client.

mod common;
use common::*;
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

struct Server {
    child: Child,
    port: u16,
    _sb: Sandbox,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port()
}

fn serve(token: Option<&str>) -> Server {
    let sb = Sandbox::new("http");
    let port = free_port();
    let mut cmd = sb.cmd(&["mcp", "--http", "--host", "127.0.0.1", "--port", &port.to_string()]);
    if let Some(t) = token {
        let tf = sb.root.join("token");
        std::fs::write(&tf, format!("{t}\n")).unwrap();
        cmd.arg("--token-file").arg(tf);
    }
    let child = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let srv = Server { child, port, _sb: sb };
    let deadline = Instant::now() + Duration::from_secs(15);
    while Instant::now() < deadline {
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return srv;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("recall mcp --http did not start on {port}");
}

struct Resp {
    status: u16,
    head: String,
    body: Vec<u8>,
}

impl Resp {
    fn json(&self) -> Option<Value> {
        if self.body.is_empty() {
            None
        } else {
            Some(serde_json::from_slice(&self.body).unwrap_or_else(|e| panic!("{e}: {:?}", String::from_utf8_lossy(&self.body))))
        }
    }
}

fn dechunk(mut b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let i = b.windows(2).position(|w| w == b"\r\n").unwrap();
        let n = usize::from_str_radix(std::str::from_utf8(&b[..i]).unwrap().split(';').next().unwrap().trim(), 16).unwrap();
        if n == 0 {
            return out;
        }
        out.extend_from_slice(&b[i + 2..i + 2 + n]);
        b = &b[i + 4 + n..];
    }
}

fn raw(port: u16, req: &[u8]) -> Resp {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    s.write_all(req).unwrap();
    let mut data = Vec::new();
    s.read_to_end(&mut data).unwrap();
    let split = data.windows(4).position(|w| w == b"\r\n\r\n").expect("no header end");
    let head = String::from_utf8_lossy(&data[..split]).to_string();
    let mut body = data[split + 4..].to_vec();
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    if head.to_lowercase().contains("transfer-encoding: chunked") {
        body = dechunk(&body);
    }
    Resp { status, head, body }
}

fn post(port: u16, payload: &Value, auth: Option<&str>) -> Resp {
    let body = payload.to_string();
    let mut req = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\n\
         Accept: application/json, text/event-stream\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    if let Some(a) = auth {
        req.push_str(&format!("Authorization: {a}\r\n"));
    }
    req.push_str("\r\n");
    req.push_str(&body);
    raw(port, req.as_bytes())
}

fn get(port: u16, path: &str) -> Resp {
    raw(port, format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n").as_bytes())
}

#[test]
fn test_initialize_and_tools_list() {
    let srv = serve(None);
    let r = post(srv.port, &json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-03-26"}}), None);
    assert_eq!(r.status, 200);
    assert_eq!(r.json().unwrap()["result"]["serverInfo"]["name"], "recall");
    let r = post(srv.port, &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}), None);
    let body = r.json().unwrap();
    let names: Vec<_> = body["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
    for n in ["recall_save", "recall_search", "recall_context"] {
        assert!(names.iter().any(|x| x == n), "{names:?}");
    }
}

#[test]
fn test_save_then_search_roundtrip() {
    let srv = serve(None);
    let r = post(srv.port, &json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "recall_save",
        "arguments": {"text": "agent-services VM runs Recall MCP on 8767", "title": "VM recall port", "kind": "config"}}}), None);
    let body = r.json().unwrap();
    assert!(r.status == 200 && body["result"].get("content").is_some(), "{body}");
    let r = post(srv.port, &json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "recall_search", "arguments": {"query": "recall port vm"}}}), None);
    let text = r.json().unwrap()["result"]["content"][0]["text"].as_str().unwrap().to_string();
    assert!(text.contains("8767"), "{text}");
}

#[test]
fn test_batch_and_notification() {
    let srv = serve(None);
    let r = post(srv.port, &json!({"jsonrpc": "2.0", "id": 7, "method": "ping"}), None);
    assert_eq!(r.status, 200);
    assert_eq!(r.json().unwrap()["id"], 7);
    let r = post(srv.port, &json!({"jsonrpc": "2.0", "method": "notifications/initialized"}), None);
    assert_eq!(r.status, 202);
    assert!(r.json().is_none());
    let r = post(srv.port, &json!([{"jsonrpc": "2.0", "id": 1, "method": "ping"}, {"jsonrpc": "2.0", "id": 2, "method": "ping"}]), None);
    assert_eq!(r.status, 200);
    assert_eq!(r.json().unwrap().as_array().unwrap().len(), 2);
}

#[test]
fn test_health_and_get_mcp() {
    let srv = serve(None);
    let r = get(srv.port, "/health");
    assert_eq!(r.status, 200);
    assert_eq!(r.json().unwrap()["ok"], true);
    assert_eq!(get(srv.port, "/mcp").status, 405);
}

#[test]
fn test_bearer_token_required() {
    let srv = serve(Some("s3cret-token"));
    let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"});
    assert_eq!(post(srv.port, &ping, None).status, 401);
    assert_eq!(post(srv.port, &ping, Some("Bearer wrong")).status, 401);
    let r = post(srv.port, &ping, Some("Bearer s3cret-token"));
    assert_eq!(r.status, 200);
    assert_eq!(r.json().unwrap()["id"], 1);
}

#[test]
fn test_chunked_body_and_connection_close() {
    let srv = serve(None);
    let body = json!({"jsonrpc": "2.0", "id": 9, "method": "ping"}).to_string();
    let mut req = b"POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n".to_vec();
    req.extend(format!("{:x}\r\n{body}\r\n0\r\n\r\n", body.len()).into_bytes());
    let r = raw(srv.port, &req);
    assert!(r.head.lines().next().unwrap().contains("200"), "{}", r.head);
    assert!(r.head.to_lowercase().contains("connection: close"), "{}", r.head);
    assert_eq!(r.json().unwrap()["id"], 9);
}
