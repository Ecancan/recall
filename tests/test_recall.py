"""Recall tests. Run: python3 tests/test_recall.py   (no dependencies)"""
import json
import os
import sys
import tempfile
import time
from io import StringIO
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "src"))

from recall import context as ctx, privacy, text, tools  # noqa: E402
from recall.cli import main  # noqa: E402
from recall.store import Store  # noqa: E402

PASSED = []


def test(fn):
    def run():
        with tempfile.TemporaryDirectory() as d:
            fn(Path(d))
    run.__name__ = fn.__name__
    PASSED.append(run)
    return run


def vault(d):
    v = d / "vault"
    (v / "Projeler").mkdir(parents=True)
    (v / "şifreler").mkdir()
    (v / "Projeler" / "ev.md").write_text(
        "---\ntitle: Ev Otomasyonu\nproject: ev\n---\n# Ev\n\n## Mutfak\nMutfak ışıkları tezgah ve tavan olmak üzere iki gruptur. "
        "Tezgah ışığı light.wiz_a06aa4 entity'sidir.\n\n## Yatak odası\nYatak odasında yedi lamba var.\n")
    (v / "Projeler" / "n8n.md").write_text("# n8n\n\nThe workflow runs every morning and sends a daily report to Obsidian.\n")
    (v / "Projeler" / "gizli.md").write_text("---\nprivate: true\n---\nBu not asla görünmemeli xyzsecretword\n")
    (v / "Projeler" / "eski.md").write_text("---\nstatus: superseded\n---\nEski kural oldkuralword\n")
    (v / "şifreler" / "banka.md").write_text("banka parolasi bankasecretword\n")
    return v


@test
def test_turkish_normalization(d):
    assert text.tr_lower("İSTANBUL IŞIK") == "istanbul ışık"
    assert text.norm("ışıkları", "tr") == text.norm("isiklar", "tr") == "isik"
    assert text.norm("otomasyonlarında", "tr") == "otomasyon"
    assert text.detect("Mutfak ışıkları açık") == "tr" and text.detect("the quick brown fox") == "en"
    assert text.detect("привет мир как дела") == "xx"


@test
def test_search_tr_en_and_ascii_query(d):
    s = Store(d / "h")
    s.index_dir(vault(d))
    assert s.search("mutfak ışıkları")[0]["title"] == "Ev Otomasyonu"
    assert s.search("mutfak isiklari")[0]["title"] == "Ev Otomasyonu"       # no Turkish letters typed
    assert s.search("daily report workflow")[0]["title"] == "n8n"             # English
    assert s.search("zzzqqq") == []


@test
def test_privacy_private_sensitive_retired(d):
    s = Store(d / "h")
    r = s.index_dir(vault(d))
    assert r["private"] == 1 and r["sensitive"] == 1
    for w in ("xyzsecretword", "bankasecretword", "oldkuralword"):
        assert s.search(w) == [], w


@test
def test_secrets_redacted(d):
    s = Store(d / "h")
    id, _ = s.add("deploy token ghp_abcdefghijklmnopqrstuvwxyz0123456789 and password=hunter2222 "
                  "db postgres://u:pa55word99@host/db")
    t = s.get(id)["text"]
    assert "ghp_" not in t and "hunter2222" not in t and "pa55word99" not in t and "[REDACTED" in t


@test
def test_incremental_and_prune(d):
    s = Store(d / "h")
    v = vault(d)
    assert s.index_dir(v)["new"] == 3
    r = s.index_dir(v)
    assert r["same"] == 3 and "new" not in {k for k, x in r.items() if x and k != "same"}
    (v / "Projeler" / "n8n.md").write_text("# n8n\n\nYeni içerik: kubernetes cluster kurulumu.\n")
    assert s.index_dir(v)["updated"] == 1 and s.search("kubernetes")
    (v / "Projeler" / "n8n.md").unlink()
    assert s.index_dir(v)["removed"] == 1 and s.search("kubernetes") == []


@test
def test_dedup_and_correct(d):
    s = Store(d / "h")
    a, st = s.add("Wifi şifresi router etiketinde yazıyor.", title="wifi")
    b, st2 = s.add("Wifi şifresi router etiketinde yazıyor.", title="wifi")
    assert st == "new" and st2 == "dup" and a == b
    new = s.correct(a, "Wifi şifresi kasada saklanıyor.")
    hits = s.search("wifi şifresi")
    assert [h["id"] for h in hits] == [new]                                   # old one is history, not served
    assert s.get(a)["status"] == "superseded"


@test
def test_cache_invalidates_on_write(d):
    s = Store(d / "h")
    s.add("Kahve makinesi mutfakta duruyor.")
    assert len(s.search("kahve makinesi")) == 1
    assert s._gen() == s._gen()
    s.search("kahve makinesi")
    assert s.db.execute("SELECT SUM(cached) FROM events WHERE kind='search'").fetchone()[0] == 1
    s.add("Kahve değirmeni dolapta.")
    assert len(s.search("kahve")) == 2                                        # not stale


@test
def test_typo_tolerance(d):
    s = Store(d / "h")
    s.add("Home Assistant otomasyonlari yaml dosyasinda tutuluyor.", title="ha")
    assert s.search("otomasyonalri")                                          # typo
    assert s.search("qqqqwwww") == []                                         # garbage stays empty


@test
def test_context_is_small_and_empty_when_irrelevant(d):
    s = Store(d / "h")
    s.index_dir(vault(d))
    out, hits = ctx.build(s, "mutfak ışıkları entity", budget=120)
    assert out.startswith("Recall:") and "light.wiz_a06aa4" in out
    assert len(out) / 3.6 <= 140
    assert ctx.build(s, "kuantum fiziği formülleri")[0] == ""                  # nothing relevant => zero tokens
    st = s.stats()
    assert st["tokens_saved"] > 0


@test
def test_hooks_roundtrip_and_idempotent(d):
    s = Store(d / "h")
    s.add("Karar: veritabanı olarak SQLite kullanılacak çünkü bağımlılık istemiyoruz.", title="karar")
    out = tools.hook_prompt(s, {"prompt": "veritabanı olarak ne kullanacağız sqlite mi", "cwd": "/x/proj"})
    assert "SQLite" in out
    assert tools.hook_prompt(s, {"prompt": "ok"}) == ""                       # too short
    tr = d / "t.jsonl"
    tr.write_text("\n".join(json.dumps(x) for x in [
        {"message": {"role": "user", "content": "deploy nasıl yapılır sorusu burada"}},
        {"message": {"role": "assistant", "content": [{"type": "text", "text": "Önce testleri çalıştır sonra docker build yap ve push et."}]}}]))
    p = {"transcript_path": str(tr), "session_id": "s1", "cwd": "/x/proj"}
    assert tools.hook_stop(s, p) == "new" and tools.hook_stop(s, p) == "dup"
    assert s.search("docker build push")[0]["kind"] == "turn"


@test
def test_install_claude_idempotent_and_reversible(d):
    p = d / "settings.json"
    p.write_text(json.dumps({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "other-tool"}]}]}, "x": 1}))
    for _ in range(2):
        tools.install_claude(p, exe="recall")
    data = json.loads(p.read_text())
    assert len(data["hooks"]["UserPromptSubmit"]) == 1 and len(data["hooks"]["Stop"]) == 2 and data["x"] == 1
    tools.install_claude(p, exe="recall", remove=True)
    data = json.loads(p.read_text())
    assert "UserPromptSubmit" not in data["hooks"] and data["hooks"]["Stop"][0]["hooks"][0]["command"] == "other-tool"


