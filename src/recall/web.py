"""Local web UI (stdlib only): serves the prebuilt dashboard in web_dist/ plus a small read-only JSON API.
Binds to 127.0.0.1 only. web_dist/ is not in git; build it with `npm ci && npm run build` in web/."""
import json
import mimetypes
import time
from http.server import BaseHTTPRequestHandler, HTTPServer
from pathlib import Path
from urllib.parse import parse_qs, urlparse

from .store import Store

DIST = Path(__file__).resolve().parent / "web_dist"
DOC_COLS = "id, title, source, kind, project, tags, tool, tokens, size, created, updated, uses, last_used"


def _int(qs, k, default, lo=1, hi=200):
    try:
        return max(lo, min(hi, int(qs.get(k, [default])[0])))
    except ValueError:
        return default


def overview(st):
    db, now = st.db, time.time()
    s = st.stats()
    day0 = now - 90 * 86400
    days = [dict(r) for r in db.execute(
        "SELECT date(ts,'unixepoch','localtime') day, "
        "SUM(kind='search') searches, SUM(kind='context') contexts, "
        "SUM(CASE WHEN kind='context' THEN out_tokens ELSE 0 END) delivered, "
        "SUM(CASE WHEN kind='context' THEN full_tokens ELSE 0 END) full_tokens "
        "FROM events WHERE ts>=? GROUP BY day ORDER BY day", (day0,))]
    s["days"] = days
    s["by_project"] = {r[0] or "-": r[1] for r in db.execute(
        "SELECT project, COUNT(*) FROM docs WHERE status='active' GROUP BY project ORDER BY 2 DESC")}
    s["by_kind"] = {r[0]: r[1] for r in db.execute(
        "SELECT kind, COUNT(*) FROM docs WHERE status='active' GROUP BY kind ORDER BY 2 DESC")}
    s["events_by_tool"] = {r[0] or "-": r[1] for r in db.execute(
        "SELECT tool, COUNT(*) FROM events GROUP BY tool ORDER BY 2 DESC")}
    s["recent_queries"] = [dict(r) for r in db.execute(
        "SELECT ts, tool, kind, q, hits, out_tokens, full_tokens, cached, ms FROM events ORDER BY ts DESC LIMIT 300")]
    s["top_queries"] = [dict(r) for r in db.execute(
        "SELECT q, COUNT(*) n, ROUND(AVG(hits),1) hits, MAX(ts) last, GROUP_CONCAT(DISTINCT tool) tools "
        "FROM events GROUP BY q ORDER BY n DESC, last DESC LIMIT 8")]
    s["zero_hit"] = [dict(r) for r in db.execute(
        "SELECT q, COUNT(*) n, MAX(ts) last FROM events WHERE hits=0 GROUP BY q ORDER BY last DESC LIMIT 8")]
    s["recent_docs"] = [dict(r) for r in db.execute(
        "SELECT id, title, kind, project, tool, tokens, updated FROM docs WHERE status='active' "
        "ORDER BY updated DESC LIMIT 6")]
    s["largest"] = [dict(r) for r in db.execute(
        "SELECT id, title, kind, project, tokens FROM docs WHERE status='active' ORDER BY tokens DESC LIMIT 6")]
    s["vocab"] = db.execute("SELECT COUNT(*) FROM vocab").fetchone()[0]
    s["events_total"] = db.execute("SELECT COUNT(*) FROM events").fetchone()[0]
    s["first_event"] = db.execute("SELECT MIN(ts) FROM events").fetchone()[0]
    s["tokens_total"] = db.execute("SELECT COALESCE(SUM(tokens),0) FROM docs WHERE status='active'").fetchone()[0]
    s["last_update"] = db.execute("SELECT MAX(updated) FROM docs").fetchone()[0]
    s["added_7d"] = db.execute("SELECT COUNT(*) FROM docs WHERE status='active' AND created>=?",
                               (now - 7 * 86400,)).fetchone()[0]
    return s


def docs(st, qs):
    q = qs.get("q", [""])[0].strip()
    kind = qs.get("kind", [""])[0] or None
    project = qs.get("project", [""])[0] or None
    limit = _int(qs, "limit", 100, hi=1000)
    if q:
        hits = st.search(q, limit=min(limit, 30), project=project, kinds=[kind] if kind else None, tool="web")
        if not hits:
            return []
        meta = {r["id"]: dict(r) for r in st.db.execute(
            f"SELECT {DOC_COLS} FROM docs WHERE id IN ({','.join('?' * len(hits))})", [h["id"] for h in hits])}
        return [{**meta.get(h["id"], {}), "score": h["score"], "coverage": h["coverage"],
                 "head": h["head"], "snippet": h["text"][:320]} for h in hits]
    sql, args = f"SELECT {DOC_COLS}, substr(text,1,320) snippet FROM docs WHERE status='active'", []
    if kind:
        sql += " AND kind=?"
        args.append(kind)
    if project:
        sql += " AND project=?"
        args.append(project)
    sql += " ORDER BY updated DESC LIMIT ?"
    args.append(limit)
    return [dict(r) for r in st.db.execute(sql, args)]


def doc(st, qs):
    d = st.get(qs.get("id", [""])[0], count_use=False)  # viewing in the UI is not a retrieval
    if not d:
        return None
    d["chunks"] = [dict(r) for r in st.db.execute(
        "SELECT n, head, length(text) chars FROM chunks WHERE doc=? ORDER BY n", (d["id"],))]
    return d


API = {"/api/overview": lambda st, qs: overview(st), "/api/docs": docs, "/api/doc": doc}


def make_server(home, port=8765):
    class H(BaseHTTPRequestHandler):
        def _send(self, code, data, ctype):
            self.send_response(code)
            self.send_header("Content-Type", ctype)
            self.send_header("Content-Length", str(len(data)))
            self.send_header("Cache-Control", "no-store" if ctype.startswith("application/json") else "max-age=300")
            self.end_headers()
            self.wfile.write(data)

        def do_GET(self):
            u = urlparse(self.path)
            if u.path in API:
                st = Store(home)
                try:
                    out = API[u.path](st, parse_qs(u.query))
                finally:
                    st.close()
                code = 404 if out is None else 200
                return self._send(code, json.dumps(out, ensure_ascii=False).encode(), "application/json; charset=utf-8")
            rel = u.path.lstrip("/") or "index.html"
            f = (DIST / rel).resolve()
            if DIST not in f.parents or not f.is_file():  # unknown paths fall back to the SPA shell
                f = DIST / "index.html"
            if not f.is_file():
                return self._send(503, b"Recall UI is not built: run `npm ci && npm run build` in web/\n",
                                  "text/plain; charset=utf-8")
            self._send(200, f.read_bytes(), mimetypes.guess_type(f.name)[0] or "application/octet-stream")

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
