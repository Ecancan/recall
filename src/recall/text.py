"""Language detection + tokenization. Turkish/English first, Unicode-safe for any language.

Matching is diacritic-insensitive for TR/EN ("ışık" == "isik"), so queries typed without
Turkish letters still hit.
"""
import re
import unicodedata

WORD_RE = re.compile(r"\w+", re.UNICODE)
TR_CHARS = set("çğıöşüÇĞİÖŞÜ")
TR_HINT = {"ve", "ile", "bir", "bu", "şu", "da", "de", "ki", "mi", "için", "ama", "nasıl", "gibi",
           "daha", "çok", "olarak", "var", "yok", "icin", "nasil", "degil", "bunu", "neden"}
EN_HINT = {"the", "and", "that", "for", "with", "this", "but", "not", "is", "are", "was", "how",
           "what", "of", "to", "in", "it", "you", "have"}

STOP = {
    "tr": {"ve", "ile", "bir", "bu", "şu", "su", "o", "da", "de", "ki", "mi", "mu", "mı", "mü", "için",
           "icin", "ama", "gibi", "daha", "çok", "cok", "olan", "olarak", "ne", "her", "ya", "veya",
           "ben", "sen", "biz", "siz", "onlar", "bana", "benim", "nasıl", "nasil", "neden", "hangi"},
    "en": {"the", "a", "an", "and", "or", "that", "for", "with", "this", "but", "not", "is", "are", "was",
           "were", "be", "to", "of", "in", "on", "at", "it", "as", "by", "i", "me", "my", "you", "we",
           "do", "does", "did", "what", "which", "how", "please", "about"},
}
ALL_STOP = STOP["tr"] | STOP["en"]

TR_SUF = sorted("""lerinden larından lerinde larında lerini larını larının lerinin
leri ları ler lar ının inin unun ünün nın nin nun nün dan den tan ten da de ta te ımız imiz
sı si su sü ya ye yla yle la le ması mesi ın in un ün ı i u ü a e""".split(), key=len, reverse=True)
EN_SUF = ["ingly", "ations", "ation", "ings", "ing", "edly", "ies", "ed", "es", "ly", "s"]

_FOLD = str.maketrans("çğıöşüâîû", "cgiosuaiu")


def tr_lower(s):
    return s.replace("İ", "i").replace("I", "ı").lower()


def fold(s):
    s = unicodedata.normalize("NFKD", s.translate(_FOLD))
    return "".join(c for c in s if not unicodedata.combining(c))


def detect(text, n=400):
    sample = text[:n]
    if any(c in TR_CHARS for c in sample):
        return "tr"
    words = [w.lower() for w in WORD_RE.findall(sample)]
    tr, en = sum(w in TR_HINT for w in words), sum(w in EN_HINT for w in words)
    if tr > en:
        return "tr"
    if en > tr:
        return "en"
    if words and not all(w.isascii() for w in words):
        return "xx"
    return "en"


def _strip(w, sufs):
    for s in sufs:
        if len(w) - len(s) >= (4 if len(s) == 1 else 3) and w.endswith(s):
            return w[: -len(s)]
    return w


def norm(word, lang):
    """One word -> its index term for the given language."""
    if lang == "tr":
        return fold(_strip(tr_lower(word), TR_SUF))
    if lang == "en":
        return fold(_strip(word.lower(), EN_SUF))
    return unicodedata.normalize("NFC", word.lower())


def tokenize(text, lang="auto"):
    if lang == "auto":
        lang = detect(text)
    low = tr_lower(text) if lang == "tr" else text.lower()
    return [norm(w, lang) for w in WORD_RE.findall(low)
            if len(w) > 1 and w not in STOP.get(lang, ())]


def groups(query):
    """Query -> one tuple of variants per word (TR / EN / generic analysis), stopwords removed.
    A document matches a word if it has any variant, so no language guess is needed."""
    out = []
    for w in WORD_RE.findall(query):
        lw = w.lower()
        if len(w) < 2 or lw in ALL_STOP or tr_lower(w) in ALL_STOP:
            continue
        variants = tuple(dict.fromkeys(v for v in (norm(w, "tr"), norm(w, "en"), norm(w, "xx")) if v))
        out.append(variants)
    return out
