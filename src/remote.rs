use serde_json::{json, Value};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::time::Duration;

pub fn serve_stdio_bridge(
    remote: &str,
    token: Option<&str>,
) -> crate::store::Res<()> {
    bridge(remote, token, io::stdin().lock(), io::stdout().lock())?;
    Ok(())
}

fn bridge(
    remote: &str,
    token: Option<&str>,
    input: impl BufRead,
    output: impl Write,
) -> io::Result<()> {
    bridge_with_timeout(remote, token, input, output, Duration::from_secs(120))
}

/// Same as [`bridge`] with a per-request timeout (hooks use a short one so a down server never stalls a turn).
pub(crate) fn bridge_with_timeout(
    remote: &str,
    token: Option<&str>,
    input: impl BufRead,
    mut output: impl Write,
    timeout: Duration,
) -> io::Result<()> {
    // Do not forward bearer credentials or replay requests through redirects.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .build()
        .into();
    let mut session = None::<String>;
    let mut version = None::<String>;

    for line in input.lines() {
        let line = line?;
        let Ok(request @ Value::Object(_)) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let id = request
            .get("id")
            .filter(|_| request.get("method").is_some());
        let initializing = request["method"] == "initialize";
        if initializing {
            session = None;
            version = None;
        }
        let mut post = agent
            .post(remote)
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream");
        if let Some(token) = token.filter(|token| !token.is_empty()) {
            post = post.header("Authorization", format!("Bearer {token}"));
        }
        if let Some(session) = &session {
            post = post.header("Mcp-Session-Id", session.as_str());
        }
        if let Some(version) = &version {
            post = post.header("MCP-Protocol-Version", version.as_str());
        }

        let failure = match post.send(line.trim().as_bytes()) {
            Err(_) => "remote MCP unreachable".to_owned(),
            Ok(response) => {
                let status = response.status();
                if status.as_u16() == 202 || status.as_u16() == 204 {
                    continue;
                }
                if initializing && status.is_success() {
                    session = response
                        .headers()
                        .get("Mcp-Session-Id")
                        .and_then(|header| header.to_str().ok())
                        .map(str::to_owned);
                }
                let media_type = response
                    .headers()
                    .get("Content-Type")
                    .and_then(|header| header.to_str().ok())
                    .unwrap_or("")
                    .split(';')
                    .next()
                    .unwrap_or("")
                    .trim();
                let sse = media_type.eq_ignore_ascii_case("text/event-stream");
                let reader = response.into_body().into_reader();
                let mut forward = |message: Value| {
                    let matched =
                        id.is_some() && message.get("id") == id && message.get("method").is_none();
                    if initializing && matched {
                        version = message["result"]["protocolVersion"]
                            .as_str()
                            .map(str::to_owned);
                    }
                    write_message(&mut output, &message)?;
                    Ok(matched)
                };
                if sse && status.is_success() && id.is_some() {
                    if forward_sse(BufReader::new(reader), &mut forward)? {
                        continue;
                    }
                } else if !sse {
                    let message =
                        serde_json::from_reader::<_, Value>(reader.take(16 * 1024 * 1024));
                    if let Ok(message) = message {
                        if message["jsonrpc"] == "2.0"
                            && (status.is_success()
                                || (id.is_some()
                                    && message.get("id") == id
                                    && message["error"].is_object()))
                        {
                            forward(message)?;
                            continue;
                        }
                    }
                }
                if status.is_success() {
                    "remote MCP returned no valid response".to_owned()
                } else {
                    format!("remote MCP returned HTTP {}", status.as_u16())
                }
            }
        };
        if let Some(id) = id {
            write_message(
                &mut output,
                &json!({"jsonrpc":"2.0", "id":id,
                "error":{"code":-32000, "message":failure}}),
            )?;
        }
    }
    Ok(())
}

fn write_message(output: &mut impl Write, message: &Value) -> io::Result<()> {
    serde_json::to_writer(&mut *output, message)?;
    output.write_all(b"\n")?;
    output.flush()
}

