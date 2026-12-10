"""Tiny local web UI (stdlib only): search box, recent memories, savings. Binds to 127.0.0.1 only."""
import html
from http.server import BaseHTTPRequestHandler, HTTPServer
from urllib.parse import parse_qs, urlparse

from . import context as ctx
from .store import Store

PAGE = """<!DOCTYPE html>
<html lang="en">
<head>
    <meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <title>Recall · Dashboard</title>
    <style>
        :root {
            --warm-dark-bg: #161513;
            --warm-dark-card: #1c1a18;
            --warm-dark-raised: #262421;
            --warm-dark-hairline: rgba(239, 233, 222, 0.08);
            --warm-dark-primary: #efe9de;
            --warm-dark-secondary: #aaa398;
            --warm-dark-muted: #8a847a;
            --accent: #f59e0b; /* amber */
            --radius-sm: 8px;
            --radius-md: 12px;
            --radius-lg: 16px;
            --spacing-xs: 4px;
            --spacing-sm: 8px;
            --spacing-md: 16px;
            --spacing-lg: 24px;
            --spacing-xl: 32px;
            --font-sans: 'Inter', system-ui, sans-serif;
            --font-mono: 'JetBrains Mono', monospace;
        }
        @media (prefers-color-scheme: light) {
            :root {
                --warm-dark-bg: #f7f4ee;
                --warm-dark-card: #fdfbf7;
                --warm-dark-raised: #efe9df;
                --warm-dark-hairline: rgba(31, 27, 22, 0.08);
                --warm-dark-primary: #1f1b16;
                --warm-dark-secondary: #5e554a;
                --warm-dark-muted: #7b7266;
                --accent: #d97706;
            }
        }
        * {
            margin: 0;
            padding: 0;
            box-sizing: border-box;
        }
        body {
            font-family: var(--font-sans);
            background: var(--warm-dark-bg);
            color: var(--warm-dark-primary);
            line-height: 1.5;
            min-height: 100vh;
            padding: var(--spacing-lg);
            max-width: 1200px;
            margin: 0 auto;
        }
        .container {
            width: 100%%;
        }
        .header {
            display: flex;
            align-items: center;
            justify-content: space-between;
            margin-bottom: var(--spacing-xl);
            padding-bottom: var(--spacing-md);
            border-bottom: 1px solid var(--warm-dark-hairline);
        }
        .header h1 {
            font-size: 24px;
            font-weight: 500;
            display: flex;
            align-items: center;
            gap: var(--spacing-sm);
        }
        .header h1 svg {
            width: 24px;
            height: 24px;
            stroke: var(--accent);
        }
        .search-form {
            margin-bottom: var(--spacing-xl);
        }
        .search-input {
            width: 100%%;
            padding: var(--spacing-md);
            background: var(--warm-dark-raised);
            border: 1px solid var(--warm-dark-hairline);
            border-radius: var(--radius-md);
            color: var(--warm-dark-primary);
            font-size: 16px;
            transition: border-color 0.2s;
        }
        .search-input:focus {
            outline: none;
            border-color: var(--accent);
        }
        .stats-grid {
            display: grid;
            grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
            gap: var(--spacing-md);
            margin-bottom: var(--spacing-xl);
        }
        .stat-card {
            background: var(--warm-dark-card);
            border-radius: var(--radius-lg);
            padding: var(--spacing-lg);
            border: 1px solid var(--warm-dark-hairline);
        }
        .stat-card h3 {
            font-size: 14px;
            color: var(--warm-dark-secondary);
            margin-bottom: var(--spacing-sm);
            text-transform: uppercase;
            letter-spacing: 0.05em;
        }
        .stat-value {
            font-size: 32px;
            font-weight: 500;
            color: var(--accent);
            font-variant-numeric: tabular-nums;
        }
        .stat-note {
            font-size: 13px;
            color: var(--warm-dark-muted);
            margin-top: var(--spacing-xs);
        }
        .section-title {
            font-size: 18px;
            font-weight: 500;
            margin-bottom: var(--spacing-md);
            color: var(--warm-dark-primary);
        }
        .memories-grid {
            display: grid;
            grid-template-columns: repeat(auto-fill, minmax(300px, 1fr));
            gap: var(--spacing-md);
        }
        .memory-card {
            background: var(--warm-dark-card);
            border-radius: var(--radius-md);
            padding: var(--spacing-lg);
            border: 1px solid var(--warm-dark-hairline);
            transition: transform 0.2s, border-color 0.2s;
        }
        .memory-card:hover {
            border-color: var(--accent);
            transform: translateY(-2px);
        }
        .memory-card h4 {
            font-size: 16px;
            font-weight: 500;
            margin-bottom: var(--spacing-sm);
            color: var(--warm-dark-primary);
        }
        .memory-meta {
            font-size: 13px;
            color: var(--warm-dark-muted);
            margin-bottom: var(--spacing-sm);
            display: flex;
            gap: var(--spacing-sm);
        }
        .memory-text {
            font-size: 14px;
            color: var(--warm-dark-secondary);
            line-height: 1.4;
            overflow: hidden;
            text-overflow: ellipsis;
            display: -webkit-box;
            -webkit-line-clamp: 3;
            -webkit-box-orient: vertical;
        }
        .no-results {
            text-align: center;
            padding: var(--spacing-xl);
            color: var(--warm-dark-muted);
            font-style: italic;
        }
        .footer {
            margin-top: var(--spacing-xl);
            padding-top: var(--spacing-md);
            border-top: 1px solid var(--warm-dark-hairline);
            text-align: center;
            font-size: 13px;
            color: var(--warm-dark-muted);
        }
        .accent {
            color: var(--accent);
        }
    </style>
</head>
<body>
    <div class="container">
        <header class="header">
            <h1>
                <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2">
                    <path d="M4 19V5h10a6 6 0 0 1 0 12H4m10 0 8 6"/>
                </svg>
                Recall Dashboard
            </h1>
            <div class="stats-badge">Local Memory</div>
        </header>

        <form class="search-form" method="get">
            <input class="search-input" type="text" name="q" value="%(q)s" placeholder="Search memories…" autofocus>
        </form>

        <div class="stats-grid" id="stats">
            %(stats)s
        </div>

        <div class="section">
            <h2 class="section-title">Recent Memories</h2>
            <div class="memories-grid" id="memories">
                %(memories)s
            </div>
        </div>

        <footer class="footer">
            <p>Recall · Local shared memory for AI tools · <span class="accent">SQLite FTS5</span></p>
        </footer>
    </div>
</body>
</html>"""


