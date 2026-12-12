//! Token-budgeted context builder (port of recall/context.py).

use std::collections::HashSet;

use serde_json::{Map, Value};

use crate::store::{est_tokens, now, split_sentences, Res, SearchOpts, Store};
use crate::text::{groups, lower, norm, word_re};

fn terms(query: &str) -> HashSet<String> {
    groups(query).into_iter().flatten().collect()
}

fn strip_sent(s: &str) -> &str {
    s.trim_matches(|c| matches!(c, ' ' | '-' | '*' | '\t'))
}

/// Best-matching sentences of a chunk (original order), clipped to max_tokens.
pub fn snippet(text: &str, terms: &HashSet<String>, max_tokens: i64) -> String {
    let sents: Vec<&str> = split_sentences(text, true).into_iter().map(strip_sent).filter(|s| !s.is_empty()).collect();
    if sents.is_empty() {
        return String::new();
    }
    let mut scored: Vec<(usize, usize, &str)> = sents
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let low = lower(s);
            let mut words: HashSet<String> = HashSet::new();
            for m in word_re().find_iter(&low) {
                words.insert(norm(m.as_str(), "tr"));
                words.insert(norm(m.as_str(), "en"));
            }
            (words.intersection(terms).count(), i, *s)
        })
        .collect();
    // Python: sort (hit, -i, i, s) descending -> hit desc, then i asc
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut picked: Vec<(usize, &str)> = Vec::new();
    let mut used = 0i64;
    for (hit, i, s) in scored {
        let t = est_tokens(s);
        if used + t > max_tokens && !picked.is_empty() {
            continue;
        }
        if hit == 0 && !picked.is_empty() {
            break;
        }
        picked.push((i, s));
        used += t;
        if used >= max_tokens {
            break;
        }
    }
    picked.sort_by_key(|p| p.0);
    let mut out = picked.iter().map(|p| p.1).collect::<Vec<_>>().join(" ");
    let limit = (max_tokens as f64 * 3.6) as usize;
    if out.chars().count() > limit {
        let cut: String = out.chars().take(limit).collect();
        let head = match cut.rfind(' ') {
            Some(i) => cut[..i].to_string(),
            None => cut,
        };
        out = head + "…";
    }
    out
}

/// -> (context_text, hits). Empty string when nothing relevant.
pub fn build(store: &mut Store, query: &str, budget: i64, project: Option<&str>, tool: &str) -> Res<(String, Vec<Map<String, Value>>)> {
    let t0 = now();
    let o = SearchOpts { limit: 5, project, min_coverage: 0.5, tool, ..Default::default() };
    let hits = store.search(query, &o)?;
    if hits.is_empty() {
        return Ok((String::new(), vec![]));
    }
    let terms = terms(query);
    let mut lines = Vec::new();
    let mut used = est_tokens("Recall:");
    let mut shown = Vec::new();
    let st = |h: &Map<String, Value>, k: &str| match h.get(k) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Null) | None => String::new(),
        Some(v) => v.to_string(),
    };
    for h in hits {
        let title = st(&h, "title");
        let head = st(&h, "head");
        let label = if !head.is_empty() && head != title { format!("{title} › {head}") } else { title };
        let prefix = format!("- {label}: ");
        let room = 70.min(budget - used - est_tokens(&prefix));
        if room < 12 {
            break;
        }
        let body = snippet(&st(&h, "text"), &terms, room);
        if body.is_empty() {
            continue;
        }
        let line = prefix + &body;
        used += est_tokens(&line);
        lines.push(line);
        shown.push(h);
    }
    if lines.is_empty() {
        return Ok((String::new(), vec![]));
    }
    let text = format!("Recall:\n{}", lines.join("\n"));
    store.log_context(tool, query, &shown, est_tokens(&text), t0)?;
    let ids: Vec<String> = shown.iter().map(|h| st(h, "id")).collect();
    store.touch(&ids)?;
    Ok((text, shown))
}
