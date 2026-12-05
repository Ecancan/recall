"""Okapi BM25 over a persistent SQLite store. Zero external deps."""
import json
import math
import sqlite3
import time
from collections import Counter

from .language import LanguageDetector, tokenize


class UniversalBM25:
    def __init__(self, db_path: str = ":memory:", k1: float = 1.5, b: float = 0.75):
        self.k1, self.b = k1, b
        self.detector = LanguageDetector()
        self.conn = sqlite3.connect(db_path)
        self.conn.execute("""CREATE TABLE IF NOT EXISTS docs (
            id TEXT PRIMARY KEY, content TEXT, lang TEXT, tokens TEXT,
            length INTEGER, source TEXT, created REAL)""")
        self._load()

    def _load(self):
        self.docs, self.df = {}, Counter()
        for doc_id, content, lang, tokens, length, source in self.conn.execute(
                "SELECT id, content, lang, tokens, length, source FROM docs"):
            tf = Counter(json.loads(tokens))
            self.docs[doc_id] = {"content": content, "lang": lang, "tf": tf,
                                 "length": length, "source": source}
            self.df.update(tf.keys())

    @property
    def documents(self):
        return list(self.docs)

    @property
    def avg_len(self):
        return sum(d["length"] for d in self.docs.values()) / len(self.docs) if self.docs else 0

    def add_document(self, doc_id: str, content: str, lang: str = "auto", source: str = ""):
        if lang == "auto":
            lang = self.detector.detect(content)
        if doc_id in self.docs:
            self.df.subtract(self.docs[doc_id]["tf"].keys())
        toks = tokenize(content, lang)
        tf = Counter(toks)
        self.docs[doc_id] = {"content": content, "lang": lang, "tf": tf,
                             "length": len(toks), "source": source}
        self.df.update(tf.keys())
        self.conn.execute("INSERT OR REPLACE INTO docs VALUES (?,?,?,?,?,?,?)",
                          (doc_id, content, lang, json.dumps(toks), len(toks), source, time.time()))
        self.conn.commit()
        return doc_id

    @staticmethod
    def _query_tokens(query: str, lang: str):
        if lang != "auto":
            return set(tokenize(query, lang))
        # Short queries are ambiguous: union TR + EN + generic analyses.
        return set(tokenize(query, "tr")) | set(tokenize(query, "en")) | set(tokenize(query, "xx"))

    def search(self, query: str, lang: str = "auto", limit: int = 10):
        q = self._query_tokens(query, lang)
        n, avg = len(self.docs), self.avg_len or 1
        scored = []
        for doc_id, d in self.docs.items():
            s = 0.0
            for t in q:
                tf = d["tf"].get(t, 0)
                if tf:
                    df = self.df[t]
                    idf = math.log((n - df + 0.5) / (df + 0.5) + 1.0)
                    s += idf * tf * (self.k1 + 1) / (
                        tf + self.k1 * (1 - self.b + self.b * d["length"] / avg))
            if s > 0:
                scored.append((s, doc_id))
        scored.sort(reverse=True)
        out = []
        for s, doc_id in scored[:limit]:
            d = self.docs[doc_id]
            c = d["content"]
            out.append({"id": doc_id, "score": round(s, 4), "lang": d["lang"], "source": d["source"],
                        "content": c if len(c) <= 300 else c[:300] + "..."})
        return out