def render(store, q):
    """Return (stats_html, memories_html)"""
    stats = store.stats()
    stats_html = f"""
    <div class="stat-card">
        <h3>Memories</h3>
        <div class="stat-value">{stats['docs']}</div>
        <div class="stat-note">Total indexed documents</div>
    </div>
    <div class="stat-card">
        <h3>Tokens Saved</h3>
        <div class="stat-value">{stats['tokens_saved']}</div>
        <div class="stat-note">{stats['saved_percent']}%% reduction</div>
    </div>
    <div class="stat-card">
        <h3>Search Speed</h3>
        <div class="stat-value">{stats['search_avg_ms']:.1f} ms</div>
        <div class="stat-note">Average query time</div>
    </div>
    <div class="stat-card">
        <h3>Projects</h3>
        <div class="stat-value">{stats.get('projects', 'N/A')}</div>
        <div class="stat-note">Unique project tags</div>
    </div>"""

    if q:
        hits = store.search(q, limit=8, tool="web")
        memories_html = ""
        for h in hits:
            memories_html += f"""
            <div class="memory-card">
                <h4>{html.escape(h['title'])}</h4>
                <div class="memory-meta">
                    <span>{h['kind']}</span> · <span>{h['score']}</span> · <span>{html.escape(h['id'])}</span>
                </div>
                <div class="memory-text">{html.escape(h['text'][:200])}</div>
            </div>"""
        if not memories_html:
            memories_html = '<p class="no-results">No matches found.</p>'
    else:
        recents = store.recent(limit=12)
        memories_html = ""
        for d in recents:
            memories_html += f"""
            <div class="memory-card">
                <h4>{html.escape(d['title'])}</h4>
                <div class="memory-meta">
                    <span>{d['kind']}</span> · <span>{html.escape(d['project'])}</span>
                </div>
                <div class="memory-text">{html.escape(d.get('text', '')[:200])}</div>
            </div>"""
        if not memories_html:
            memories_html = '<p class="no-results">No recent memories.</p>'

    return stats_html, memories_html


def make_server(home, port=8765):
    class H(BaseHTTPRequestHandler):
        def do_GET(self):
            q = parse_qs(urlparse(self.path).query).get("q", [""])[0]
            st = Store(home)
            try:
                stats_html, memories_html = render(st, q)
                page = PAGE % {"q": html.escape(q, quote=True), "stats": stats_html, "memories": memories_html}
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