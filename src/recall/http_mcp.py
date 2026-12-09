"""MCP over Streamable HTTP (stateless) for Recall.

Same JSON-RPC 2.0 tool surface as the stdio server (`recall mcp`), exposed on a
single endpoint so remote harnesses (Hermes, OpenCode, Claude, Codex) can share
one central memory over a private network (e.g. a Tailscale tailnet).

Spec: MCP 2025-03-26 "Streamable HTTP" transport.
  POST /mcp   -> JSON-RPC message(s); answers application/json
  GET  /mcp   -> 405 (this server has no server->client SSE stream)
  DELETE /mcp -> 204 (stateless: nothing to tear down)
  GET  /health-> liveness probe for supervisors

Auth: optional bearer token (file or env RECALL_MCP_TOKEN). Without a token the
server trusts the network it is bound to; always bind to loopback or a private
tailnet address, never a public interface.
"""
import hmac
import json
import os
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from .mcp import MCPServer

MCP_PATH = "/mcp"
PROTOCOL_VERSION = "2025-03-26"
MAX_BODY = 8 * 1024 * 1024


class MCPHandler(BaseHTTPRequestHandler):
    server_version = "recall-mcp/1.0"
    protocol_version = "HTTP/1.1"

    home = None       # set by make_http_server
    token = None      # optional bearer token

    # ---- helpers -----------------------------------------------------
    def _authorized(self):
        if not self.token:
            return True
        header = self.headers.get("Authorization", "")
        return hmac.compare_digest(header, "Bearer " + self.token)

    def _send(self, code, payload=None, headers=None):
        body = b""
        if payload is not None:
            body = json.dumps(payload, ensure_ascii=False).encode()
        # Stateless and cheap: never keep the connection alive, so a client that
        # half-sends a body can never desync the next request line.
        self.close_connection = True
        self.send_response(code)
        if body:
            self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Connection", "close")
        self.send_header("MCP-Protocol-Version", PROTOCOL_VERSION)
        session = self.headers.get("Mcp-Session-Id")
        if session:
            self.send_header("Mcp-Session-Id", session)
        for k, v in (headers or {}).items():
            self.send_header(k, v)
        self.end_headers()
        if body and self.command != "HEAD":
            self.wfile.write(body)

    def _read_body(self):
        """Body bytes, honouring Content-Length and chunked transfer encoding."""
        encoding = (self.headers.get("Transfer-Encoding") or "").lower()
        if "chunked" in encoding:
            chunks = []
            total = 0
            while True:
                line = self.rfile.readline(65536).strip()
                if not line:
                    break
                try:
                    size = int(line.split(b";")[0], 16)
                except ValueError:
                    raise ValueError("bad chunk size")
                if size == 0:
                    self.rfile.readline(65536)  # trailer
                    break
                total += size
                if total > MAX_BODY:
                    raise ValueError("oversized body")
                chunks.append(self.rfile.read(size))
                self.rfile.read(2)  # trailing CRLF
            return b"".join(chunks)
        try:
            length = int(self.headers.get("Content-Length") or 0)
        except ValueError:
            raise ValueError("bad Content-Length")
        if length <= 0:
            return b""
        if length > MAX_BODY:
            raise ValueError("oversized body")
        return self.rfile.read(length)

    def _error(self, code, message, headers=None):
        self._send(code, {"jsonrpc": "2.0", "id": None,
                          "error": {"code": -32000, "message": message}}, headers)

    def _check_auth(self):
        if self._authorized():
            return True
        self._error(401, "unauthorized", {"WWW-Authenticate": 'Bearer realm="recall"'})
        return False

    # ---- methods -----------------------------------------------------
    def do_GET(self):
        if self.path.split("?")[0] == "/health":
            return self._send(200, {"ok": True, "server": "recall-mcp",
                                    "protocol": PROTOCOL_VERSION})
        if self.path.split("?")[0] != MCP_PATH:
            return self._error(404, "not found")
        # 405 before the auth check: a client that probes GET first must not read
        # this as an auth failure (it exposes no data), it only means "no SSE".
        return self._error(405, "SSE stream not supported; POST JSON-RPC to /mcp",
                           {"Allow": "POST, DELETE"})

    def do_OPTIONS(self):
        return self._send(204, None, {"Allow": "POST, GET, DELETE, OPTIONS"})

    def do_DELETE(self):
        if self.path.split("?")[0] != MCP_PATH:
            return self._error(404, "not found")
        if not self._check_auth():
            return
        return self._send(204, None)

    def do_POST(self):
        if self.path.split("?")[0] != MCP_PATH:
            return self._error(404, "not found")
        if not self._check_auth():
            return
        try:
            raw = self._read_body()
        except ValueError as exc:
            return self._error(400, str(exc))
        if not raw:
            return self._error(400, "empty body")
        try:
            payload = json.loads(raw.decode("utf-8"))
        except (UnicodeDecodeError, ValueError):
            return self._error(400, "invalid JSON")

        messages = payload if isinstance(payload, list) else [payload]
        if not messages or not all(isinstance(m, dict) for m in messages):
            return self._error(400, "expected JSON-RPC object or array")

        server = MCPServer(self.home)
        try:
            responses = []
            for msg in messages:
                resp = server.handle(msg)
                if resp is not None:
                    responses.append(resp)
        finally:
            try:
                server.store.close()
            except Exception:  # noqa: BLE001 - closing must never mask a result
                pass

        if not responses:
            # Notification(s) only.
            return self._send(202, None)
        return self._send(200, responses if isinstance(payload, list) else responses[0])

    def log_message(self, format, *args):  # noqa: A002 - quiet unless debugging
        if os.environ.get("RECALL_MCP_DEBUG"):
            super().log_message(format, *args)