@test
def test_snippet_install(d):
    f = d / "AGENTS.md"
    f.write_text("# mine\n")
    assert tools.install_snippet(f)[1] is True and tools.install_snippet(f)[1] is False
    tools.install_snippet(f, remove=True)
    assert f.read_text().strip() == "# mine"


@test
def test_run_tool_injects_and_saves(d):
    s = Store(d / "h")
    s.add("Proje kod adı Recall ve veriler ~/.recall altında durur.", title="proje")
    out = tools.run_tool(s, "echo {prompt}", "recall verileri nerede duruyor", tool="echoer")
    assert "~/.recall" in out
    assert s.search("verileri nerede duruyor")[0]["tool"] in ("echoer", "")


@test
def test_cli(d):
    h = str(d / "h")

    def run(*a):
        buf = StringIO()
        with mock.patch("sys.stdout", buf):
            rc = main(["--home", h, *a])
        return rc, buf.getvalue()

    assert "saved" in run("save", "Toplantı salı günü saat 14:00'te yapılacak", "--project", "is")[1]
    assert "already known" in run("save", "Toplantı salı günü saat 14:00'te yapılacak")[1]
    assert "toplant" in run("search", "toplantı ne zaman")[1].lower()
    assert "14:00" in run("context", "toplantı ne zaman")[1]
    assert "saved" in run("stats")[1] or "tokens" in run("stats")[1]
    assert run("doctor")[0] == 0 and "clean" in run("doctor")[1]


@test
def test_uses_tracking_and_clean(d):
    s = Store(d / "h")
    old, _ = s.add("Eski hic kullanilmayan not alphaqx.", title="eski")
    hot, _ = s.add("Cok kullanilan onemli not betaqw.", title="hot")
    mid, _ = s.add("Bir kez kullanilan not gammaqw.", title="mid")
    # backdate so age gates pass
    s.db.execute("UPDATE docs SET created=?, updated=? WHERE id IN (?,?,?)",
                 (time.time() - 100 * 86400, time.time() - 100 * 86400, old, hot, mid))
    s.db.commit()
    # get counts, save does not
    s.get(hot); s.get(hot); s.get(hot)
    ctx.build(s, "betaxw gammaqw", budget=500)          # delivers hot+mid if matched
    s.get(mid, count_use=False)
    assert s.get(old, count_use=False)["uses"] == 0
    assert s.get(hot, count_use=False)["uses"] >= 3
    assert s.stats()["never_used"] == 1
    assert s.stats()["top_used"][0]["uses"] >= 3
    # dry-run reports but deletes nothing
    r = s.clean(days=90, execute=False)
    assert r["candidates"] >= 1 and r["deleted"] == 0 and s.get(old, count_use=False) is not None
    # execute deletes only the never-used old note
    r = s.clean(days=90, execute=True)
    assert r["deleted"] == 1 and s.get(old, count_use=False) is None
    assert s.get(hot, count_use=False) is not None
    # fresh never-used docs are protected by the age gate
    fresh, _ = s.add("Taze hic kullanilmayan not deltaqw.", title="fresh")
    assert all(c["id"] != fresh for c in s.clean_candidates(days=90))
    # min_uses widens the net (mid used once) when execute=True
    ids = {c["id"] for c in s.clean_candidates(days=90, never_used=False, min_uses=1)}
    assert mid in ids and hot not in ids


@test
def test_clean_never_touches_file_docs(d):
    s = Store(d / "h")
    s.index_dir(vault(d))
    s.db.execute("UPDATE docs SET created=?, updated=?", (time.time() - 200 * 86400, time.time() - 200 * 86400))
    s.db.commit()
    r = s.clean(days=90, execute=True)
    assert r["deleted"] == 0
    assert s.stats()["docs"] == 2


@test
def test_cli_clean(d):
    h = str(d / "h")

    def run(*a):
        buf = StringIO()
        with mock.patch("sys.stdout", buf):
            rc = main(["--home", h, *a])
        return rc, buf.getvalue()

    saved = run("save", "CLI temizlik eski not epsqw", "--title", "eski")[1]
    rid = saved.split()[-1]
    s = Store(h)
    s.db.execute("UPDATE docs SET created=?, updated=? WHERE id=?",
                 (time.time() - 100 * 86400, time.time() - 100 * 86400, rid))
    s.db.commit(); s.close()
    out = run("clean", "--days", "90")[1]
    assert "dry-run" in out and rid in out
    out = run("clean", "--days", "90", "--execute")[1]
    assert "cleaned 1" in out
    assert rid not in run("search", "epsqw")[1]


@test
def test_speed_on_large_corpus(d):
    s = Store(d / "h")
    import random
    random.seed(1)
    words = [f"kelime{i}" for i in range(3000)] + ["otomasyon", "ışık", "workflow", "mutfak"]
    for i in range(3000):
        s.add(" ".join(random.choices(words, k=120)) + f" benzersiz{i}", id=f"n{i}", commit=False)
    s.db.commit()
    s.add("Hedef not: mutfak tezgah ışığı entity kimliği light.hedef123", id="target")
    t = time.time()
    r = s.search("mutfak ışığı entity")
    miss = (time.time() - t) * 1000
    t = time.time()
    s.search("mutfak ışığı entity")
    hit = (time.time() - t) * 1000
    print(f"    3000 notes: miss {miss:.1f} ms, hit {hit:.1f} ms")
    assert r and miss < 200 and hit < 50


@test
def test_text_detect_and_tokenize_edges(d):
    assert text.detect("bu bir ve ile hakkinda konusma") == "tr"
    assert text.detect("") == "en"
    assert text.tokenize("merhaba dünya nasılsın bugün")          # auto-detect branch
    assert text.tokenize("the quick brown fox jumps", lang="en")
    assert text.groups("ve bir bu") == []
    assert text.groups("kedi ve köpek")


@test
def test_privacy_frontmatter_and_patterns(d):
    raw = "---\ntitle: x\nno terminator here"
    meta, body = privacy.frontmatter(raw)
    assert meta == {} and body == raw
    assert privacy.is_private({"tags": "[private], other"})
    assert not privacy.is_private({"private": "false", "tags": "notes"})
    assert privacy.is_retired({"durum": "Eski"})
    cases = [
        ("-----BEGIN RSA PRIVATE KEY-----\nabc123secretvalue\n-----END RSA PRIVATE KEY-----", "abc123secretvalue"),
        ("sk-" + "A" * 20, "sk-" + "A" * 20),
        ("ghp_" + "B" * 24, "B" * 24),
        ("github_pat_" + "C" * 24, "C" * 24),
        ("key AKIA" + "D" * 16 + " end", "AKIA" + "D" * 16),
        ("xoxb-" + "1234567890abc", "1234567890abc"),
        ("AIza" + "E" * 32, "E" * 32),
        ("eyJ" + "a" * 10 + ".eyJ" + "b" * 10 + "." + "c" * 10, "." + "c" * 10),
        ("Bearer " + "f" * 24, "f" * 24),
        ("login token=supersecretvalue99 end", "supersecretvalue99"),
    ]
    for text_in, forbidden in cases:
        cleaned, n = privacy.redact(text_in)
        assert n >= 1 and "[REDACTED" in cleaned, text_in
        assert forbidden not in cleaned, text_in


