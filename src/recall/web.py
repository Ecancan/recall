"""Tiny local web UI (stdlib only): search box, recent memories, savings. Binds to 127.0.0.1 only."""
import html
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.parse import parse_qs, urlparse

from . import context as ctx
from .store import Store

PAGE = """<!doctype html><meta charset=utf-8><meta name=viewport content="width=device-width,initial-scale=1">
<title>Recall</title><style>
body{font:15px/1.5 system-ui;max-width:760px;margin:2rem auto;padding:0 1rem;color:#1c1c1e}
input{width:100%%;padding:.7rem;font-size:1rem;border:1px solid #ccc;border-radius:8px}
.h{padding:.6rem 0;border-bottom:1px solid #eee}.m{color:#888;font-size:.8rem}.s{color:#555}
pre{background:#f5f5f7;padding:.8rem;border-radius:8px;white-space:pre-wrap}
@media(prefers-color-scheme:dark){body{background:#111;color:#eee}input,pre{background:#1c1c1e;color:#eee;border-color:#333}.h{border-color:#222}}
</style><h2>Recall</h2><form><input name=q value="%(q)s" placeholder="ara…" autofocus></form>%(body)s"""


def render(store, q):
    if not q:
        st = store.stats()
        rows = "".join(f"<div class=h><b>{html.escape(d['title'])}</b> <span class=m>{d['kind']} · {html.escape(d['project'])}</span></div>"
                       for d in store.recent(limit=12))
        return (f"<p class=m>{st['docs']} memories · saved {st['tokens_saved']} tokens ({st['saved_percent']}%) · "
                f"search avg {st['search_avg_ms']} ms</p>{rows}")
    hits = store.search(q, limit=8, tool="web")
    text, _ = ctx.build(store, q, tool="web")
    body = "".join(f"<div class=h><b>{html.escape(h['title'])}</b> <span class=m>{h['score']} · {h['kind']} · {html.escape(h['id'])}</span>"
                   f"<div class=s>{html.escape(h['text'][:220])}</div></div>" for h in hits) or "<p>no match</p>"
    return f"{body}<h4>Context ({len(text) // 4} tokens)</h4><pre>{html.escape(text)}</pre>"


def make_server(home, port=8765):
    class H(BaseHTTPRequestHandler):
        def do_GET(self):
            q = parse_qs(urlparse(self.path).query).get("q", [""])[0]
            st = Store(home)
            try:
                page = PAGE % {"q": html.escape(q, quote=True), "body": render(st, q)}
            finally:
                st.close()
            data = page.encode()
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def log_message(self, format, *args):  # noqa: A002 - quiet server
            pass

    return HTTPServer(("127.0.0.1", port), H)


def serve(home, port=8765):
    srv = make_server(home, port)
    print(f"Recall UI: http://127.0.0.1:{srv.server_port}  (Ctrl+C to stop)")
    try:
        srv.serve_forever()
    except KeyboardInterrupt:
        pass
