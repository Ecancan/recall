"""Recall store: one SQLite file holds docs, chunks, the FTS5 index, cache, events and ledger.

Why it is fast and cheap:
- BM25 runs inside SQLite FTS5 (nothing is loaded into RAM, scales to many thousands of notes).
- Notes are split into small chunks; only the best chunk per note is returned.
- Results are cached per write-generation, so a cache hit is a single indexed lookup.
"""
import hashlib
import json
import os
import re
import sqlite3
import time
from difflib import get_close_matches
from pathlib import Path

from . import privacy
from .text import detect, groups, norm, tokenize, fold

HOME = Path(os.environ.get("RECALL_HOME", Path.home() / ".recall"))
SCHEMA = """
CREATE TABLE IF NOT EXISTS docs(
  id TEXT PRIMARY KEY, title TEXT, source TEXT, kind TEXT, project TEXT, tags TEXT, lang TEXT,
  status TEXT DEFAULT 'active', replaces TEXT, hash TEXT, tokens INTEGER, mtime REAL, size INTEGER,
  created REAL, updated REAL, tool TEXT, text TEXT, uses INTEGER DEFAULT 0, last_used REAL);
CREATE INDEX IF NOT EXISTS docs_hash ON docs(hash);
CREATE INDEX IF NOT EXISTS docs_proj ON docs(project, updated);
CREATE TABLE IF NOT EXISTS chunks(id INTEGER PRIMARY KEY, doc TEXT, n INTEGER, head TEXT, text TEXT);
CREATE INDEX IF NOT EXISTS chunks_doc ON chunks(doc);
CREATE VIRTUAL TABLE IF NOT EXISTS fts USING fts5(title, body, tokenize='unicode61 remove_diacritics 0');
CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v TEXT);
CREATE TABLE IF NOT EXISTS cache(key TEXT PRIMARY KEY, gen INTEGER, val TEXT, ts REAL);
CREATE TABLE IF NOT EXISTS events(ts REAL, tool TEXT, kind TEXT, q TEXT, hits INTEGER, out_tokens INTEGER,
  full_tokens INTEGER, cached INTEGER, ms REAL);
CREATE TABLE IF NOT EXISTS ledger(key TEXT PRIMARY KEY, ts REAL);
"""
CHUNK_WORDS = 90
W_RE = re.compile(r"\S+")


def est_tokens(text):
    """Cheap estimate that is conservative for Turkish (more tokens per char than English)."""
    return max(1, round(len(text) / 3.6))


def clean_md(text):
    text = re.sub(r"\[\[([^\]|]+)\|([^\]]+)\]\]", r"\2", text)
    text = re.sub(r"\[\[([^\]]+)\]\]", r"\1", text)
    text = re.sub(r"!?\[([^\]]*)\]\([^)]*\)", r"\1", text)
    text = re.sub(r"```[a-zA-Z0-9_-]*\n?", "", text)
    text = re.sub(r"(\*\*|__|`)", "", text)
    text = re.sub(r"^\s*[-*]\s+\[[ xX]\]\s+", "- ", text, flags=re.M)
    # markdown tables: drop rule lines, turn each row into "a; b; c" (never crossing lines)
    text = re.sub(r"^[ \t]*\|?[ \t:|-]{3,}\|?[ \t]*$", "", text, flags=re.M)
    text = re.sub(r"^[ \t]*\|(.+)\|[ \t]*$",
                  lambda m: "; ".join(c.strip() for c in m.group(1).split("|") if c.strip()), text, flags=re.M)
    return text


def split_chunks(text, words=CHUNK_WORDS):
    """-> [(heading, chunk_text)] paragraph-aware, ~`words` words each."""
    out, head, buf, count = [], "", [], 0

    def flush():
        nonlocal buf, count
        if buf:
            out.append((head, "\n".join(buf).strip()))
        buf, count = [], 0

    for para in re.split(r"\n\s*\n", clean_md(text)):
        para = para.strip()
        if not para:
            continue
        m = re.match(r"#{1,6}\s+(.*)", para)
        if m:
            flush()
            head = m.group(1).strip()
            para = para[m.end():].strip()
            if not para:
                continue
        n = len(para.split())
        if n > words * 1.6:       # very long paragraph: cut by sentences
            flush()
            cur, c = [], 0
            for s in re.split(r"(?<=[.!?])\s+|\n", para):
                k = len(s.split())
                if c + k > words and cur:
                    buf, count = cur, c
                    flush()
                    cur, c = [], 0
                cur.append(s)
                c += k
            buf, count = cur, c
            flush()
            continue
        if count + n > words and buf:
            flush()
        buf.append(para)
        count += n
    flush()
    return [(h, t) for h, t in out if t]


