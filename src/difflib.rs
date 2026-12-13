//! Minimal port of Python difflib.get_close_matches (SequenceMatcher.ratio without junk).
//! Autojunk only kicks in for sequences of 200+ items, which index terms never reach.

use std::collections::HashMap;

fn matching_size(a: &[char], b: &[char]) -> usize {
    let mut b2j: HashMap<char, Vec<usize>> = HashMap::new();
    for (j, c) in b.iter().enumerate() {
        b2j.entry(*c).or_default().push(j);
    }
    let mut total = 0;
    let mut queue = vec![(0usize, a.len(), 0usize, b.len())];
    while let Some((alo, ahi, blo, bhi)) = queue.pop() {
        let (i, j, k) = longest(a, &b2j, alo, ahi, blo, bhi);
        if k > 0 {
            total += k;
            if alo < i && blo < j {
                queue.push((alo, i, blo, j));
            }
            if i + k < ahi && j + k < bhi {
                queue.push((i + k, ahi, j + k, bhi));
            }
        }
    }
    total
}

#[allow(clippy::needless_range_loop)] // index form mirrors Python difflib.find_longest_match
fn longest(
    a: &[char],
    b2j: &HashMap<char, Vec<usize>>,
    alo: usize,
    ahi: usize,
    blo: usize,
    bhi: usize,
) -> (usize, usize, usize) {
    let (mut besti, mut bestj, mut bestsize) = (alo, blo, 0usize);
    let mut j2len: HashMap<usize, usize> = HashMap::new();
    for i in alo..ahi {
        let mut new: HashMap<usize, usize> = HashMap::new();
        if let Some(js) = b2j.get(&a[i]) {
            for &j in js {
                if j < blo {
                    continue;
                }
                if j >= bhi {
                    break;
                }
                let k = j.checked_sub(1).and_then(|p| j2len.get(&p)).copied().unwrap_or(0) + 1;
                new.insert(j, k);
                if k > bestsize {
                    besti = i + 1 - k;
                    bestj = j + 1 - k;
                    bestsize = k;
                }
            }
        }
        j2len = new;
    }
    (besti, bestj, bestsize)
}

pub fn ratio(a: &str, b: &str) -> f64 {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let len = a.len() + b.len();
    if len == 0 {
        return 1.0;
    }
    2.0 * matching_size(&a, &b) as f64 / len as f64
}

/// Best `n` matches with ratio >= cutoff, best first (ties: larger string first, like heapq.nlargest).
pub fn get_close_matches(word: &str, possibilities: &[String], n: usize, cutoff: f64) -> Vec<String> {
    let wl = word.chars().count();
    let mut res: Vec<(f64, &String)> = Vec::new();
    for x in possibilities {
        // real_quick_ratio upper bound: skip impossible candidates cheaply
        let xl = x.chars().count();
        let ub = 2.0 * wl.min(xl) as f64 / (wl + xl).max(1) as f64;
        if ub < cutoff {
            continue;
        }
        // quick_ratio upper bound: multiset intersection of characters
        let mut avail: HashMap<char, i32> = HashMap::new();
        for c in word.chars() {
            *avail.entry(c).or_default() += 1;
        }
        let mut m = 0;
        for c in x.chars() {
            if let Some(n) = avail.get_mut(&c) {
                if *n > 0 {
                    *n -= 1;
                    m += 1;
                }
            }
        }
        if (2.0 * m as f64 / (wl + xl) as f64) < cutoff {
            continue;
        }
        let r = ratio(x, word);
        if r >= cutoff {
            res.push((r, x));
        }
    }
    res.sort_by(|p, q| q.0.partial_cmp(&p.0).unwrap().then_with(|| q.1.cmp(p.1)));
    res.into_iter().take(n).map(|(_, s)| s.clone()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_python() {
        // difflib.SequenceMatcher(None, "abcd", "bcde").ratio() == 0.75
        assert!((ratio("abcd", "bcde") - 0.75).abs() < 1e-9);
        let v: Vec<String> = ["ape", "apple", "peach", "puppy"].iter().map(|s| s.to_string()).collect();
        assert_eq!(get_close_matches("appel", &v, 3, 0.6), vec!["apple", "ape"]);
    }
}
