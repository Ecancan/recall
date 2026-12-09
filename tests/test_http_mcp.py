"""Recall MCP-over-HTTP transport tests. Run: python3 tests/test_http_mcp.py"""
import http.client
import json
import sys
import tempfile
import threading
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "src"))

from recall.http_mcp import make_http_server  # noqa: E402

PASSED = []


def test(fn):
    def run():
        with tempfile.TemporaryDirectory() as d:
            fn(Path(d))
    run.__name__ = fn.__name__
    PASSED.append(run)
    return run


class Client:
    def __init__(self, port, token=None):
        self.port = port
        self.token = token

    def post(self, payload, headers=None):
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        h = {"Content-Type": "application/json", "Accept": "application/json, text/event-stream"}
        if self.token:
            h["Authorization"] = "Bearer " + self.token
        h.update(headers or {})
        c.request("POST", "/mcp", body=json.dumps(payload), headers=h)
        r = c.getresponse()
        body = r.read()
        c.close()
        return r.status, (json.loads(body) if body else None)

    def get(self, path):
        c = http.client.HTTPConnection("127.0.0.1", self.port, timeout=10)
        c.request("GET", path)
        r = c.getresponse()
        body = r.read()
        c.close()
        return r.status, (json.loads(body) if body else None)


def serve(home, token=None):
    srv = make_http_server(home, "127.0.0.1", 0, token)
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    return srv


@test
def test_initialize_and_tools_list(d):
    srv = serve(d / "h")
    c = Client(srv.server_port)
    st, body = c.post({"jsonrpc": "2.0", "id": 1, "method": "initialize",
                       "params": {"protocolVersion": "2025-03-26"}})
    assert st == 200, st
    assert body["result"]["serverInfo"]["name"] == "recall"
    st, body = c.post({"jsonrpc": "2.0", "id": 2, "method": "tools/list"})
    names = {t["name"] for t in body["result"]["tools"]}
    assert {"recall_save", "recall_search", "recall_context"} <= names, names
    srv.shutdown()


@test
def test_save_then_search_roundtrip(d):
    srv = serve(d / "h")
    c = Client(srv.server_port)
    st, body = c.post({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                       "params": {"name": "recall_save",
                                  "arguments": {"text": "agent-services VM runs Recall MCP on 8767",
                                                "title": "VM recall port", "kind": "config"}}})
    assert st == 200 and "content" in body["result"], body
    st, body = c.post({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
                       "params": {"name": "recall_search", "arguments": {"query": "recall port vm"}}})
    text = body["result"]["content"][0]["text"]
    assert "8767" in text, text
    srv.shutdown()


@test
def test_batch_and_notification(d):
    srv = serve(d / "h")
    c = Client(srv.server_port)
    st, body = c.post({"jsonrpc": "2.0", "id": 7, "method": "ping"})
    assert st == 200 and body["id"] == 7, body
    st, body = c.post({"jsonrpc": "2.0", "method": "notifications/initialized"})
    assert st == 202 and body is None, (st, body)
    st, body = c.post([{"jsonrpc": "2.0", "id": 1, "method": "ping"},
                       {"jsonrpc": "2.0", "id": 2, "method": "ping"}])
    assert st == 200 and len(body) == 2, body
    srv.shutdown()


@test
def test_health_and_get_mcp(d):
    srv = serve(d / "h")
    c = Client(srv.server_port)
    st, body = c.get("/health")
    assert st == 200 and body["ok"] is True, body
    st, body = c.get("/mcp")
    assert st == 405, st
    srv.shutdown()


@test
def test_bearer_token_required(d):
    srv = serve(d / "h", token="s3cret-token")
    anon = Client(srv.server_port)
    st, _ = anon.post({"jsonrpc": "2.0", "id": 1, "method": "ping"})
    assert st == 401, st
    st, body = anon.post({"jsonrpc": "2.0", "id": 1, "method": "ping"},
                         headers={"Authorization": "Bearer wrong"})
    assert st == 401, st
    good = Client(srv.server_port, token="s3cret-token")
    st, body = good.post({"jsonrpc": "2.0", "id": 1, "method": "ping"})
    assert st == 200 and body["id"] == 1, body
    srv.shutdown()


@test
def test_chunked_body_and_connection_close(d):
    srv = serve(d / "h")
    import socket
    body = json.dumps({"jsonrpc": "2.0", "id": 9, "method": "ping"}).encode()
    req = (b"POST /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\n"
           b"Content-Type: application/json\r\nTransfer-Encoding: chunked\r\n\r\n")
    req += b"%x\r\n" % len(body) + body + b"\r\n0\r\n\r\n"
    s = socket.create_connection(("127.0.0.1", srv.server_port), timeout=10)
    s.sendall(req)
    data = b""
    while True:
        part = s.recv(4096)
        if not part:
            break
        data += part
    s.close()
    head, _, payload = data.partition(b"\r\n\r\n")
    assert b"200" in head.split(b"\r\n")[0], head
    assert b"connection: close" in head.lower(), head
    assert json.loads(payload)["id"] == 9, payload
    srv.shutdown()


if __name__ == "__main__":
    failed = 0
    for t in PASSED:
        try:
            t()
            print(f"ok   {t.__name__}")
        except AssertionError as e:
            failed += 1
            print(f"FAIL {t.__name__}: {e}")
    print(f"\n{len(PASSED) - failed} passed, {failed} failed")
    sys.exit(1 if failed else 0)