fn forward_sse(
    mut input: impl BufRead,
    mut forward: impl FnMut(Value) -> io::Result<bool>,
) -> io::Result<bool> {
    let mut line = String::new();
    let mut data = String::new();
    loop {
        line.clear();
        match input.read_line(&mut line) {
            Ok(0) | Err(_) => return Ok(false),
            Ok(_) => {}
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            if let Ok(message) = serde_json::from_str::<Value>(&data) {
                if message["jsonrpc"] == "2.0" && forward(message)? {
                    return Ok(true);
                }
            }
            data.clear();
        } else if let Some(value) = line.strip_prefix("data:") {
            data.push_str(value.strip_prefix(' ').unwrap_or(value));
            data.push('\n');
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn transport_errors_only_reply_to_requests_and_do_not_expose_credentials() {
        let input = concat!(
            "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
            "{\"jsonrpc\":\"2.0\",\"id\":0,\"method\":\"ping\"}\n",
        );
        let mut output = Vec::new();
        bridge(
            "invalid://endpoint",
            Some("secret-token"),
            input.as_bytes(),
            &mut output,
        )
        .unwrap();
        let output = String::from_utf8(output).unwrap();
        assert!(!output.contains("secret-token"));
        assert_eq!(output.lines().count(), 1);
        let response: Value = serde_json::from_str(&output).unwrap();
        assert_eq!(response["id"], 0);
        assert_eq!(response["error"]["code"], -32000);
    }

    #[test]
    fn bridges_json_sse_notifications_and_http_errors() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/mcp", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let replies = [
                ("200 OK", "application/json", "Mcp-Session-Id: session\r\n", "{\n \"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"protocolVersion\":\"2025-03-26\"}\n}"),
                ("202 Accepted", "application/json", "", ""),
                ("200 OK", "text/event-stream; charset=utf-8", "", ": comment\r\nid: 1\r\ndata: {\"jsonrpc\":\"2.0\",\r\ndata: \"method\":\"notifications/progress\"}\r\n\r\ndata: {\"jsonrpc\":\"2.0\",\"id\":\"ping\",\"result\":{}}\n\n"),
                ("401 Unauthorized", "text/plain", "", "do not echo this body"),
                ("400 Bad Request", "application/json", "", "{\"jsonrpc\":\"2.0\",\"id\":4,\"error\":{\"code\":-32602,\"message\":\"Invalid params\"}}"),
            ];
            for ((status, content_type, extra, body), method) in replies.into_iter().zip([
                "initialize",
                "notifications/initialized",
                "ping",
                "ping",
                "ping",
            ]) {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut reader = BufReader::new(&stream);
                let mut headers = String::new();
                loop {
                    let mut line = String::new();
                    assert_ne!(reader.read_line(&mut line).unwrap(), 0);
                    if line == "\r\n" {
                        break;
                    }
                    headers.push_str(&line);
                }
                let headers = headers.to_ascii_lowercase();
                assert!(headers.starts_with("post /mcp http/1.1\r\n"));
                assert!(headers.contains("authorization: bearer test-token\r\n"));
                assert!(headers.contains("accept: application/json, text/event-stream\r\n"));
                assert!(headers.contains("content-type: application/json\r\n"));
                assert_eq!(
                    headers.contains("mcp-session-id: session\r\n"),
                    method != "initialize"
                );
                assert_eq!(
                    headers.contains("mcp-protocol-version: 2025-03-26\r\n"),
                    method != "initialize"
                );
                let length = headers
                    .lines()
                    .find_map(|line| line.strip_prefix("content-length: "))
                    .unwrap()
                    .parse()
                    .unwrap();
                let mut request = vec![0; length];
                reader.read_exact(&mut request).unwrap();
                assert_eq!(
                    serde_json::from_slice::<Value>(&request).unwrap()["method"],
                    method
                );
                write!(stream, "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: {content_type}\r\n{extra}Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        let input = b"\nnot json\n{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}\n{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n{\"jsonrpc\":\"2.0\",\"id\":\"ping\",\"method\":\"ping\"}\n{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\"}\n{\"jsonrpc\":\"2.0\",\"id\":4,\"method\":\"ping\"}\n";
        let mut output = Vec::new();
        bridge(&url, Some("test-token"), &input[..], &mut output).unwrap();
        server.join().unwrap();
        let output = String::from_utf8(output).unwrap();
        assert!(output.ends_with('\n'));
        assert!(!output.contains("do not echo"));
        let messages: Vec<Value> = output
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(messages.len(), 5);
        assert_eq!(messages[0]["id"], 1);
        assert_eq!(messages[1]["method"], "notifications/progress");
        assert_eq!(messages[2]["id"], "ping");
        assert_eq!(messages[3]["id"], 3);
        assert_eq!(messages[3]["error"]["code"], -32000);
        assert_eq!(messages[4]["error"]["code"], -32602);
    }
}