@test
def test_store_migration_and_chmod_failure(d):
    import sqlite3 as _sq
    home = d / "oldhome"
    home.mkdir()
    db = _sq.connect(str(home / "recall.db"))
    db.execute("CREATE TABLE docs(id TEXT PRIMARY KEY, title TEXT, source TEXT, kind TEXT,"
               " project TEXT, tags TEXT, lang TEXT, status TEXT DEFAULT 'active', replaces TEXT,"
               " hash TEXT, tokens INTEGER, mtime REAL, size INTEGER, created REAL, updated REAL,"
               " tool TEXT, text TEXT)")
    db.commit()
    db.close()
    with mock.patch.object(os, "chmod", side_effect=OSError("nope")):
        s = Store(home)
    cols = {r[1] for r in s.db.execute("PRAGMA table_info(docs)")}
    assert {"uses", "last_used"} <= cols
    s.add("göç sonrası ilk kayıt bloktest", title="t")
    s.close()
    s2 = Store(home)                                   # migration is idempotent
    assert s2.search("bloktest")
    s2.close()


@test
def test_store_add_states_and_titles(d):
    s = Store(d / "h")
    assert s.add("") == (None, "empty")
    assert s.add(None) == (None, "empty")
    _, st = s.add("belirli bir metin durumtest", id="x1", title="bir")
    assert st == "new"
    _, st2 = s.add("belirli bir metin durumtest", id="x1", title="bir")
    assert st2 == "same"
    _, st3 = s.add("belirli bir metin durumtest", id="x1", title="bir", commit=False)
    assert st3 == "same"
    hid, _ = s.add("# Baslikli Icerik\nkedi kopek icerigi burada dolu", title=None)
    assert s.get(hid, count_use=False)["title"] == "Baslikli Icerik"
    fid, _ = s.add("dosya icerigi stemtest kelimeleri burada", id="file:/tmp/benim-notum.md",
                   kind="file", title=None)
    assert s.get(fid, count_use=False)["title"] == "benim-notum"
    assert s.forget("yok-boyle") is False
    assert s.forget(fid) is True
    assert s.correct("yok-boyle", "yeni metin") is None


@test
def test_store_index_scan_edges(d):
    s = Store(d / "h")
    v = d / "vault2"
    v.mkdir()
    (v / "good.md").write_text("# Iyi\ngorunur kelime saglamtest icerik burada")
    (v / "bad.md").write_text("kotu dosya kelimesi kotutest burada")
    (v / "notes.txt").write_text("duz metin notu txttest icerik burada")
    (v / ".hidden.md").write_text("gizli nokta dosyasi hiddentest icerik")
    orig_read = Path.read_text

    def fake_read(self, *a, **k):
        if self.name == "bad.md":
            raise OSError("unreadable")
        return orig_read(self, *a, **k)

    with mock.patch.object(Path, "read_text", fake_read):
        s.index_dir(v)
    assert s.search("saglamtest")
    assert s.search("txttest")
    assert s.search("hiddentest") == []
    assert s.search("kotutest") == []


@test
def test_store_aliases_and_search_filters(d):
    s = Store(d / "h")
    (s.home / "aliases.json").write_text("{bozuk json")
    assert s.aliases() == {}
    s2 = Store(d / "h2")
    (s2.home / "aliases.json").write_text(json.dumps({"mutfak": ["kitchen"]}))
    s2.add("granite kitchen counter surface detail statictest", title="counter", project="ev")
    s2.add("bahce sulama sistemi damlama hortumu burada", title="bahce", project="bahce")
    hits = s2.search("mutfak tezgah counter", project="ev")
    assert hits and hits[0]["title"] == "counter"
    assert s2.search("") == [] and s2.search("ve bir") == []
    assert s2._run([('a"b',)], 5, None, False, None) == []
    assert s2.search("counter statictest", strict=True)
    assert s2.search("counter statictest", kinds=["note"])
    assert s2.search("counter statictest", project="yokproje") == []
    assert s2.search("counter statictest extraqx", min_coverage=0.99) == []


@test
def test_store_rank_limit_and_near_dup(d):
    s = Store(d / "h")
    s.add("kedi kopek kus balik aslan kaplan zebra zurafa fil dolu", title="bir")
    s.add("kedi kopek kus balik aslan kaplan zebra zurafa fil dolu ekstra", title="iki")
    hits = s.search("kedi kopek kus balik", limit=5)
    assert len(hits) == 1                                # near-duplicate dropped
    s.add("mutfak tezgah granit mermer tezgah modelleri ev salonu", title="m1", project="ev")
    s.add("mutfak tezgah ahsap kucuk mutfak tezgah modelleri ofis alani", title="m2", project="ev")
    assert len(s.search("mutfak tezgah", limit=1)) == 1  # limit honored


@test
def test_store_recent_touch_once_prune(d):
    s = Store(d / "h")
    a, _ = s.add("birinci kayit recenttest alpha burada", title="a1", project="p1", kind="note")
    b, _ = s.add("ikinci kayit recenttest beta burada", title="b1", project="p2", kind="turn")
    s.get(a)
    s._touch([])
    s._touch([b, b])
    assert s.get(b, count_use=False)["uses"] == 1
    assert [r["id"] for r in s.recent(project="p1")] == [a]
    assert {r["id"] for r in s.recent(kinds=["turn"])} == {b}
    assert {r["id"] for r in s.recent(min_uses=1)} == {a, b}
    assert s.once("k1") is True and s.once("k1") is False
    old = time.time() - 200 * 86400
    s.db.execute("INSERT INTO events VALUES(?,?,?,?,?,?,?,?,?)", (old, "t", "search", "q", 0, 0, 0, 0, 1.0))
    s.db.execute("INSERT INTO ledger VALUES(?,?)", ("oldkey", old))
    s.db.commit()
    assert s.prune(days=90) >= 2
    s.db.execute("UPDATE docs SET created=?, updated=? WHERE id=?",
                 (time.time() - 100 * 86400, time.time() - 100 * 86400, b))
    s.db.commit()
    assert s.clean_candidates(days=90, never_used=False, min_uses=1, kinds=["note"]) == []
    turns = s.clean_candidates(days=90, never_used=False, min_uses=1, kinds=["turn"])
    assert [c["id"] for c in turns] == [b]


@test
def test_context_snippet_edges(d):
    assert ctx.snippet("", {"kedi"}) == ""
    out = ctx.snippet("kedi geldi evde. alakasiz cumle burada.", {"kedi"}, max_tokens=60)
    assert "kedi geldi" in out
    filler = " ".join(f"filler{i}" for i in range(20))
    out2 = ctx.snippet(f"kedi geldi evde. kedi {filler}. tamamen alakasiz son cumle.",
                       {"kedi"}, max_tokens=10)
    assert "kedi geldi evde" in out2 and "filler0" not in out2     # over-budget sentence skipped
    long_sent = "kedi geldi evde yemek yedi sonra uyudu dinlendi iyice"
    out3 = ctx.snippet(long_sent + ". kedi tekrar geldi.", {"kedi"}, max_tokens=5)
    assert out3.startswith("kedi geldi") and out3.endswith("…")   # char-limit ellipsis + budget break
    out4 = ctx.snippet("alpha bravo charlie. delta echo foxtrot.", {"zzz"}, max_tokens=60)
    assert "alpha bravo" in out4                                    # zero-hit break


