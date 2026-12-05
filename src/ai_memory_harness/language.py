"""Language detection + normalization (TR/EN first, Unicode-safe for all languages)."""
import re
import unicodedata

TR_CHARS = set("çğıöşü")
TR_WORDS = {"ve", "ile", "bir", "bu", "şu", "da", "de", "ki", "mi", "için", "ama", "nasıl",
            "otomasyon", "kurulum", "ayar", "değil", "gibi", "daha", "çok", "olarak", "var", "yok"}
EN_WORDS = {"the", "and", "that", "for", "with", "this", "but", "not", "is", "are", "was",
            "code", "example", "setup", "how", "what", "of", "to", "in"}

STOPWORDS = {
    "tr": {"ve", "ile", "bir", "bu", "şu", "o", "da", "de", "ki", "mi", "mu", "mı", "mü",
           "için", "ama", "gibi", "daha", "çok", "olan", "olarak", "ne", "her", "ya", "veya"},
    "en": {"the", "a", "an", "and", "or", "that", "for", "with", "this", "but", "not", "is",
           "are", "was", "were", "be", "to", "of", "in", "on", "at", "it", "as", "by"},
}

# Longest-first Turkish suffixes (light stemmer: cheap, good recall)
TR_SUFFIXES = sorted([
    "lerinden", "larından", "lerinde", "larında", "lerini", "larını", "larının", "lerinin",
    "leri", "ları", "ler", "lar", "ının", "inin", "unun", "ünün", "nın", "nin", "nun", "nün",
    "dan", "den", "tan", "ten", "da", "de", "ta", "te", "ı", "i", "u", "ü",
    "ımız", "imiz", "sı", "si", "su", "sü", "ya", "ye", "a", "e", "yla", "yle", "la", "le",
    "ması", "mesi", "u", "ı",
], key=len, reverse=True)
EN_SUFFIXES = ["ingly", "ations", "ation", "ings", "ing", "edly", "ed", "ies", "es", "s", "ly"]

WORD_RE = re.compile(r"\w+", re.UNICODE)


def tr_lower(text: str) -> str:
    """Turkish-aware lowercase (İ->i, I->ı) then NFC normalize."""
    return unicodedata.normalize("NFC", text.replace("İ", "i").replace("I", "ı").lower())


class LanguageDetector:
    def detect(self, text: str, sample_size: int = 400) -> str:
        sample = text[:sample_size].lower()
        if any(c in TR_CHARS for c in sample):
            return "tr"
        words = WORD_RE.findall(sample)
        tr = sum(w in TR_WORDS for w in words)
        en = sum(w in EN_WORDS for w in words)
        if tr > en:
            return "tr"
        if en > tr:
            return "en"
        if words and not all(w.isascii() for w in words):
            return "xx"  # other language: generic tokenization, no stemming
        return "en"


def stem(token: str, lang: str) -> str:
    sufs = TR_SUFFIXES if lang == "tr" else EN_SUFFIXES if lang == "en" else ()
    for suf in sufs:
        if len(token) - len(suf) >= 3 and token.endswith(suf):
            return token[: -len(suf)]
    return token


def tokenize(text: str, lang: str = "auto") -> list:
    if lang == "auto":
        lang = LanguageDetector().detect(text)
    text = tr_lower(text) if lang == "tr" else unicodedata.normalize("NFC", text.lower())
    stops = STOPWORDS.get(lang, set())
    return [stem(t, lang) for t in WORD_RE.findall(text) if t not in stops and len(t) > 1]
