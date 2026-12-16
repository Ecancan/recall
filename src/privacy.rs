//! Keep secrets and private notes out of memory (port of recall/privacy.py).

use std::collections::HashMap;
use std::sync::OnceLock;

use fancy_regex::Regex as FRegex;
use regex::Regex;

const KEYS: &str = r"(?:password|passwd|pwd|parola|şifre|sifre|secret|token|api[_-]?key|apikey|access[_-]?key|private[_-]?key)";

enum Rx {
    Plain(Regex, &'static str),
    Fancy(FRegex, &'static str),
}

fn patterns() -> &'static Vec<Rx> {
    static P: OnceLock<Vec<Rx>> = OnceLock::new();
    P.get_or_init(|| {
        let p = |re: &str, rep: &'static str| Rx::Plain(Regex::new(re).unwrap(), rep);
        vec![
            p(r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?(?:-----END [A-Z ]*PRIVATE KEY-----|\z)", "[REDACTED:key]"),
            p(r"\b(?:sk|pk|rk)-[A-Za-z0-9_\-]{16,}", "[REDACTED:key]"),
            p(r"\bgh[pousr]_[A-Za-z0-9]{20,}", "[REDACTED:token]"),
            p(r"\bgithub_pat_[A-Za-z0-9_]{20,}", "[REDACTED:token]"),
            p(r"\bAKIA[0-9A-Z]{16}\b", "[REDACTED:aws]"),
            p(r"\bxox[baprs]-[A-Za-z0-9\-]{10,}", "[REDACTED:token]"),
            p(r"\bAIza[0-9A-Za-z_\-]{30,}", "[REDACTED:key]"),
            p(r"\beyJ[A-Za-z0-9_\-]{8,}\.eyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}", "[REDACTED:jwt]"),
            p(r"(?i)\bBearer\s+[A-Za-z0-9._~+/\-]{20,}=*", "Bearer [REDACTED]"),
            p(r"(?i)(://[^/\s:@]+:)[^@\s/]+(@)", "${1}[REDACTED]${2}"),
            // needs a negative lookahead -> fancy-regex
            Rx::Fancy(
                FRegex::new(&format!(r"(?i)\b({KEYS})(\s*[:=]\s*)(?![\[<])\S{{4,}}")).unwrap(),
                "${1}${2}[REDACTED]",
            ),
        ]
    })
}

/// -> (clean_text, number_of_redactions)
pub fn redact(text: &str) -> (String, usize) {
    let mut text = text.to_string();
    let mut n = 0;
    for rx in patterns() {
        match rx {
            Rx::Plain(re, rep) => {
                let k = re.find_iter(&text).count();
                if k > 0 {
                    text = re.replace_all(&text, *rep).into_owned();
                    n += k;
                }
            }
            Rx::Fancy(re, rep) => {
                let k = re.find_iter(&text).filter(|m| m.is_ok()).count();
                if k > 0 {
                    text = re.replace_all(&text, *rep).into_owned();
                    n += k;
                }
            }
        }
    }
    (text, n)
}

fn sensitive_dir() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:kasa|sifre|parola|kimlik|finans|musteri|vergi|fatura|maas|gizli|private|secret|password|credential)")
            .unwrap()
    })
}

/// True if any parent folder name looks like a vault of secrets.
pub fn sensitive_path(parts: &[String]) -> bool {
    parts.iter().any(|p| {
        let t: String = p
            .chars()
            .map(|c| match c {
                'ş' => 's',
                'ğ' => 'g',
                'ü' => 'u',
                'ö' => 'o',
                'ç' => 'c',
                'ı' => 'i',
                'İ' => 'I',
                o => o,
            })
            .collect();
        sensitive_dir().is_match(&t)
    })
}