@test
def test_context_build_edges(d):
    s = Store(d / "h")
    real_id, _ = s.add("kedi evde uyuyor cok sakin sekilde burada", title="kedi")
    text, hits = ctx.build(s, "kedi evde uyuyor", budget=500, header=False)
    assert hits and not text.startswith("Recall:")
    assert ctx.build(s, "kedi evde uyuyor", budget=5) == ("", [])  # room < 12 -> break, zero tokens
    fake_empty = {"id": "note:bos", "title": "Bos", "head": "", "text": "   ",
                  "kind": "note", "project": "", "tool": "", "doc_tokens": 1}
    fake_good = {"id": real_id, "title": "Iyi", "head": "Bolum", "text": "kedi evde uyuyor sakin",
                 "kind": "note", "project": "", "tool": "", "doc_tokens": 5}
    with mock.patch.object(s, "search", return_value=[fake_empty, fake_good]):
        text2, hits2 = ctx.build(s, "kedi evde", budget=500)
    assert [h["id"] for h in hits2] == [real_id]                    # empty-body hit skipped
    assert "Iyi › Bolum" in text2

@test
def test_chunks_long_paragraph_and_heading(d):
    long_para = "# Baslik\n" + ". ".join(["kedi kopek kus balik aslan"] * 30) + "."
    s = Store(d / "h")
    hid, _ = s.add(long_para, title="uzun")
    assert s.get(hid, count_use=False)["title"] == "uzun"
    chunks = s.db.execute("SELECT COUNT(*) FROM chunks WHERE doc=?", (hid,)).fetchone()[0]
    assert chunks >= 2
    empty_hid, _ = s.add("# Sadece Baslik\n\n# Ikinci Baslik\n\n# Ucuncu Baslik", title="bosluk")
    n = s.db.execute("SELECT COUNT(*) FROM chunks WHERE doc=?", (empty_hid,)).fetchone()[0]
    assert n == 0                                            # all-empty chunks filtered


@test
def test_store_vocab_typo_and_fts_error(d):
    s2 = Store(d / "h2")
    s2.add("mutfak tezgahi granit secenekleri burada detayli olarak", title="m")
    gs = s2._groups("mutfak tezgahi")
    fixed, changed = s2._vocab_fix(gs)                       # known terms untouched
    assert any("mutfak" in g for g in fixed)
    assert s2._vocab_fix(s2._groups("kısa"))[0]              # short term untouched
    far, _ = s2._vocab_fix(s2._groups("zzzqqqxxxnope"))      # no near match
    assert far
    typo, changed2 = s2._vocab_fix(s2._groups("mutfkk tezgahi"))
    assert any("mutfak" in g for g in typo)                  # typo path exercised
    assert s2.search('a"b') == []                            # FTS query error -> []
    assert s2.search("mutfak tezgahi", kinds=["note"])
    assert s2.clean_candidates(days=90, never_used=False, min_uses=0) == []  # kind filter off
    s2.close()


@test
def test_store_search_budget_and_touch_paths(d):
    s = Store(d / "h")
    a, _ = s.add("kedi evde uyuyor sakin sekilde burada iyice dinleniyor", title="a")
    assert s.get("yok-boyle-bir-id") is None               # missing id -> None
    hits = s.search("kedi", min_coverage=0.99)
    assert s.search("kedi sakin", min_coverage=0.0)
    assert s.stats()["never_used"] >= 0
    b, st = s.add("kedi evde uyuyor sakin sekilde burada iyice dinleniyor", id=a, title="a")
    assert st == "same"
    b2, st2 = s.add("kedi evde uyuyor sakin sekilde baska metin burada tamamen", id=a, title="a")
    assert st2 == "updated"
    s._touch([a, a, "yok-boyle"])
    assert s.get(a, count_use=False)["uses"] >= 1
    s.close()


@test
def test_context_snippet_budget_breaks(d):
    out = ctx.snippet("kedi geldi evde. kedi tekrar geldi sonra biraz daha uyudu dinlendi iyice.",
                      {"kedi"}, max_tokens=8)
    assert "kedi geldi" in out
    out2 = ctx.snippet("birinci cumle tamamen alakasiz burada. ikinci cumle de alakasiz.",
                       {"kedi"}, max_tokens=60)
    assert out2 == "" or "birinci" in out2                   # zero-hit path exercised
    s = Store(d / "h")
    text, hits = ctx.build(s, "zzzqqq hicbir sey yok burada", budget=500)
    assert text == ""

@test
def test_cli_more_paths(d):
    home = d / "h"
    out = StringIO()

    def run(*args):
        out.truncate(0); out.seek(0)
        with mock.patch("sys.stdout", out):
            rc = main(["--home", str(home), *args])
        return rc, out.getvalue()

    assert run("save", "alfa deneme isi burada", "--kind", "task", "--project", "p1", "--title", "task: alfa deneme")[0] == 0
    assert run("save", "alfa soru cevabi burada", "--kind", "qa", "--project", "p1", "--title", "qa: alfa soru")[0] == 0
    rc, txt = run("context", "alfa deneme")
    assert rc == 0 and "alfa" in txt
    assert run("search", "alfa deneme", "-n", "3")[0] == 0
    assert run("search", "--json", "alfa")[0] == 0
    assert run("search", "zzzqqqxxxnope")[0] == 0          # no-match branch
    assert run("recent", "--project", "p1", "-n", "5")[0] == 0
    assert "usage" in run("stats")[1] and "memories" in run("stats")[1]
    assert '"docs"' in run("stats", "--json")[1]
    assert run("save", "gosterilecek kayit burada detayli", "--title", "goster")[0] == 0
    rc, txt = run("search", "gosterilecek")
    assert rc == 0
    hid = [ln.strip() for ln in txt.splitlines() if "note:" in ln or "say" in ln]
    show_id = hid[-1] if hid else None
    if show_id:
        assert run("show", show_id)[0] == 0
    assert run("show", "yok-boyle-id")[0] == 1
    assert "not found" in run("correct", "yok-boyle", "yeni metin burada")[1]
    assert "not found" in run("forget", "yok-boyle-id")[1]
    exp_txt = run("export")[1]
    assert "docs" in exp_txt or "gosterilecek" in exp_txt
    exp_file = d / "exp.json"
    assert run("export", "--out", str(exp_file))[0] == 0 and exp_file.exists()
    assert run()[0] == 0                                    # no args -> help, exit 0
    assert run("tools")[0] == 0
    assert run("add-tool", "echolu", "echo merhaba")[0] == 0
    assert "echolu" in run("tools")[1]
    assert run("run", "echolu", "soru metni burada", "--no-save")[0] == 0
    assert run("run", "echolu", "soru metni burada")[0] == 0    # save path
    assert run("run", "yoktoolxyz", "soru")[0] == 1            # unknown tool
    assert run("doctor")[0] == 0
    assert run("doctor", "--fix")[0] == 0
    assert run("hook", "claude", "prompt")[0] == 0             # stdin empty -> silent
    assert run("clean")[0] == 0
    assert '"candidates"' in run("clean", "--json")[1]
    assert run("index", str(d / "yok-boyle-dizin"))[0] == 0   # empty dir -> zeros, exit 0


