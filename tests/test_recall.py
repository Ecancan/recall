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
from recall.cli import _ago, main  # noqa: E402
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
def test_snippet_remove_keeps_content_after_block(d):
    f = d / "AGENTS.md"
    f.write_text("# mine\n\n## Shared memory (Recall)\nold snippet\n\n# below\nkept\n")
    assert tools.install_snippet(f, remove=True)[1] is True
    assert f.read_text() == "# mine\n\n# below\nkept\n"
    assert (d / "AGENTS.md.recall-bak").exists()


@test
def test_snippet_refresh_keeps_content_after_block(d):
    f = d / "AGENTS.md"
    f.write_text("# mine\n\n## Shared memory (Recall)\nstale block\n\n# below\nkept\n")
    assert tools.install_snippet(f)[1] is True
    content = f.read_text()
    assert "Popularity & cleaning" in content
    assert "# below\nkept\n" in content
    assert content.index("## Shared memory (Recall)") < content.index("# below")
    assert (d / "AGENTS.md.recall-bak").exists()


@test
def test_snippet_remove_block_at_eof(d):
    f = d / "AGENTS.md"
    f.write_text("user content\n\n## Shared memory (Recall)\nstale block\n")
    tools.install_snippet(f, remove=True)
    assert f.read_text() == "user content\n"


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
def test_ago_clamps_future_timestamps(d):
    now = time.time()
    assert _ago(now + 60) == "0m"
    assert _ago(now + 7200) == "0m"
    assert _ago(now - 120) == "2m"
    assert _ago(now - 2 * 3600) == "2h"
    assert _ago(now - 3 * 86400) == "3d"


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
