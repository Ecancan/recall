import os
import sys
import tempfile

sys.path.insert(0, os.path.join(os.path.dirname(__file__), "..", "src"))

from ai_memory_harness.bm25 import UniversalBM25
from ai_memory_harness.cache import TokenOptimizer, estimate_tokens
from ai_memory_harness.cli import main as cli
from ai_memory_harness.harness import AIHarness, CommandLineToolAdapter
from ai_memory_harness.language import LanguageDetector, tokenize


def test_language_detector():
    d = LanguageDetector()
    assert d.detect("Bu bir Türkçe metin.") == "tr"
    assert d.detect("This is English text.") == "en"
    assert d.detect("Home Assistant otomasyon kurulumu") == "tr"
    assert d.detect("Python code example") == "en"


def test_turkish_stemming_and_case():
    assert tokenize("Otomasyonları", "tr") == tokenize("otomasyon", "tr")
    assert tokenize("İSTANBUL", "tr") == ["istanbul"]


def test_bm25_tr_en():
    b = UniversalBM25()
    b.add_document("en1", "Claude Code setup guide")
    b.add_document("tr1", "Home Assistant otomasyonlarının kurulum rehberi")
    b.add_document("tr2", "Mutfak ışıkları için sahne ayarı")
    assert b.search("Claude setup")[0]["id"] == "en1"
    assert b.search("otomasyon kurulumu")[0]["id"] == "tr1"
    assert b.search("ışık")[0]["id"] == "tr2"


def test_persistence_and_cache():
    with tempfile.TemporaryDirectory() as d:
        h = AIHarness(d)
        h.save("Sancaktepe ev ağı wifi ayarları", doc_id="net")
        assert h.search("wifi ayar")[0]["id"] == "net"
        h.search("wifi ayar")
        assert h.cache.hits == 1
        h2 = AIHarness(d)  # another process / tool sees the same memory + cache
        assert h2.search("wifi ayar")[0]["id"] == "net"
        assert h2.cache.hits == 1


def test_token_optimizer():
    o = TokenOptimizer()
    text = ("Aynı satır tekrar.\n" * 20) + ("uzun içerik " * 500)
    c = o.compress_text(text, target_tokens=100)
    assert estimate_tokens(c) <= 105
    assert o.calculate_savings(text, c)["savings_percent"] > 50


def test_tool_adapter_shares_memory():
    with tempfile.TemporaryDirectory() as d:
        h = AIHarness(d)
        h.save("Proje kod adı Mavi Kuş", doc_id="p")
        h.register_tool("echo", CommandLineToolAdapter("echo", {"command": "cat"}))
        out = h.run_tool("echo", "proje kod adı nedir")
        assert "Mavi Kuş" in out  # shared context was injected
        h3 = AIHarness(d)
        assert h3.tool_adapters["echo"].config["command"] == "cat"  # registry persisted
        assert len(h3.memory_engine.docs) == 2  # answer stored back


def test_cli():
    with tempfile.TemporaryDirectory() as d:
        assert cli(["--home", d, "save", "hello shared memory"]) == 0
        assert cli(["--home", d, "search", "memory"]) == 0


if __name__ == "__main__":
    fns = [v for k, v in dict(globals()).items() if k.startswith("test_")]
    for f in fns:
        f()
        print("ok", f.__name__)
    print(f"All {len(fns)} tests passed")