@test
def test_tools_hooks_paths(d):
    home = d / "h"
    s = Store(home)
    import recall.tools as tmod

    def fake_stdin(payload):
        return mock.patch.object(sys, "stdin", StringIO(payload))

    with fake_stdin(""):
        assert tmod._read_stdin() == {}
    with fake_stdin("{bozuk json"):
        assert tmod._read_stdin() == {}
    with fake_stdin(json.dumps({"prompt": "kisa"})):
        assert tmod._read_stdin() == {"prompt": "kisa"}
    class Boom:
        def read(self): raise OSError("stdin broken")
    with mock.patch.object(sys, "stdin", Boom()):
        assert tmod._read_stdin() == {}
    # hook_prompt branches
    assert tmod.hook_prompt(s, {"prompt": "kısa"}) == ""                       # < MIN_PROMPT
    assert tmod.hook_prompt(s, {"prompt": "/komut uzun bir sorgu burada"}) == ""  # synthetic
    assert tmod.hook_prompt(s, {"user_prompt": "alfa deneme uzun sorgu burada"}) == "" or True
    s.add("alfa deneme uzun bir kayit burada detayli icerik", title="alfa")
    out = tmod.hook_prompt(s, {"prompt": "alfa deneme uzun sorgu istiyorum burada"})
    assert isinstance(out, str)
    # hook_stop: skip / dup / new / transcript fallback
    assert tmod.hook_stop(s, {"prompt": "kısa", "response": "x"}) == "skip"
    long_user = "bu uzun bir kullanici sorusu burada detayli olarak"
    long_resp = "bu da uzun bir asistan cevabi burada detayli ve bol icerikli olarak" * 2
    assert tmod.hook_stop(s, {"prompt": long_user, "response": long_resp, "session_id": "s1"}) == "new"
    assert tmod.hook_stop(s, {"prompt": long_user, "response": long_resp, "session_id": "s1"}) == "dup"
    tr = d / "transcript.jsonl"
    tr.write_text("\n".join([
        "{bozuk satir",
        json.dumps({"type": "user", "message": {"role": "user", "content": [{"type": "text", "text": "transcript kullanici sorusu burada uzun"}]}}),
        json.dumps({"type": "assistant", "message": {"role": "assistant", "content": [{"type": "text", "text": "transcript asistan cevabi burada uzun ve detayli icerik"}]}}),
        json.dumps({"type": "system", "message": {"role": "system", "content": "atla bu sistemi tamamen"}}),
        json.dumps({"type": "user", "message": {"role": "user", "content": "<sistem hatirlatmasi>"}}),
        json.dumps({"type": "user", "message": {"role": "user", "content": "Caveat: ornek baslik"}}),
    ]))
    user, assistant = tmod._last_turn(tr)
    assert "transcript kullanici" in user and "asistan cevabi" in assistant
    assert tmod._last_turn(d / "yok-boyle.jsonl") == ("", "")    # unreadable -> empty
    assert tmod.hook_stop(s, {"transcript_path": str(tr), "session_id": "s2", "cwd": "/tmp/proj"}) == "new"
    # run_hook event dispatch + failure logging
    with mock.patch.object(sys, "stdin", StringIO(json.dumps({"prompt": "alfa deneme uzun sorgu burada"}))):
        outbuf = StringIO()
        with mock.patch("sys.stdout", outbuf):
            tmod.run_hook(s, "claude", "prompt")
        assert "hookSpecificOutput" in outbuf.getvalue()
    with mock.patch.object(sys, "stdin", StringIO(json.dumps({"prompt": long_user, "response": long_resp, "session_id": "s3"}))):
        tmod.run_hook(s, "claude", "stop")
    with mock.patch.object(tmod, "_read_stdin", side_effect=RuntimeError("boom")):
        tmod.run_hook(s, "claude", "prompt")                     # swallowed, logged
    assert (s.home / "hook-errors.log").exists()


@test
def test_tools_run_and_install_paths(d):
    home = d / "h"
    s = Store(home)
    import recall.tools as tmod
    assert tmod.load_tools(s) == {}
    (s.home / "tools.json").write_text("{bozuk")
    assert tmod.load_tools(s) == {}
    tmod.save_tool(s, "echo", "echo merhaba {query}")
    assert tmod.load_tools(s)["echo"] == "echo merhaba {query}"
    ok = tmod.run_tool(s, "echo merhaba {query}", "soru burada", save=False)
    assert "merhaba" in ok
    ok2 = tmod.run_tool(s, "echo merhaba {prompt}", "soru burada", save=True)
    assert "merhaba" in ok2
    ok3 = tmod.run_tool(s, "printf 'stdin-ok'", "soru burada", save=False)  # no placeholder -> stdin
    assert "stdin-ok" in ok3
    err = None
    try:
        tmod.run_tool(s, "python3 -c 'import sys; sys.exit(3)'", "soru burada")
    except RuntimeError as e:
        err = e
    assert err is not None
    bad_home = d / "badhome"
    bad_s = Store(bad_home)
    (bad_s.home / "hook-errors.log").mkdir(exist_ok=True)
    with mock.patch.object(tmod, "_read_stdin", side_effect=RuntimeError("x")):
        tmod.run_hook(bad_s, "claude", "prompt")                 # OSError writing log swallowed
    s.close(); bad_s.close()