class Store:
    def __init__(self, home=None):
        self.home = Path(home).expanduser() if home else HOME
        self.home.mkdir(parents=True, exist_ok=True)
        try:
            os.chmod(self.home, 0o700)
        except OSError:
            pass
        self.db = sqlite3.connect(str(self.home / "recall.db"), timeout=10)
        self.db.row_factory = sqlite3.Row
        self.db.execute("PRAGMA journal_mode=WAL")
        self.db.execute("PRAGMA synchronous=NORMAL")
        self.db.executescript(SCHEMA)
        self._migrate_usage_columns()
        self.db.commit()
        self._aliases = None

    def _migrate_usage_columns(self):
        cols = {r[1] for r in self.db.execute("PRAGMA table_info(docs)")}
        if "uses" not in cols:
            self.db.execute("ALTER TABLE docs ADD COLUMN uses INTEGER DEFAULT 0")
        if "last_used" not in cols:
            self.db.execute("ALTER TABLE docs ADD COLUMN last_used REAL")
        self.db.execute("CREATE INDEX IF NOT EXISTS docs_uses ON docs(uses, last_used)")

    # ------------------------------------------------------------------ meta / generation
    def _gen(self):
        r = self.db.execute("SELECT v FROM meta WHERE k='gen'").fetchone()
        return int(r[0]) if r else 0

    def _bump(self):
        self.db.execute("INSERT INTO meta VALUES('gen','1') ON CONFLICT(k) DO UPDATE SET v=CAST(v AS INTEGER)+1")

    # ------------------------------------------------------------------ write
    def add(self, text, id=None, source="manual", kind="note", project="", title=None, tags="",
            status="active", tool="", mtime=0.0, size=0, commit=True):
        """-> (doc_id, state) with state in new | updated | dup | empty."""
        text, redactions = privacy.redact(text or "")
        text = text.strip()
        if not text:
            return None, "empty"
        h = hashlib.sha1(text.encode()).hexdigest()
        dup = self.db.execute("SELECT id FROM docs WHERE hash=? AND status='active' AND id!=?",
                              (h, id or "")).fetchone()
        if dup and kind != "file":
            return dup["id"], "dup"
        if not id:
            id = f"{kind}:{h[:12]}"
        old = self.db.execute("SELECT hash FROM docs WHERE id=?", (id,)).fetchone()
        if old and old["hash"] == h:
            self.db.execute("UPDATE docs SET status=?, mtime=?, size=? WHERE id=?", (status, mtime, size, id))
            if commit:
                self.db.commit()
            return id, "same"
        lang = detect(text)
        title = (title or self._title(text, id)).strip()[:120]
        now = time.time()
        if old:
            self._drop_chunks(id)
        self.db.execute(
            "INSERT INTO docs(id,title,source,kind,project,tags,lang,status,hash,tokens,mtime,size,created,updated,tool,text,uses,last_used)"
            " VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?, ?,0,NULL) ON CONFLICT(id) DO UPDATE SET title=excluded.title,"
            "source=excluded.source,kind=excluded.kind,project=excluded.project,tags=excluded.tags,lang=excluded.lang,"
            "status=excluded.status,hash=excluded.hash,tokens=excluded.tokens,mtime=excluded.mtime,size=excluded.size,"
            "updated=excluded.updated,tool=excluded.tool,text=excluded.text",
            (id, title, source, kind, project, tags, lang, status, h, est_tokens(text), mtime, size, now, now, tool, text))
        ttoks = " ".join(tokenize(title + " " + project + " " + tags, lang))
        for n, (head, chunk) in enumerate(split_chunks(text)):
            cur = self.db.execute("INSERT INTO chunks(doc,n,head,text) VALUES(?,?,?,?)", (id, n, head, chunk))
            body = " ".join(tokenize(head + " " + chunk, lang))
            self.db.execute("INSERT INTO fts(rowid,title,body) VALUES(?,?,?)", (cur.lastrowid, ttoks, body))
        self._bump()
        if commit:
            self.db.commit()
        return id, "updated" if old else "new"

    @staticmethod
    def _title(text, id):
        m = re.search(r"^#\s+(.+)$", text, re.M)
        if m:
            return m.group(1)
        if id and id.startswith("file:"):
            return Path(id[5:]).stem
        return " ".join(text.split()[:8])

    def _drop_chunks(self, id):
        ids = [r[0] for r in self.db.execute("SELECT id FROM chunks WHERE doc=?", (id,))]
        self.db.executemany("DELETE FROM fts WHERE rowid=?", [(i,) for i in ids])
        self.db.execute("DELETE FROM chunks WHERE doc=?", (id,))

    def forget(self, id):
        if not self.db.execute("SELECT 1 FROM docs WHERE id=?", (id,)).fetchone():
            return False
        self._drop_chunks(id)
        self.db.execute("DELETE FROM docs WHERE id=?", (id,))
        self._bump()
        self.db.commit()
        return True

    def correct(self, old_id, new_text, **kw):
        """Replace a wrong memory: the old one is kept as history (status=superseded), never served."""
        old = self.db.execute("SELECT * FROM docs WHERE id=?", (old_id,)).fetchone()
        if not old:
            return None
        kw.setdefault("kind", old["kind"])
        kw.setdefault("project", old["project"])
        kw.setdefault("title", old["title"])
        new_id, state = self.add(new_text, commit=False, **kw)
        if new_id and new_id != old_id:
            self.db.execute("UPDATE docs SET status='superseded' WHERE id=?", (old_id,))
            self.db.execute("UPDATE docs SET replaces=? WHERE id=?", (old_id, new_id))
            self._bump()
        self.db.commit()
        return new_id

    # ------------------------------------------------------------------ vault indexing
    def index_dir(self, path, exts=(".md", ".txt"), prune=True):
        """Incremental: unchanged files are skipped by mtime+size. Secrets/private notes never enter."""
        root = Path(path).expanduser().resolve()
        stats = dict(new=0, updated=0, same=0, private=0, sensitive=0, removed=0)
        seen = set()
        for f in sorted(root.rglob("*")):
            rel = f.relative_to(root).parts
            if not f.is_file() or f.suffix.lower() not in exts or any(p.startswith(".") for p in rel):
                continue
            if privacy.sensitive_path(rel[:-1]):
                stats["sensitive"] += 1
                continue
            fid = f"file:{f}"
            st = f.stat()
            row = self.db.execute("SELECT mtime,size FROM docs WHERE id=?", (fid,)).fetchone()
            if row and row["mtime"] == st.st_mtime and row["size"] == st.st_size:
                seen.add(fid)
                stats["same"] += 1
                continue
            try:
                raw = f.read_text(errors="ignore")
            except OSError:
                continue
            meta, body = privacy.frontmatter(raw)
            if privacy.is_private(meta):
                stats["private"] += 1
                continue
            status = "retired" if privacy.is_retired(meta) else "active"
            project = meta.get("project", "") or (rel[0] if len(rel) > 1 else "")
            _, state = self.add(body, id=fid, source=str(f), kind="file", project=project,
                                title=meta.get("title") or f.stem, tags=meta.get("tags", ""),
                                status=status, mtime=st.st_mtime, size=st.st_size, commit=False)
            seen.add(fid)
            stats[state if state in stats else "same"] += 1
        if prune:
            prefix = f"file:{root}/"
            for r in self.db.execute("SELECT id FROM docs WHERE kind='file' AND id LIKE ?", (prefix + "%",)).fetchall():
                if r["id"] not in seen:
                    self._drop_chunks(r["id"])
                    self.db.execute("DELETE FROM docs WHERE id=?", (r["id"],))
                    stats["removed"] += 1
        if stats["removed"]:
            self._bump()
        self.db.commit()
        return stats

    # ------------------------------------------------------------------ search
    def aliases(self):
        if self._aliases is None:
            p = self.home / "aliases.json"
            try:
                raw = json.loads(p.read_text()) if p.exists() else {}
            except (OSError, ValueError):
                raw = {}
            self._aliases = {fold(k.lower()): [fold(x.lower()) for x in v] for k, v in raw.items()}
        return self._aliases

    def _groups(self, query):
        gs = groups(query)
        al = self.aliases()
        if al:
            extra = []
            for w in re.findall(r"\w+", query):
                for a in al.get(fold(w.lower()), []):
                    extra.append(tuple(dict.fromkeys((norm(a, "tr"), norm(a, "en")))))
            # an alias is an alternative for the same concept: merge into one group
            if extra:
                gs = gs + [tuple(v for e in extra for v in e)]
        return gs

    def _vocab_fix(self, gs):
        """Typo tolerance: replace unknown terms by the closest indexed term."""
        self.db.execute("CREATE VIRTUAL TABLE IF NOT EXISTS vocab USING fts5vocab(fts, 'row')")
        vocab = None
        fixed, changed = [], False
        for g in gs:
            known = any(self.db.execute("SELECT 1 FROM vocab WHERE term=?", (v,)).fetchone() for v in g)
            if known or len(g[0]) < 4:
                fixed.append(g)
                continue
            if vocab is None:
                vocab = [r[0] for r in self.db.execute("SELECT term FROM vocab")]
            near = get_close_matches(g[0], vocab, n=2, cutoff=0.8)
            fixed.append(tuple(dict.fromkeys(g + tuple(near))))
            changed = changed or bool(near)
        return fixed, changed

    def _run(self, gs, limit, project, strict, kinds):
        if strict:
            match = " AND ".join("(" + " OR ".join(f'"{v}"' for v in g) + ")" for g in gs)
        else:
            match = " OR ".join(f'"{v}"' for g in gs for v in g)
        sql = ("SELECT c.id cid, c.doc, c.head, c.text, f.body, bm25(fts, 4.0, 1.0) s, "
               "d.title, d.source, d.kind, d.project, d.updated, d.tokens, d.tool, d.uses "
               "FROM fts f JOIN chunks c ON c.id=f.rowid JOIN docs d ON d.id=c.doc "
               "WHERE fts MATCH ? AND d.status='active'")
        args: list = [match]
        if project:
            sql += " AND d.project=?"
            args.append(project)
        if kinds:
            sql += " AND d.kind IN (%s)" % ",".join("?" * len(kinds))
            args += list(kinds)
        sql += " ORDER BY s LIMIT ?"
        args.append(max(limit * 10, 40))  # type: ignore
        try:
            return self.db.execute(sql, args).fetchall()
        except sqlite3.OperationalError:
            return []

    def search(self, query, limit=5, project=None, strict=False, kinds=None, min_coverage=0.0, tool=""):
        """-> list of hits (dicts) sorted best-first. One hit per note, near-duplicates removed."""
        t0 = time.time()
        key = hashlib.sha1(json.dumps([query.lower().split(), limit, project, strict, kinds, min_coverage],
                                      sort_keys=True).encode()).hexdigest()
        gen = self._gen()
        row = self.db.execute("SELECT val FROM cache WHERE key=? AND gen=?", (key, gen)).fetchone()
        if row:
            hits = json.loads(row["val"])
            self._log(tool, "search", query, hits, 1, t0)
            return hits
        gs = self._groups(query)
        if not gs:
            return []
        rows = self._run(gs, limit, project, strict, kinds)
        if not rows:
            gs2, changed = self._vocab_fix(gs)
            if changed:
                gs, rows = gs2, self._run(gs2, limit, project, strict, kinds)
        hits = self._rank(rows, gs, limit, min_coverage)
        self.db.execute("DELETE FROM cache WHERE gen<?", (gen,))
        self.db.execute("INSERT OR REPLACE INTO cache VALUES(?,?,?,?)",
                        (key, gen, json.dumps(hits, ensure_ascii=False), time.time()))
        self._log(tool, "search", query, hits, 0, t0)
        return hits

    def _rank(self, rows, gs, limit, min_coverage):
        now = time.time()
        best, seen_sig = {}, []
        for r in rows:
            body = set(r["body"].split())
            cov = sum(1 for g in gs if body.intersection(g)) / len(gs)
            if cov < min_coverage:
                continue
            fresh = 1.0 + 0.15 / (1.0 + (now - r["updated"]) / 2592000.0)     # <=15% boost for recent notes
            weight = 0.85 if r["kind"] == "turn" else 1.0                      # curated notes beat auto-saved turns
            uses = r["uses"] or 0
            popularity = 1.0 + 0.10 * (uses / (uses + 3.0))                    # <=10% boost for repeatedly retrieved notes
            score = -r["s"] * (0.4 + 0.6 * cov) * fresh * weight * popularity
            cur = best.get(r["doc"])
            if cur is None or score > cur["score"]:
                best[r["doc"]] = dict(id=r["doc"], score=round(score, 4), coverage=round(cov, 2), title=r["title"],
                                      head=r["head"], text=r["text"], source=r["source"], kind=r["kind"],
                                      project=r["project"], tool=r["tool"], doc_tokens=r["tokens"], uses=uses,
                                      _sig=set(r["body"].split()))
        hits = sorted(best.values(), key=lambda h: -h["score"])
        out = []
        top = hits[0]["score"] if hits else 0
        for h in hits:
            if h["score"] < top * 0.3:
                break
            if any(len(h["_sig"] & s) / max(1, len(h["_sig"] | s)) > 0.8 for s in seen_sig):
                continue                                   # near-duplicate of a better hit
            seen_sig.append(h["_sig"])
            out.append({k: v for k, v in h.items() if k != "_sig"})
            if len(out) >= limit:
                break
        return out

    # ------------------------------------------------------------------ misc
    def _touch(self, ids):
        """Record real retrieval use: uses+=1 and last_used=now for each delivered doc."""
        ids = list(dict.fromkeys(ids))
        if not ids:
            return
        now = time.time()
        self.db.executemany("UPDATE docs SET uses=COALESCE(uses,0)+1, last_used=? WHERE id=?",
                            [(now, i) for i in ids])
        self.db.commit()

    def get(self, id, count_use=True):
        r = self.db.execute("SELECT * FROM docs WHERE id=?", (id,)).fetchone()
        if not r:
            return None
        d = dict(r)
        if count_use:
            self._touch([id])
            d["uses"] = (d.get("uses") or 0) + 1
            d["last_used"] = time.time()
        return d

    def recent(self, project=None, limit=5, kinds=None, min_uses=None):
        sql, args = "SELECT * FROM docs WHERE status='active'", []  # type: (str, list)
        if project:
            sql += " AND project=?"
            args.append(project)
        if kinds:
            sql += " AND kind IN (%s)" % ",".join("?" * len(kinds))
            args += list(kinds)
        if min_uses is not None:
            sql += " AND COALESCE(uses,0)>=?"
            args.append(min_uses)
        sql += " ORDER BY updated DESC LIMIT ?"
        args.append(limit)
        return [dict(r) for r in self.db.execute(sql, args)]

    def once(self, key):
        """Idempotency ledger for hooks: True the first time a key is seen."""
        cur = self.db.execute("INSERT OR IGNORE INTO ledger VALUES(?,?)", (key, time.time()))
        self.db.commit()
        return cur.rowcount == 1

    def _log(self, tool, kind, q, hits, cached, t0, out_tokens=None):
        full = sum(h["doc_tokens"] for h in hits)
        out = out_tokens if out_tokens is not None else sum(est_tokens(h["text"]) for h in hits)
        self.db.execute("INSERT INTO events VALUES(?,?,?,?,?,?,?,?,?)",
                        (time.time(), tool or "", kind, q[:200], len(hits), out, full, cached,
                         (time.time() - t0) * 1000))
        self.db.commit()

    def log_context(self, tool, query, hits, delivered_tokens, t0):
        self._log(tool, "context", query, hits, 0, t0, out_tokens=delivered_tokens)

    def stats(self):
        q = lambda s, *a: self.db.execute(s, a).fetchone()[0]
        ev = self.db.execute("SELECT COUNT(*), COALESCE(SUM(out_tokens),0), COALESCE(SUM(full_tokens),0), "
                             "COALESCE(SUM(cached),0), COALESCE(AVG(ms),0) FROM events WHERE kind='context'").fetchone()
        n, out, full, cached, avg_ms = ev
        se = self.db.execute("SELECT COUNT(*), COALESCE(SUM(cached),0), COALESCE(AVG(ms),0) FROM events "
                             "WHERE kind='search'").fetchone()
        top = [dict(r) for r in self.db.execute(
            "SELECT id, title, kind, project, COALESCE(uses,0) AS uses, last_used FROM docs "
            "WHERE status='active' ORDER BY COALESCE(uses,0) DESC, updated DESC LIMIT 5")]
        return {
            "docs": q("SELECT COUNT(*) FROM docs WHERE status='active'"),
            "retired": q("SELECT COUNT(*) FROM docs WHERE status!='active'"),
            "chunks": q("SELECT COUNT(*) FROM chunks"),
            "by_kind": {r[0]: r[1] for r in self.db.execute("SELECT kind, COUNT(*) FROM docs GROUP BY kind")},
            "by_tool": {(r[0] or "-"): r[1] for r in self.db.execute("SELECT tool, COUNT(*) FROM docs GROUP BY tool")},
            "searches": se[0], "search_cache_hits": se[1], "search_avg_ms": round(se[2], 2),
            "contexts": n, "tokens_delivered": out, "tokens_if_full_notes": full,
            "tokens_saved": max(0, full - out),
            "saved_percent": round((full - out) / full * 100, 1) if full else 0.0,
            "db_mb": round(os.path.getsize(self.home / "recall.db") / 1e6, 2),
            "never_used": q("SELECT COUNT(*) FROM docs WHERE status='active' AND COALESCE(uses,0)=0"),
            "used_once_plus": q("SELECT COUNT(*) FROM docs WHERE status='active' AND COALESCE(uses,0)>=1"),
            "top_used": top,
        }

    def prune(self, days=90):
        """Housekeeping: drop old events/ledger rows, stale cache, then compact the file."""
        cut = time.time() - days * 86400
        n = self.db.execute("DELETE FROM events WHERE ts<?", (cut,)).rowcount
        n += self.db.execute("DELETE FROM ledger WHERE ts<?", (cut,)).rowcount
        n += self.db.execute("DELETE FROM cache WHERE gen<?", (self._gen(),)).rowcount
        self.db.execute("INSERT INTO fts(fts) VALUES('optimize')")
        self.db.commit()
        self.db.execute("VACUUM")
        return n

    def clean_candidates(self, days=90, never_used=True, min_uses=0, kinds=None):
        """Docs eligible for clean: never (or rarely) retrieved and older than `days`.

        Safety: vault `file` docs and superseded history are never eligible.
        """
        cut = time.time() - days * 86400
        sql = ("SELECT id, title, kind, project, COALESCE(uses,0) AS uses, created, updated, last_used "
               "FROM docs WHERE status='active' AND kind!='file' AND COALESCE(created,updated)< ? "
               "AND COALESCE(uses,0) <= ?")
        args: list = [cut, min_uses]
        if kinds:
            sql += " AND kind IN (%s)" % ",".join("?" * len(kinds))
            args += list(kinds)
        if never_used:
            sql += " AND COALESCE(uses,0)=0"
        sql += " ORDER BY COALESCE(last_used, updated) ASC, id"
        return [dict(r) for r in self.db.execute(sql, args)]

    def clean(self, days=90, never_used=True, min_uses=0, kinds=None, execute=False):
        """Delete saved-but-never-usefully-retrieved docs. Dry-run unless execute=True."""
        rows = self.clean_candidates(days=days, never_used=never_used, min_uses=min_uses, kinds=kinds)
        n = 0
        if execute and rows:
            for r in rows:
                self._drop_chunks(r["id"])
                cur = self.db.execute("DELETE FROM docs WHERE id=?", (r["id"],))
                n += max(cur.rowcount, 0)
            if n:
                self._bump()
                self.db.execute("INSERT INTO fts(fts) VALUES('optimize')")
            self.db.commit()
            if n:
                self.db.execute("VACUUM")
        return {"candidates": len(rows), "deleted": n, "rows": rows}

    def close(self):
        self.db.close()
