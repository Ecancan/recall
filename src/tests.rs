//! Store/MCP integration tests on a temp home.
use serde_json::{json, Value};

use crate::mcp::McpServer;

fn tmp() -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("recall-rs-test-{}-{}", std::process::id(), rand_suffix()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn rand_suffix() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
}

fn call(s: &mut McpServer, name: &str, args: Value) -> String {
    let r = s.handle(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":args}})).unwrap();
    r["result"]["content"][0]["text"].as_str().unwrap().to_string()
}

#[test]
fn save_search_context_get() {
    let home = tmp();
    let mut s = McpServer::open(&home).unwrap();
    let out = call(&mut s, "recall_save", json!({"text": "Routewise canlı kurulum /opt/routewise altında çalışıyor; servis adı routewise.service.", "project": "routewise"}));
    assert!(out.starts_with("new: note:"), "{out}");
    let dup = call(&mut s, "recall_save", json!({"text": "Routewise canlı kurulum /opt/routewise altında çalışıyor; servis adı routewise.service."}));
    assert!(dup.starts_with("dup: "), "{dup}");
    let hits: Value = serde_json::from_str(&call(&mut s, "recall_search", json!({"query": "routewise servisi"}))).unwrap();
    assert_eq!(hits.as_array().unwrap().len(), 1);
    // diacritic-insensitive + typo tolerant
    let hits: Value = serde_json::from_str(&call(&mut s, "recall_search", json!({"query": "kurulumu calisiyor"}))).unwrap();
    assert_eq!(hits.as_array().unwrap().len(), 1);
    let ctx = call(&mut s, "recall_context", json!({"query": "routewise servis adı"}));
    assert!(ctx.starts_with("Recall:\n- "), "{ctx}");
    let id = out.trim_start_matches("new: ").to_string();
    let got = call(&mut s, "recall_get", json!({"id": id}));
    assert!(got.contains("[note/active] routewise"), "{got}");
    let stats: Value = serde_json::from_str(&call(&mut s, "recall_stats", json!({}))).unwrap();
    assert_eq!(stats["docs"], 1);
    assert_eq!(stats["top_used"][0]["uses"], 2); // one context hit + one get
    let _ = std::fs::remove_dir_all(home);
}

#[test]
fn secrets_are_redacted_and_errors_reported() {
    let home = tmp();
    let mut s = McpServer::open(&home).unwrap();
    let out = call(&mut s, "recall_save", json!({"text": "api_key = abcdefgh1234 for the test box"}));
    let id = out.split(": ").nth(1).unwrap().to_string();
    let got = call(&mut s, "recall_get", json!({"id": id}));
    assert!(got.contains("api_key = [REDACTED]"), "{got}");
    let r = s.handle(&json!({"jsonrpc":"2.0","id":2,"method":"nope"})).unwrap();
    assert_eq!(r["error"]["code"], -32601);
    let r = s.handle(&json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"recall_search","arguments":{"query":"x","limit":"abc"}}})).unwrap();
    assert_eq!(r["error"]["code"], -32603);
    assert!(s.handle(&json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none());
    let _ = std::fs::remove_dir_all(home);
}