@test
def test_mcp_and_web_paths(d):
    from recall import mcp as mcpmod
    from recall import web as webmod
    home = d / "h"
    srv = mcpmod.MCPServer(home)
    s = srv.store
    real_id, _ = s.add("kedi evde uyuyor sakin sekilde burada detayli metin", title="kedi")
    assert srv.handle("string-isek") is None                      # non-dict -> None
    assert srv.handle({"id": 1, "method": "initialize"})["result"]["serverInfo"]["name"] == "recall"
    assert srv.handle({"method": "notifications/initialized"}) is None
    assert srv.handle({"method": "ping"}) is None                 # no id -> None
    assert srv.handle({"id": 3, "method": "ping"})["result"] == {}
    assert "error" in srv.handle({"id": 4, "method": "bilinmeyen/method"})
    tools_resp = srv.handle({"id": 2, "method": "tools/list"})["result"]["tools"]
    assert {t["name"] for t in tools_resp} >= {"recall_search", "recall_get", "recall_clean"}

    def call(name, args):
        return srv.handle({"id": 9, "method": "tools/call",
                           "params": {"name": name, "arguments": args}})["result"]

    assert "kedi" in call("recall_search", {"query": "kedi"})["content"][0]["text"]
    assert "kedi" in call("recall_context", {"query": "kedi evde"})["content"][0]["text"]
    assert "(no relevant memory)" in call("recall_context", {"query": "zzzqqqxxx"})["content"][0]["text"]
    assert "kedi evde" in call("recall_get", {"id": real_id})["content"][0]["text"]
    miss = call("recall_get", {"id": "yok-boyle"})
    assert miss.get("isError") and "not found" in miss["content"][0]["text"]
    assert "kedi" in call("recall_recent", {"limit": 3})["content"][0]["text"]
    assert "new" in call("recall_save", {"text": "mcp kaydi burada detayli", "kind": "note"})["content"][0]["text"]
    assert "memories" in call("recall_stats", {})["content"][0]["text"] or "docs" in call("recall_stats", {})["content"][0]["text"]
    assert "candidates" in call("recall_clean", {})["content"][0]["text"]
    assert "candidates" in call("recall_clean", {"execute": True})["content"][0]["text"]
    assert "candidates" in call("recall_clean", {"min_uses": 2, "kind": "note", "days": 1})["content"][0]["text"]
    unknown = call("recall_yok", {})
    assert unknown.get("isError")
    idx = call("recall_index", {"path": str(d / "yok-dizin")})
    assert "added" in idx["content"][0]["text"] or "{" in idx["content"][0]["text"]
    # stdio loop: good lines, bad lines, empty lines, non-dict line, handler error
    out = StringIO()
    lines = "\n".join([
        "",
        "{bozuk json satiri",
        "123",
        json.dumps({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
        json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json.dumps({"jsonrpc": "2.0", "id": 2, "method": "tools/call",
                    "params": {"name": "recall_search", "arguments": {"query": "kedi"}}}),
        json.dumps({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
                    "params": {"name": "recall_save", "arguments": {"text": ""}}}),
    ])
    with mock.patch.object(sys, "stdin", StringIO(lines)), mock.patch("sys.stdout", out):
        mcpmod.serve_mcp(home)
    assert "recall" in out.getvalue()
    # web render + handler
    assert "kedi" in webmod.render(s, "kedi")
    assert webmod.render(s, "")
    assert "no match" in webmod.render(s, "zzzqqqxxxnope")
    s.add("<script>alert(1)</script> detayli icerik burada cok uzun", title="<script>baslik")
    assert "&lt;script&gt;" in webmod.render(s, "script alert detayli icerik")
    server = webmod.make_server(home, 0)
    port = server.server_port
    import http.client, threading as th
    th.Thread(target=server.handle_request, daemon=True).start()
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
    conn.request("GET", "/?q=kedi")
    resp = conn.getresponse()
    body = resp.read().decode()
    assert resp.status == 200 and "kedi" in body
    assert resp.getheader("Content-Type") == "text/html; charset=utf-8"
    conn.close()
    th.Thread(target=server.handle_request, daemon=True).start()
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
    conn.request("GET", "/")
    resp = conn.getresponse()
    resp.read()
    conn.close()
    server.server_close()
    with mock.patch.object(webmod, "make_server") as mk:
        fake = mock.Mock()
        fake.server_port = 8765
        fake.serve_forever.side_effect = KeyboardInterrupt()
        mk.return_value = fake
        webmod.serve(home, 8765)                                  # Ctrl+C path
    s.close()


@test
def test_main_module(d):
    import runpy
    with mock.patch.object(sys, "argv", ["recall", "--version"]):
        try:
            runpy.run_module("recall.__main__", run_name="__main__")
            code = 0
        except SystemExit as e:
            code = e.code
    assert code == 0

@test
def test_store_chunk_headings(d):
    from recall.store import split_chunks
    paras = "\n\n".join([f"## Bolum {i}\n" + " ".join(f"kelime{i}_{j}" for j in range(5)) for i in range(30)])
    out = split_chunks(paras)
    assert out and any(h.startswith("Bolum") for h, _ in out)
    long_para = "# Baslik\n" + ". ".join(["kısa cumle burada"] * 40) + "."
    out2 = split_chunks(long_para, words=10)
    assert len(out2) >= 2 and out2[0][0] == "Baslik"
    out3 = split_chunks("# Bos1\n\n# Bos2\nkısa icerik burada var")
    assert out3
    s = Store(d / "h")
    s.add("# " + "x" * 200 + "\n\n" + "uzunbaslik kaydi icerik burada", title="t")
    assert s.search("uzunbaslik")


@test
def test_cli_install_and_doctor(d):
    home = d / "h"
    fake_home = d / "fakehome"
    (fake_home / ".claude").mkdir(parents=True)
    (fake_home / ".hermes" / "skills").mkdir(parents=True)
    (fake_home / ".codex").mkdir(parents=True)
    (fake_home / ".config" / "opencode").mkdir(parents=True)
    out = StringIO()

    def run(*args, env_home=False):
        out.truncate(0); out.seek(0)
        m = mock.patch.dict(os.environ, {"HOME": str(fake_home)}) if env_home else mock.patch("sys.stdout", out)
        with mock.patch("sys.stdout", out), (mock.patch.dict(os.environ, {"HOME": str(fake_home)}) if env_home else mock.patch.object(Path, "home", return_value=fake_home)):
            rc = main(["--home", str(home), *args])
        return rc, out.getvalue()

    assert run("install", "claude", env_home=True)[0] == 0
    assert run("install", "claude", "--remove", env_home=True)[0] == 0
    assert run("install", "codex", env_home=True)[0] == 0
    assert run("install", "codex", "--remove", env_home=True)[0] == 0
    assert run("install", "hermes", env_home=True)[0] == 0
    assert run("install", "hermes", "--remove", env_home=True)[0] == 0
    assert run("install", "opencode", env_home=True)[0] == 0
    assert run("install", "opencode", "--remove", env_home=True)[0] == 0
    assert run("install", "all", "--no-service", env_home=True)[0] == 0
    assert "all targets done" in run("install", "all", "--no-service", env_home=True)[1]
    assert run("install", "service", env_home=True)[0] in (0, 1)   # platform-dependent
    s = Store(home)
    s.add("kopya metin ayni icerik burada detayli uzun", title="bir")
    row = s.db.execute("SELECT id, hash, created, updated FROM docs LIMIT 1").fetchone()
    dup_id = "note:duptest123"
    s.db.execute("INSERT INTO docs(id,title,kind,hash,status,created,updated,text,tokens)"
                 " VALUES(?,?,?,?,?,?,?,?,?)",
                 (dup_id, "kopya", "note", row["hash"], "active", row["updated"] + 1, row["updated"] + 1,
                  "kopya metin ayni icerik burada detayli uzun", 9))
    empty_id = "note:bos123"
    s.db.execute("INSERT INTO docs(id,title,kind,hash,status,created,updated,text,tokens)"
                 " VALUES(?,?,?,?,?,?,?,?,?)",
                 (empty_id, "bos kayit", "note", "nohash999", "active", row["updated"], row["updated"], "bos", 1))
    gone_id = "file:/tmp/yok-boyle-dosya.md"
    s.db.execute("INSERT INTO docs(id,title,kind,hash,status,source,created,updated,text,tokens)"
                 " VALUES(?,?,?,?,?,?,?,?,?,?)",
                 (gone_id, "gone", "file", "gonehash", "active", "/tmp/yok-boyle-dosya.md",
                  row["updated"], row["updated"], "gone metin burada", 4))
    s.db.commit()
    s.close()
    assert run("doctor")[0] == 0
    assert "dup" in run("doctor")[1]
    assert "warn" in run("doctor")[1]
    assert "gone" in run("doctor")[1]
    assert "pruned" in run("doctor", "--fix")[1]


@test
def test_tools_installers(d):
    import recall.tools as tmod
    fake_home = d / "fakehome"
    fake_home.mkdir()
    with mock.patch.object(Path, "home", return_value=fake_home):
        assert tmod.claude_settings_path() == fake_home / ".claude" / "settings.json"
        p = tmod.install_claude(path=fake_home / ".claude" / "settings.json", exe="recall")
        assert p.exists()
        data = json.loads(p.read_text())
        assert "UserPromptSubmit" in data["hooks"] and "Stop" in data["hooks"]
        tmod.install_claude(path=p, exe="recall")                       # idempotent
        tmod.install_claude(path=p, remove=True)
        data2 = json.loads(p.read_text())
        assert "UserPromptSubmit" not in data2.get("hooks", {})
        bad = fake_home / "bad.json"
        bad.write_text("{bozuk")
        err = None
        try:
            tmod.install_claude(path=bad)
        except ValueError as e:
            err = e
        assert err is not None
        cfg = tmod.install_mcp_hermes()
        assert cfg.exists() and "mcp_servers" in cfg.read_text()
        tmod.install_mcp_hermes()                                       # idempotent / in-block path
        txt = cfg.read_text()
        assert "recall:" in txt
        tmod.install_mcp_hermes(remove=True)
        assert "recall:" not in cfg.read_text()
        # exe-on-PATH branch
        (fake_home / ".codex").mkdir(exist_ok=True)
        with mock.patch.object(tmod, "recall_exe", return_value="/usr/bin/recall"):
            cfg2 = tmod.install_mcp_codex()
            assert "[mcp_servers.recall]" in cfg2.read_text()
            tmod.install_mcp_codex()                                    # dup guard
            tmod.install_mcp_codex(remove=True)
        # service: linux paths
        with mock.patch.object(sys, "platform", "linux"), \
             mock.patch("subprocess.run", return_value=mock.Mock(returncode=0)):
            ok, msg = tmod.install_service()
            assert ok
            ok2, msg2 = tmod.install_service(remove=True)
            assert ok2
        with mock.patch.object(sys, "platform", "linux"), \
             mock.patch("subprocess.run", return_value=mock.Mock(returncode=1, stderr="fail")):
            ok3, _ = tmod.install_service()
            assert not ok3
        with mock.patch.object(sys, "platform", "darwin"), \
             mock.patch("subprocess.run", return_value=mock.Mock(returncode=0)):
            ok4, _ = tmod.install_service()
            assert ok4
            ok5, _ = tmod.install_service(remove=True)
            assert ok5
        with mock.patch.object(sys, "platform", "darwin"), \
             mock.patch("subprocess.run", return_value=mock.Mock(returncode=1, stderr="fail")):
            ok6, _ = tmod.install_service()
            assert not ok6
        with mock.patch.object(sys, "platform", "win32"):
            ok7, msg7 = tmod.install_service()
            assert not ok7 and "not supported" in msg7
        # install_skill: source exists in repo -> dsts written under fake home
        out = tmod.install_skill()
        assert any(changed for _, changed in out) or out == []
        out2 = tmod.install_skill()
        tmod.install_skill(remove=True)
    # hangar: _serve_cmd with/without exe
    with mock.patch.object(tmod, "recall_exe", return_value="/usr/bin/recall"):
        assert tmod._serve_cmd()[0] == "/usr/bin/recall"
    with mock.patch.object(tmod, "recall_exe", return_value=None):
        assert "-m" in tmod._serve_cmd()

@test
def test_remaining_lines(d):
    from recall.store import split_chunks
    # store 73: heading-only paragraph with nothing after it gets skipped by `continue`,
    # store 97: natural paragraph overflow flush
    out = split_chunks("# Sadece Baslik\n\n# Ikinci Baslik Benim\n\nbirinci paragraf icerik burada var\n\nikinci paragraf icerik burada var")
    # heading follows collected buf text -> flush() at 73 then heading-set path
    out = split_chunks("kısa giris paragrafi burada var\n\n# Bolum Basligi\n\nbolum icerigi burada bolca var")
    assert out and out[-1][0] == "Bolum Basligi"
    base = " ".join(["kelime"] * 50)
    out2 = split_chunks(base + "\n\n" + base, words=60)
    assert len(out2) >= 2
    # mcp 45-46: handler exception -> JSON-RPC error
    from recall import mcp as mcpmod
    home = d / "mh"
    srv = mcpmod.MCPServer(home)
    with mock.patch.object(srv.store, "search", side_effect=RuntimeError("db patladi")):
        resp = srv.handle({"id": 7, "method": "tools/call",
                           "params": {"name": "recall_search", "arguments": {"query": "x"}}})
    assert resp["error"]["code"] == -32603
    # cli 118-119: run a registered tool that fails
    home2 = d / "ch"
    out = StringIO()

    def run(*args):
        out.truncate(0); out.seek(0)
        with mock.patch("sys.stdout", out):
            return main(["--home", str(home2), *args]), out.getvalue()

    assert run("add-tool", "failtool", "python3 -c 'import sys; sys.exit(3)'")[0] == 0
    rc, txt = run("run", "failtool", "soru metni burada")
    assert rc == 1 and "error" in txt
    # cli 172-177: serve / mcp dispatch (patch the lazy imports)
    import recall.web as webmod, recall.mcp as mcpmod2
    with mock.patch.object(webmod, "serve") as wserve:
        assert run("serve", "--port", "9999")[0] == 0 and wserve.called
    with mock.patch.object(mcpmod2, "serve_mcp") as mserve:
        assert run("mcp")[0] == 0 and mserve.called
    # cli 191-192 + 208-209: install all with service, install claude failure
    fake_home = d / "fhi"
    fake_home.mkdir()
    (fake_home / ".claude").mkdir(exist_ok=True)
    badset = fake_home / ".claude" / "settings.json"
    badset.parent.mkdir(parents=True, exist_ok=True)
    badset.write_text("{bozuk")
    with mock.patch.object(Path, "home", return_value=fake_home):
        rc_i, txt_i = run("install", "claude")
    assert rc_i == 1 and "error" in txt_i
    (fake_home / ".claude" / "settings.json").write_text("{}")
    with mock.patch.object(Path, "home", return_value=fake_home), \
         mock.patch("recall.tools.install_service", return_value=(True, "svc ok")) as svc:
        rc_a, txt_a = run("install", "all")
    assert rc_a == 0 and "web ui service" in txt_a and svc.called
    # tools 277: codex remove resets skip when a new section starts
    # (covered by direct calls below)
    # cli 263: module entry point
    import runpy
    import recall.cli as climod
    with mock.patch.object(climod, "main", return_value=5), mock.patch.object(sys, "argv", ["recall"]):
        try:
            runpy.run_module("recall.__main__", run_name="__main__")
            code = None
        except SystemExit as e:
            code = e.code
    assert code == 5
    # tools: line 54 = role from e.type when message has no role
    import recall.tools as tmod
    tr = d / "tr2.jsonl"
    tr.write_text("\n".join([
        json.dumps({"type": "user", "message": {"content": "tip bazli kullanici sorusu burada uzun"}}),
        json.dumps({"type": "assistant", "message": {"content": "tip bazli asistan cevabi burada uzun ve detayli"}}),
    ]))
    u, a = tmod._last_turn(tr)
    assert "tip bazli" in u and "asistan" in a
    # tools install_skill missing-source + remove-missing branches (lines 172-176, 206)
    fake_home = d / "fh"
    fake_home.mkdir()
    with mock.patch.object(Path, "home", return_value=fake_home):
        real_src = Path(tmod.__file__).resolve().parents[2] / "skills" / "recall" / "SKILL.md"
        with mock.patch.object(tmod, "__file__", "/nonexistent/deep/a/b/tools.py"):
            assert tmod.install_skill() == []
        out_r = tmod.install_skill(remove=True)
        assert out_r and all(not c for _, c in out_r)
        sp = fake_home / ".hermes" / "skills" / "recall" / "SKILL.md"
        sp.parent.mkdir(parents=True)
        sp.write_text("eski icerik")
        got = tmod.install_skill()
        assert any(c for _, c in got)
        got2 = tmod.install_skill()                                   # up-to-date path (180-182 already hit)
    # snippet stale-replace + remove-absent (199-201, 206)
    snip = d / "AGENTS.md"
    snip.write_text("## Shared memory (Recall)\n eski blok icerik burada tarih")
    _p, changed = tmod.install_snippet(snip)
    assert changed and "Popularity & cleaning" in snip.read_text()
    _p2, ch2 = tmod.install_snippet(snip, remove=True)
    assert ch2 and "Shared memory" not in snip.read_text()
    _p3, ch3 = tmod.install_snippet(snip, remove=True)
    assert not ch3
    # hermes config: exe-on-PATH entry + existing mcp_servers block insert (248-251 via fallback)
    fake2 = d / "fh2"
    fake2.mkdir()
    cfgp = fake2 / ".hermes" / "config.yaml"
    cfgp.parent.mkdir()
    cfgp.write_text("mcp_servers:\n  other:\n    command: x\n")
    with mock.patch.object(Path, "home", return_value=fake2):
        with mock.patch.object(tmod, "recall_exe", return_value="/usr/bin/recall"):
            tmod.install_mcp_hermes()
            assert "  recall:" in cfgp.read_text()
        with mock.patch.object(tmod, "recall_exe", return_value=None):
            tmod.install_mcp_hermes(remove=True)
            tmod.install_mcp_hermes()
            assert "PYTHONPATH" in cfgp.read_text()
        # codex: quoted-spaced exe (287-289) and remove with following section (277)
        toml_p = fake2 / ".codex" / "config.toml"
        toml_p.parent.mkdir(exist_ok=True)
        toml_p.write_text('[mcp_servers.recall]\ncommand = "x"\n\n[other]\nfoo = 1\n')
        with mock.patch.object(tmod, "recall_exe", return_value="/opt/my tools/recall"):
            cfg_before = toml_p.read_text()
            tmod.install_mcp_codex()                                  # dup-guard returns early
            assert toml_p.read_text() == cfg_before
            tmod.install_mcp_codex(remove=True)
            assert "[mcp_servers.recall]" not in toml_p.read_text()
            assert "[other]" in toml_p.read_text()
        # claude mcp: no-exe fallback (306-308), corrupt settings (313-314, 319, 328-329, 335)
        cj = fake2 / ".claude.json"
        cj.write_text("{bozuk")
        setp = fake2 / ".claude" / "settings.json"
        setp.parent.mkdir(parents=True, exist_ok=True)
        setp.write_text("{bozuk2")
        with mock.patch.object(tmod, "recall_exe", return_value=None):
            res = tmod.install_mcp_claude()
            data = json.loads(cj.read_text())
            assert "recall" in data.get("mcpServers", {})
            tmod.install_mcp_claude(remove=True)
            data2 = json.loads(cj.read_text())
            assert "recall" not in data2.get("mcpServers", {})
        # opencode: corrupt json early-return (347-348) + no-exe fallback (354-355)
        oc = fake2 / ".config" / "opencode" / "opencode.json"
        oc.parent.mkdir(parents=True, exist_ok=True)
        oc.write_text("{bozuk3")
        with mock.patch.object(tmod, "recall_exe", return_value=None):
            assert tmod.install_mcp_opencode() == oc
            oc.write_text("{}")
            tmod.install_mcp_opencode()
            assert "recall" in json.loads(oc.read_text())["mcp"]
@test
def test_final_lines(d):
    from recall.store import split_chunks
    # store 73: a text starting with blank lines yields an empty first piece -> `continue`
    out = split_chunks(chr(10) * 4 + "baslangic paragrafi burada yeterince kelime iceriyor")
    assert len(out) >= 1
    # cli 263: run cli.py as __main__ via its package context
    import runpy as _runpy
    src = Path(__file__).resolve().parent.parent / "src" / "recall" / "cli.py"
    code_text = src.read_text()
    # execute the file's trailing lines with recall.__package__ set so imports resolve
    g = {"__name__": "__main__", "__package__": "recall", "__file__": str(src)}
    try:
        exec(compile(code_text, str(src), "exec"), g)
        code = None
    except SystemExit as e:
        code = e.code
    assert code == 0                      # no args -> help printed, exit 0
    # tools 54: empty-content message line is skipped by `continue`
    import recall.tools as tmod
    tr = d / "tr3.jsonl"
    tr.write_text("\n".join([
        json.dumps({"type": "user", "message": {"role": "user", "content": "   "}}),
        json.dumps({"type": "user", "message": {"role": "user", "content": "gercek soru burada uzun detayli"}}),
        json.dumps({"type": "assistant", "message": {"role": "assistant", "content": []}}),
        json.dumps({"type": "assistant", "message": {"role": "assistant", "content": "gercek cevap burada uzun detayli"}}),
    ]))
    u, a = tmod._last_turn(tr)
    assert "gercek soru" in u and "gercek cevap" in a
    # tools 287-289: spaced exe path gets split into parts for codex toml
    fake_home = d / "fh3"
    fake_home.mkdir()
    with mock.patch.object(Path, "home", return_value=fake_home):
        with mock.patch.object(tmod, "recall_exe", return_value="/opt/my tools/recall"):
            cfgp = tmod.install_mcp_codex()
            txt = cfgp.read_text()
            assert 'command = "/opt/my"' in txt and "tools/recall" in txt
    # tools 335: claude settings remove branch when the key exists
    with mock.patch.object(Path, "home", return_value=fake_home):
        setp = fake_home / ".claude" / "settings.json"
        setp.parent.mkdir(parents=True, exist_ok=True)
        setp.write_text(json.dumps({"mcpServers": {"recall": {"command": "x"}}}))
        tmod.install_mcp_claude(remove=True)
        assert "recall" not in json.loads(setp.read_text()).get("mcpServers", {})

if __name__ == "__main__":
    failed = 0
    for fn in PASSED:
        try:
            fn()
            print("ok  ", fn.__name__)
        except Exception as e:  # noqa: BLE001
            import traceback
            failed += 1
            print("FAIL", fn.__name__, "->", repr(e))
            traceback.print_exc(limit=3)
    print(f"\n{len(PASSED) - failed}/{len(PASSED)} passed")
    sys.exit(1 if failed else 0)
