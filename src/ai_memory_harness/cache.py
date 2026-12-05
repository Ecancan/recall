"""Shared SQLite query cache + token optimizer."""
import hashlib
import json
import re
import sqlite3
import time


class Cache:
    def __init__(self, db_path: str = ":memory:", ttl: int = 86400):
        self.ttl = ttl
        self.conn = sqlite3.connect(db_path)
        self.conn.execute("""CREATE TABLE IF NOT EXISTS cache (
            key TEXT PRIMARY KEY, response TEXT, hits INTEGER DEFAULT 0, created REAL)""")
        self.hits = self.misses = 0

    @staticmethod
    def _key(query: str, params=None) -> str:
        norm = " ".join(query.lower().split())
        return hashlib.sha1((norm + json.dumps(params or {}, sort_keys=True)).encode()).hexdigest()

    def get(self, query: str, params=None):
        k = self._key(query, params)
        row = self.conn.execute("SELECT response, created FROM cache WHERE key=?", (k,)).fetchone()
        if row and time.time() - row[1] < self.ttl:
            self.conn.execute("UPDATE cache SET hits = hits + 1 WHERE key=?", (k,))
            self.conn.commit()
            self.hits += 1
            return json.loads(row[0])
        self.misses += 1
        return None

    def set(self, query: str, response, params=None):
        self.conn.execute("INSERT OR REPLACE INTO cache VALUES (?,?,0,?)",
                          (self._key(query, params), json.dumps(response), time.time()))
        self.conn.commit()

    def invalidate(self):
        """Called whenever memory changes so stale results are never served."""
        self.conn.execute("DELETE FROM cache WHERE 1=1")
        self.conn.commit()

    clear = invalidate

    def stats(self):
        total, hits = self.conn.execute(
            "SELECT COUNT(*), COALESCE(SUM(hits),0) FROM cache").fetchone()
        return {"entries": total, "stored_hits": hits,
                "session_hits": self.hits, "session_misses": self.misses}


def estimate_tokens(text: str) -> int:
    """Cheap estimate: ~4 chars/token for mixed TR/EN."""
    return max(1, len(text) // 4)


class TokenOptimizer:
    def compress_text(self, text: str, target_tokens: int = 500) -> str:
        seen, lines = set(), []
        for line in text.splitlines():  # whitespace + duplicate-line removal
            line = re.sub(r"\s+", " ", line).strip()
            if line and line.lower() not in seen:
                seen.add(line.lower())
                lines.append(line)
        out, sents = [], set()
        for s in re.split(r"(?<=[.!?])\s+", " ".join(lines)):  # duplicate-sentence removal
            if s.lower() not in sents:
                sents.add(s.lower())
                out.append(s)
        result = " ".join(out)
        limit = target_tokens * 4  # hard budget at a word boundary
        if len(result) > limit:
            result = result[:limit].rsplit(" ", 1)[0] + " …"
        return result

    def build_context(self, results, budget_tokens: int = 400) -> str:
        """Pack search results into a compact block within a token budget."""
        parts, used = [], 0
        for r in results:
            line = f"[{r['id']}] {self.compress_text(r['content'], 120)}"
            t = estimate_tokens(line)
            if used + t > budget_tokens:
                break
            parts.append(line)
            used += t
        return "\n".join(parts)

    def calculate_savings(self, original: str, compressed: str):
        o, c = estimate_tokens(original), estimate_tokens(compressed)
        return {"original_tokens": o, "compressed_tokens": c,
                "savings_percent": round((o - c) / o * 100, 1) if o else 0.0}