def serve_stdio_bridge(url, token=None):
    """stdio MCP shim: forward JSON-RPC lines to a remote Streamable-HTTP server.

    For harnesses whose remote-MCP client cannot send custom headers (or insists
    on OAuth), register this as a local stdio server instead.
    """
    import sys
    import urllib.error
    import urllib.request

    headers = {"Content-Type": "application/json",
               "Accept": "application/json, text/event-stream"}
    if token:
        headers["Authorization"] = "Bearer " + token
    print(f"recall stdio→http bridge → {url}", file=sys.stderr, flush=True)
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            req = json.loads(line)
        except ValueError:
            continue
        payload = json.dumps(req).encode()
        message = urllib.request.Request(url, data=payload, headers=headers, method="POST")
        try:
            with urllib.request.urlopen(message, timeout=120) as resp:
                body = resp.read()
                status = resp.status
        except urllib.error.HTTPError as exc:
            body = exc.read()
            status = exc.code
        except Exception as exc:  # noqa: BLE001 - report, never die silently
            out = {"jsonrpc": "2.0", "id": req.get("id"),
                   "error": {"code": -32000, "message": f"remote MCP unreachable: {exc}"}}
            sys.stdout.write(json.dumps(out, ensure_ascii=False) + "\n")
            sys.stdout.flush()
            continue
        if status == 202 or not body:
            continue
        try:
            decoded = body.decode()
        except UnicodeDecodeError:
            decoded = json.dumps({"jsonrpc": "2.0", "id": req.get("id"),
                                  "error": {"code": -32000, "message": "non-UTF8 response"}})
        sys.stdout.write(decoded.strip() + "\n")
        sys.stdout.flush()


def make_http_server(home, host="127.0.0.1", port=8767, token=None):
    handler = type("BoundMCPHandler", (MCPHandler,), {"home": home, "token": token})
    return ThreadingHTTPServer((host, port), handler)


def serve_mcp_http(home, host="127.0.0.1", port=8767, token=None):
    srv = make_http_server(home, host, port, token)
    auth = "bearer token required" if token else "NO AUTH (bind to loopback/tailnet only)"
    print(f"Recall MCP (streamable HTTP): http://{host}:{srv.server_port}{MCP_PATH}  [{auth}]")
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        srv.server_close()
