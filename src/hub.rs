//! Client for recall-hub (hub/): share selected notes with other Recall users.
//!
//! Configured by env: RECALL_HUB_URL (e.g. https://hub.example:8445), and
//! RECALL_HUB_TOKEN or RECALL_HUB_TOKEN_FILE. RECALL_HUB_CLIENT overrides the
//! origin client id (default "recall@<hostname>").
//!
//! Publishing is always two calls: without `confirm` the hub returns a
//! redacted preview and a confirm token; only a second call with that token
//! stores the note. Text is redacted locally before it leaves the machine.

use crate::privacy::redact;
use crate::store::{Res, Store};
use serde_json::{json, Map, Value};
use std::time::Duration;

pub struct Hub {
    url: String,
    token: String,
    pub client: String,
    agent: ureq::Agent,
}

pub const NOT_CONFIGURED: &str =
    "Recall hub is not configured: set RECALL_HUB_URL and RECALL_HUB_TOKEN (or RECALL_HUB_TOKEN_FILE)";

fn hostname() -> String {
    std::fs::read_to_string("/etc/hostname")
        .ok()
        .map(|h| h.trim().to_string())
        .filter(|h| !h.is_empty())
        .or_else(|| std::env::var("HOSTNAME").ok())
        .or_else(|| std::env::var("COMPUTERNAME").ok())
        .unwrap_or_else(|| "local".into())
}

impl Hub {
    pub fn from_env() -> Res<Option<Hub>> {
        let url = std::env::var("RECALL_HUB_URL").unwrap_or_default();
        if url.trim().is_empty() {
            return Ok(None);
        }
        let token = match std::env::var("RECALL_HUB_TOKEN") {
            Ok(t) if !t.trim().is_empty() => t,
            _ => match std::env::var("RECALL_HUB_TOKEN_FILE") {
                Ok(f) if !f.is_empty() => std::fs::read_to_string(&f).map_err(|e| format!("RECALL_HUB_TOKEN_FILE {f}: {e}"))?,
                _ => return Err(NOT_CONFIGURED.into()),
            },
        };
        let client = std::env::var("RECALL_HUB_CLIENT").ok().filter(|c| !c.is_empty()).unwrap_or_else(|| format!("recall@{}", hostname()));
        // Never follow redirects with a bearer token attached.
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .into();
        Ok(Some(Hub { url: url.trim().trim_end_matches('/').to_string(), token: token.trim().to_string(), client, agent }))
    }

    pub fn required() -> Res<Hub> {
        Hub::from_env()?.ok_or_else(|| NOT_CONFIGURED.into())
    }

    fn finish(resp: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Res<Value> {
        let mut resp = resp.map_err(|e| format!("recall hub unreachable: {e}"))?;
        let status = resp.status().as_u16();
        let body = resp.body_mut().read_to_string().unwrap_or_default();
        let v: Value = serde_json::from_str(&body).unwrap_or_else(|_| json!({"error": body.trim()}));
        if !(200..300).contains(&status) {
            let msg = v["error"].as_str().unwrap_or("request failed");
            return Err(format!("recall hub {status}: {msg}").into());
        }
        Ok(v)
    }

    fn get(&self, path: &str, query: &[(&str, String)]) -> Res<Value> {
        let mut req = self.agent.get(format!("{}{path}", self.url)).header("Authorization", format!("Bearer {}", self.token));
        for (k, v) in query {
            if !v.is_empty() {
                req = req.query(*k, v);
            }
        }
        Self::finish(req.call())
    }

    pub fn publish(&self, body: &Value) -> Res<Value> {
        let req = self
            .agent
            .post(format!("{}/api/v1/notes", self.url))
            .header("Authorization", format!("Bearer {}", self.token))
            .header("Content-Type", "application/json");
        Self::finish(req.send(serde_json::to_vec(body)?.as_slice()))
    }

    pub fn unpublish(&self, id: &str) -> Res<Value> {
        let id = percent_encoding::utf8_percent_encode(id, percent_encoding::NON_ALPHANUMERIC).to_string();
        let req = self.agent.delete(format!("{}/api/v1/notes/{id}", self.url)).header("Authorization", format!("Bearer {}", self.token));
        Self::finish(req.call())
    }

    pub fn search(&self, query: &str, limit: i64, project: Option<&str>, space: Option<&str>) -> Res<Vec<Value>> {
        let v = self.get(
            "/api/v1/search",
            &[("q", query.into()), ("limit", limit.to_string()), ("project", project.unwrap_or("").into()), ("space", space.unwrap_or("").into())],
        )?;
        Ok(v["hits"].as_array().cloned().unwrap_or_default())
    }
}

/// Build the publish request for a local memory; text is redacted here first.
pub fn publish_body(s: &Store, hub: &Hub, id: &str, args: &Map<String, Value>) -> Res<Value> {
    let doc = s.get(id, false)?.ok_or_else(|| format!("no local memory with id {id}"))?;
    let text = doc.get("text").and_then(Value::as_str).unwrap_or("");
    let (body, _) = redact(text);
    let str_arg = |k: &str| args.get(k).and_then(Value::as_str).filter(|v| !v.is_empty());
    let title = str_arg("title").map(String::from).unwrap_or_else(|| doc.get("title").and_then(Value::as_str).unwrap_or("").to_string());
    let tags: Vec<String> = doc
        .get("tags")
        .and_then(Value::as_str)
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(String::from)
        .collect();
    let mut out = json!({
        "origin_client": hub.client,
        "origin_id": id,
        "title": redact(&title).0,
        "body": body,
        "kind": doc.get("kind").and_then(Value::as_str).unwrap_or("note"),
        "project": doc.get("project").and_then(Value::as_str).unwrap_or(""),
        "tags": tags,
    });
    if let Some(sp) = str_arg("space") {
        out["space"] = json!(sp);
    }
    if let Some(c) = str_arg("confirm") {
        out["confirm"] = json!(c);
    }
    Ok(out)
}

/// Human/agent-readable result of a publish call.
pub fn describe(v: &Value) -> String {
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    if s("status") == "preview" {
        format!(
            "PREVIEW ONLY: nothing has been shared yet.\n\
             hub id: {} | space: {} | title: {} | secrets redacted: {} | chunks: {}\n\
             --- text that will be shared ---\n{}\n--- end ---\n\
             Show this preview to the user. Only if they approve, call recall_publish again with the same id and confirm=\"{}\" (valid 10 minutes).",
            s("id"), s("space"), s("title"), v["redactions"], v["chunks"], s("preview"), s("confirm")
        )
    } else {
        format!("{}: {} v{} in space {} (secrets redacted: {})", s("status"), s("id"), v["version"], s("space"), v["redactions"])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describe_preview_and_stored() {
        let p = describe(&json!({"status": "preview", "id": "hub:1", "space": "public", "title": "t", "redactions": 1, "chunks": 1, "preview": "body", "confirm": "tok"}));
        assert!(p.starts_with("PREVIEW ONLY") && p.contains("confirm=\"tok\"") && p.contains("body"));
        let d = describe(&json!({"status": "new", "id": "hub:1", "version": 1, "space": "public", "redactions": 0}));
        assert_eq!(d, "new: hub:1 v1 in space public (secrets redacted: 0)");
    }
}
