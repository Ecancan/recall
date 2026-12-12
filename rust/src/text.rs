//! Language detection + tokenization (port of recall/text.py).
//! Matching is diacritic-insensitive for TR/EN ("ışık" == "isik").

use std::collections::HashSet;
use std::sync::OnceLock;

use regex::Regex;
use unicode_normalization::char::canonical_combining_class;
use unicode_normalization::UnicodeNormalization;

pub fn word_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\w+").unwrap())
}

const TR_CHARS: &str = "çğıöşüÇĞİÖŞÜ";
const TR_HINT: &[&str] = &[
    "ve", "ile", "bir", "bu", "şu", "da", "de", "ki", "mi", "için", "ama", "nasıl", "gibi", "daha", "çok",
    "olarak", "var", "yok", "icin", "nasil", "degil", "bunu", "neden",
];
const EN_HINT: &[&str] = &[
    "the", "and", "that", "for", "with", "this", "but", "not", "is", "are", "was", "how", "what", "of",
    "to", "in", "it", "you", "have",
];
const STOP_TR: &[&str] = &[
    "ve", "ile", "bir", "bu", "şu", "su", "o", "da", "de", "ki", "mi", "mu", "mı", "mü", "için", "icin",
    "ama", "gibi", "daha", "çok", "cok", "olan", "olarak", "ne", "her", "ya", "veya", "ben", "sen", "biz",
    "siz", "onlar", "bana", "benim", "nasıl", "nasil", "neden", "hangi",
];
const STOP_EN: &[&str] = &[
    "the", "a", "an", "and", "or", "that", "for", "with", "this", "but", "not", "is", "are", "was", "were",
    "be", "to", "of", "in", "on", "at", "it", "as", "by", "i", "me", "my", "you", "we", "do", "does", "did",
    "what", "which", "how", "please", "about",
];
const TR_SUF_RAW: &str = "lerinden larından lerinde larında lerini larını larının lerinin
leri ları ler lar ının inin unun ünün nın nin nun nün dan den tan ten da de ta te ımız imiz
sı si su sü ya ye yla yle la le ması mesi ın in un ün ı i u ü a e";
const EN_SUF: &[&str] = &["ingly", "ations", "ation", "ings", "ing", "edly", "ies", "ed", "es", "ly", "s"];

struct Sets {
    tr_hint: HashSet<&'static str>,
    en_hint: HashSet<&'static str>,
    stop_tr: HashSet<&'static str>,
    stop_en: HashSet<&'static str>,
    tr_suf: Vec<&'static str>,
}

fn sets() -> &'static Sets {
    static S: OnceLock<Sets> = OnceLock::new();
    S.get_or_init(|| {
        let mut tr_suf: Vec<&'static str> = TR_SUF_RAW.split_whitespace().collect();
        // Python: sorted(key=len, reverse=True) is stable -> equal lengths keep source order
        tr_suf.sort_by_key(|s| std::cmp::Reverse(s.chars().count()));
        Sets {
            tr_hint: TR_HINT.iter().copied().collect(),
            en_hint: EN_HINT.iter().copied().collect(),
            stop_tr: STOP_TR.iter().copied().collect(),
            stop_en: STOP_EN.iter().copied().collect(),
            tr_suf,
        }
    })
}

pub fn is_stop(w: &str) -> bool {
    let s = sets();
    s.stop_tr.contains(w) || s.stop_en.contains(w)
}

/// Python str.lower() equivalent (Rust handles final sigma the same way).
pub fn lower(s: &str) -> String {
    s.to_lowercase()
}

pub fn tr_lower(s: &str) -> String {
    s.replace('İ', "i").replace('I', "ı").to_lowercase()
}

pub fn fold(s: &str) -> String {
    let translated: String = s
        .chars()
        .map(|c| match c {
            'ç' => 'c',
            'ğ' => 'g',
            'ı' => 'i',
            'ö' => 'o',
            'ş' => 's',
            'ü' => 'u',
            'â' => 'a',
            'î' => 'i',
            'û' => 'u',
            o => o,
        })
        .collect();
    translated.nfkd().filter(|c| canonical_combining_class(*c) == 0).collect()
}

pub fn detect(text: &str) -> &'static str {
    let sample: String = text.chars().take(400).collect();
    if sample.chars().any(|c| TR_CHARS.contains(c)) {
        return "tr";
    }
    let words: Vec<String> = word_re().find_iter(&sample).map(|m| lower(m.as_str())).collect();
    let s = sets();
    let tr = words.iter().filter(|w| s.tr_hint.contains(w.as_str())).count();
    let en = words.iter().filter(|w| s.en_hint.contains(w.as_str())).count();
    if tr > en {
        return "tr";
    }
    if en > tr {
        return "en";
    }
    if !words.is_empty() && !words.iter().all(|w| w.is_ascii()) {
        return "xx";
    }
    "en"
}

fn strip_suffix(w: &str, sufs: &[&str]) -> String {
    let wl = w.chars().count();
    for s in sufs {
        let sl = s.chars().count();
        let min = if sl == 1 { 4 } else { 3 };
        if wl >= sl + min && w.ends_with(s) {
            return w[..w.len() - s.len()].to_string();
        }
    }
    w.to_string()
}

/// One word -> its index term for the given language.
pub fn norm(word: &str, lang: &str) -> String {
    match lang {
        "tr" => fold(&strip_suffix(&tr_lower(word), &sets().tr_suf)),
        "en" => fold(&strip_suffix(&lower(word), EN_SUF)),
        _ => lower(word).nfc().collect(),
    }
}

pub fn tokenize(text: &str, lang: &str) -> Vec<String> {
    let lang = if lang == "auto" { detect(text) } else { lang };
    let low = if lang == "tr" { tr_lower(text) } else { lower(text) };
    let s = sets();
    let stop: Option<&HashSet<&str>> = match lang {
        "tr" => Some(&s.stop_tr),
        "en" => Some(&s.stop_en),
        _ => None,
    };
    word_re()
        .find_iter(&low)
        .map(|m| m.as_str())
        .filter(|w| w.chars().count() > 1 && !stop.map_or(false, |st| st.contains(w)))
        .map(|w| norm(w, lang))
        .collect()
}

/// Order-preserving dedupe (Python dict.fromkeys).
pub fn dedupe(items: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for it in items {
        if seen.insert(it.clone()) {
            out.push(it);
        }
    }
    out
}

/// Query -> one list of variants per word (TR / EN / generic analysis), stopwords removed.
pub fn groups(query: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    for m in word_re().find_iter(query) {
        let w = m.as_str();
        if w.chars().count() < 2 || is_stop(&lower(w)) || is_stop(&tr_lower(w)) {
            continue;
        }
        let variants = dedupe(
            [norm(w, "tr"), norm(w, "en"), norm(w, "xx")].into_iter().filter(|v| !v.is_empty()),
        );
        out.push(variants);
    }
    out
}

/// Python-compatible `str.split()` word count / words.
pub fn py_split(s: &str) -> Vec<&str> {
    s.split_whitespace().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folding_and_norm() {
        assert_eq!(fold("ışık"), "isik");
        assert_eq!(norm("Işıkları", "tr"), "isik");
        assert_eq!(norm("running", "en"), "runn");
        assert_eq!(detect("bu bir test ve deneme"), "tr");
        assert_eq!(detect("the quick fox"), "en");
    }

    #[test]
    fn groups_drop_stopwords() {
        let g = groups("ışık ve the lights");
        assert_eq!(g.len(), 2);
        assert_eq!(g[0], vec!["isik".to_string(), "ışık".to_string()]);
    }
}