const FALSE: &[&str] = &["", "false", "no", "n", "off", "0", "hayir", "hayır", "yok", "yanlis", "yanlış"];
const RETIRED: &[&str] = &[
    "superseded", "retired", "archived", "archive", "deprecated", "obsolete", "replaced", "arsiv", "arşiv",
    "eski", "gecersiz", "geçersiz",
];

fn strip_chars<'a>(s: &'a str, chars: &str) -> &'a str {
    s.trim_matches(|c| chars.contains(c))
}

/// Tiny YAML-ish front matter reader -> (meta, body).
pub fn frontmatter(text: &str) -> (HashMap<String, String>, String) {
    let mut meta = HashMap::new();
    if !text.starts_with("---") {
        return (meta, text.to_string());
    }
    let Some(rel) = text[3..].find("\n---") else {
        return (meta, text.to_string());
    };
    let end = rel + 3;
    for line in py_splitlines(&text[3..end]) {
        if line.contains(':') && !(line.starts_with(' ') || line.starts_with('\t') || line.starts_with('-')) {
            let (k, v) = line.split_once(':').unwrap();
            meta.insert(k.trim().to_lowercase(), strip_chars(v.trim(), "\"'").to_string());
        }
    }
    let body = text[end + 4..].trim_start_matches('\n').to_string();
    (meta, body)
}

/// Python str.splitlines() for the common line boundaries.
fn py_splitlines(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let b = s.as_bytes();
    let mut i = 0;
    while i < s.len() {
        let c = s[i..].chars().next().unwrap();
        let cl = c.len_utf8();
        let is_break = matches!(c, '\n' | '\r' | '\x0b' | '\x0c' | '\x1c' | '\x1d' | '\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}');
        if is_break {
            out.push(&s[start..i]);
            if c == '\r' && i + 1 < s.len() && b[i + 1] == b'\n' {
                i += 1;
            }
            start = i + cl;
        }
        i += cl;
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

pub fn is_private(meta: &HashMap<String, String>) -> bool {
    for k in ["private", "gizli"] {
        if let Some(v) = meta.get(k) {
            if !FALSE.contains(&v.trim().to_lowercase().as_str()) {
                return true;
            }
        }
    }
    let tags = meta.get("tags").map(|t| t.to_lowercase()).unwrap_or_default();
    tags.split(',').any(|t| {
        let t = strip_chars(t, " #[]\"'");
        t == "private" || t == "gizli"
    })
}

pub fn is_retired(meta: &HashMap<String, String>) -> bool {
    let v = meta
        .get("status")
        .filter(|s| !s.is_empty())
        .or_else(|| meta.get("durum"))
        .map(|s| s.trim().to_lowercase())
        .unwrap_or_default();
    RETIRED.contains(&v.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts() {
        let (t, n) = redact("password: hunter22 and token=[keep] ghp_abcdefghijklmnopqrstuvwx");
        assert_eq!(t, "password: [REDACTED] and token=[keep] [REDACTED:token]");
        assert_eq!(n, 2);
        let (t, _) = redact("https://user:pw123@host/x");
        assert_eq!(t, "https://user:[REDACTED]@host/x");
    }

    /// Same vectors as hub/app/hub (Go); keeps both redactors in agreement.
    #[test]
    fn shared_vectors() {
        let raw = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/hub/testdata/privacy_vectors.json"));
        let vs: Vec<serde_json::Value> = serde_json::from_str(raw).unwrap();
        for v in vs {
            let (t, n) = redact(v["in"].as_str().unwrap());
            assert_eq!(t, v["out"].as_str().unwrap(), "input {:?}", v["in"]);
            assert_eq!(n as u64, v["n"].as_u64().unwrap(), "count for {:?}", v["in"]);
        }
    }

    #[test]
    fn front() {
        let (m, b) = frontmatter("---\ntitle: \"X\"\nprivate: no\n---\nbody");
        assert_eq!(m["title"], "X");
        assert!(!is_private(&m));
        assert_eq!(b, "body");
    }
}
