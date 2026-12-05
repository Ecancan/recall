"""Keep secrets and private notes out of memory. Applied on every write."""
import re

_KEYS = r"(?:password|passwd|pwd|parola|şifre|sifre|secret|token|api[_-]?key|apikey|access[_-]?key|private[_-]?key)"
PATTERNS = [
    (re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----.*?(?:-----END [A-Z ]*PRIVATE KEY-----|\Z)", re.S), "[REDACTED:key]"),
    (re.compile(r"\b(?:sk|pk|rk)-[A-Za-z0-9_\-]{16,}"), "[REDACTED:key]"),
    (re.compile(r"\bgh[pousr]_[A-Za-z0-9]{20,}"), "[REDACTED:token]"),
    (re.compile(r"\bgithub_pat_[A-Za-z0-9_]{20,}"), "[REDACTED:token]"),
    (re.compile(r"\bAKIA[0-9A-Z]{16}\b"), "[REDACTED:aws]"),
    (re.compile(r"\bxox[baprs]-[A-Za-z0-9\-]{10,}"), "[REDACTED:token]"),
    (re.compile(r"\bAIza[0-9A-Za-z_\-]{30,}"), "[REDACTED:key]"),
    (re.compile(r"\beyJ[A-Za-z0-9_\-]{8,}\.eyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}"), "[REDACTED:jwt]"),
    (re.compile(r"(?i)\bBearer\s+[A-Za-z0-9._~+/\-]{20,}=*"), "Bearer [REDACTED]"),
    (re.compile(r"(?i)(://[^/\s:@]+:)[^@\s/]+(@)"), r"\1[REDACTED]\2"),
    (re.compile(rf"(?i)\b({_KEYS})(\s*[:=]\s*)(?![\[<])\S{{4,}}"), r"\1\2[REDACTED]"),
]

SENSITIVE_DIR = re.compile(
    r"(?:kasa|sifre|parola|kimlik|finans|musteri|vergi|fatura|maas|gizli|private|secret|password|credential)",
    re.I)
_TR = str.maketrans("şğüöçıİ", "sguociI")


def redact(text):
    """-> (clean_text, number_of_redactions)"""
    n = 0
    for rx, rep in PATTERNS:
        text, k = rx.subn(rep, text)
        n += k
    return text, n


def sensitive_path(parts):
    """True if any parent folder name looks like a vault of secrets (şifreler, finans, private...)."""
    return any(SENSITIVE_DIR.search(p.translate(_TR)) for p in parts)


_FALSE = {"", "false", "no", "n", "off", "0", "hayir", "hayır", "yok", "yanlis", "yanlış"}
RETIRED = {"superseded", "retired", "archived", "archive", "deprecated", "obsolete", "replaced",
           "arsiv", "arşiv", "eski", "gecersiz", "geçersiz"}


def frontmatter(text):
    """Tiny YAML-ish front matter reader -> (meta dict, body). No dependency."""
    if not text.startswith("---"):
        return {}, text
    end = text.find("\n---", 3)
    if end < 0:
        return {}, text
    meta = {}
    for line in text[3:end].splitlines():
        if ":" in line and not line.startswith((" ", "\t", "-")):
            k, v = line.split(":", 1)
            meta[k.strip().lower()] = v.strip().strip("\"'")
    return meta, text[end + 4:].lstrip("\n")


def is_private(meta):
    for k in ("private", "gizli"):
        if k in meta and meta[k].strip().lower() not in _FALSE:
            return True
    tags = meta.get("tags", "").lower()
    return any(t.strip(" #[]\"'") in ("private", "gizli") for t in tags.split(","))


def is_retired(meta):
    return (meta.get("status") or meta.get("durum") or "").strip().lower() in RETIRED
