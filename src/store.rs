//! Recall store: SQLite + FTS5. The schema is the one the legacy Python release used, so
//! existing recall.db files open unchanged; later changes go through SCHEMA_VERSION.

use std::collections::{HashMap, HashSet};
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use regex::Regex;
use rusqlite::types::{Value as SqlValue, ValueRef};
use rusqlite::{params, params_from_iter, Connection, OptionalExtension, Row};
use serde_json::{json, Map, Value};
use sha1::{Digest, Sha1};

use crate::difflib::get_close_matches;
use crate::privacy;
use crate::text::{dedupe, detect, fold, groups, lower, norm, py_split, tokenize, word_re};

pub type Res<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS docs(
  id TEXT PRIMARY KEY, title TEXT, source TEXT, kind TEXT, project TEXT, tags TEXT, lang TEXT,
  status TEXT DEFAULT 'active', replaces TEXT, hash TEXT, tokens INTEGER, mtime REAL, size INTEGER,
  created REAL, updated REAL, tool TEXT, text TEXT, uses INTEGER DEFAULT 0, last_used REAL);
CREATE INDEX IF NOT EXISTS docs_hash ON docs(hash);
CREATE INDEX IF NOT EXISTS docs_proj ON docs(project, updated);
CREATE TABLE IF NOT EXISTS chunks(id INTEGER PRIMARY KEY, doc TEXT, n INTEGER, head TEXT, text TEXT);
CREATE INDEX IF NOT EXISTS chunks_doc ON chunks(doc);
CREATE VIRTUAL TABLE IF NOT EXISTS fts USING fts5(title, body, tokenize='unicode61 remove_diacritics 0');
CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v TEXT);
CREATE TABLE IF NOT EXISTS cache(key TEXT PRIMARY KEY, gen INTEGER, val TEXT, ts REAL);
CREATE TABLE IF NOT EXISTS events(ts REAL, tool TEXT, kind TEXT, q TEXT, hits INTEGER, out_tokens INTEGER,
  full_tokens INTEGER, cached INTEGER, ms REAL);
CREATE TABLE IF NOT EXISTS ledger(key TEXT PRIMARY KEY, ts REAL);
";
const CHUNK_WORDS: usize = 90;

/// On-disk schema version (PRAGMA user_version). Python-era stores report 0.
/// Bump together with a new step in `Store::migrate_schema`.
pub const SCHEMA_VERSION: i64 = 1;

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Python round(x) (banker's rounding).
pub fn est_tokens(text: &str) -> i64 {
    let n = text.chars().count() as f64 / 3.6;
    (n.round_ties_even() as i64).max(1)
}

/// Python round(x, nd): correctly rounded from the exact binary value (half-even on exact
/// ties). Formatting does the same; `(x * 10^nd).round()` does not (8.06145 -> 8.0614 vs 8.0615).
pub fn round_to(x: f64, nd: i32) -> f64 {
    if !x.is_finite() { return x; }
    let v: f64 = format!("{:.*}", nd.max(0) as usize, x).parse().unwrap_or(x);
    if v == 0.0 { 0.0 } else { v }
}

pub fn sha1_hex(s: &str) -> String {
    let mut h = Sha1::new();
    h.update(s.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn re(pat: &'static str, cell: &'static OnceLock<Regex>) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).unwrap())
}

macro_rules! rx {
    ($p:expr) => {{
        static C: OnceLock<Regex> = OnceLock::new();
        re($p, &C)
    }};
}

pub fn clean_md(text: &str) -> String {
    let t = rx!(r"\[\[([^\]|]+)\|([^\]]+)\]\]").replace_all(text, "$2");
    let t = rx!(r"\[\[([^\]]+)\]\]").replace_all(&t, "$1");
    let t = rx!(r"!?\[([^\]]*)\]\([^)]*\)").replace_all(&t, "$1");
    let t = rx!(r"```[a-zA-Z0-9_-]*\n?").replace_all(&t, "");
    let t = rx!(r"(\*\*|__|`)").replace_all(&t, "");
    let t = rx!(r"(?m)^\s*[-*]\s+\[[ xX]\]\s+").replace_all(&t, "- ");
    let t = rx!(r"(?m)^[ \t]*\|?[ \t:|-]{3,}\|?[ \t]*$").replace_all(&t, "");
    let t = rx!(r"(?m)^[ \t]*\|(.+)\|[ \t]*$").replace_all(&t, |c: &regex::Captures| {
        c[1].split('|').map(str::trim).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("; ")
    });
    t.into_owned()
}

/// Python re.split(r"(?<=[.!?])\s+|\n", s): whitespace runs after sentence punctuation, or a newline.
pub fn split_sentences(s: &str, newline_run: bool) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut i = 0;
    while i < chars.len() {
        let (pos, c) = chars[i];
        let after_punct = i > 0 && matches!(chars[i - 1].1, '.' | '!' | '?');
        if after_punct && c.is_whitespace() {
            let mut j = i;
            while j < chars.len() && chars[j].1.is_whitespace() {
                j += 1;
            }
            out.push(&s[start..pos]);
            start = if j < chars.len() { chars[j].0 } else { s.len() };
            i = j;
            continue;
        }
        if c == '\n' {
            let mut j = i + 1;
            if newline_run {
                while j < chars.len() && chars[j].1 == '\n' {
                    j += 1;
                }
            }
            out.push(&s[start..pos]);
            start = if j < chars.len() { chars[j].0 } else { s.len() };
            i = j;
            continue;
        }
        i += 1;
    }
    out.push(&s[start..]);
    out
}

/// -> [(heading, chunk_text)] paragraph-aware, ~`words` words each.
pub fn split_chunks(text: &str) -> Vec<(String, String)> {
    let words = CHUNK_WORDS;
    let mut out: Vec<(String, String)> = Vec::new();
    let mut head = String::new();
    let mut buf: Vec<String> = Vec::new();
    let mut count = 0usize;
    fn flush(out: &mut Vec<(String, String)>, head: &str, buf: &mut Vec<String>, count: &mut usize) {
        if !buf.is_empty() {
            out.push((head.to_string(), buf.join("\n").trim().to_string()));
        }
        buf.clear();
        *count = 0;
    }
    let cleaned = clean_md(text);
    let heading = rx!(r"^#{1,6}\s+(.*)");
    for para in rx!(r"\n\s*\n").split(&cleaned) {
        let mut para = para.trim().to_string();
        if para.is_empty() {
            continue;
        }
        if let Some(m) = heading.captures(&para) {
            flush(&mut out, &head, &mut buf, &mut count);
            head = m[1].trim().to_string();
            let end = m.get(0).unwrap().end();
            para = para[end..].trim().to_string();
            if para.is_empty() {
                continue;
            }
        }
        let n = py_split(&para).len();
        if n as f64 > words as f64 * 1.6 {
            flush(&mut out, &head, &mut buf, &mut count);
            let mut cur: Vec<String> = Vec::new();
            let mut c = 0usize;
            for s in split_sentences(&para, false) {
                let k = py_split(s).len();
                if c + k > words && !cur.is_empty() {
                    buf = std::mem::take(&mut cur);
                    flush(&mut out, &head, &mut buf, &mut count);
                    c = 0;
                }
                cur.push(s.to_string());
                c += k;
            }
            buf = cur;
            flush(&mut out, &head, &mut buf, &mut count);
            continue;
        }
        if count + n > words && !buf.is_empty() {
            flush(&mut out, &head, &mut buf, &mut count);
        }
        buf.push(para);
        count += n;
    }
    flush(&mut out, &head, &mut buf, &mut count);
    out.into_iter().filter(|(_, t)| !t.is_empty()).collect()
}

pub fn value_of(v: ValueRef) -> Value {
    match v {
        ValueRef::Null => Value::Null,
        ValueRef::Integer(i) => json!(i),
        ValueRef::Real(f) => json!(f),
        ValueRef::Text(t) => Value::String(String::from_utf8_lossy(t).into_owned()),
        ValueRef::Blob(b) => Value::String(String::from_utf8_lossy(b).into_owned()),
    }
}

/// sqlite3.Row -> dict, keeping column order.
pub fn row_map(row: &Row) -> rusqlite::Result<Map<String, Value>> {
    let stmt = row.as_ref();
    let mut m = Map::new();
    for i in 0..stmt.column_count() {
        m.insert(stmt.column_name(i)?.to_string(), value_of(row.get_ref(i)?));
    }
    Ok(m)
}

pub fn query_maps(db: &Connection, sql: &str, args: &[SqlValue]) -> Res<Vec<Map<String, Value>>> {
    let mut st = db.prepare(sql)?;
    let rows = st.query_map(params_from_iter(args.iter()), row_map)?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn query_value(db: &Connection, sql: &str, args: &[SqlValue]) -> Res<Value> {
    Ok(db.query_row(sql, params_from_iter(args.iter()), |r| Ok(value_of(r.get_ref(0)?)))?)
}

/// Options for one write.
#[derive(Clone, Default)]
pub struct AddOpts {
    pub id: Option<String>,
    pub source: Option<String>,
    pub kind: Option<String>,
    pub project: Option<String>,
    pub title: Option<String>,
    pub tags: Option<String>,
    pub status: Option<String>,
    pub tool: Option<String>,
    pub mtime: f64,
    pub size: i64,
}

#[derive(Clone)]
pub struct SearchOpts<'a> {
    pub limit: i64,
    pub project: Option<&'a str>,
    pub strict: bool,
    pub kinds: Option<Vec<String>>,
    pub min_coverage: f64,
    pub tool: &'a str,
}

impl Default for SearchOpts<'_> {
    fn default() -> Self {
        SearchOpts { limit: 5, project: None, strict: false, kinds: None, min_coverage: 0.0, tool: "" }
    }
}

pub struct Store {
    pub home: PathBuf,
    pub db: Connection,
    aliases: Option<HashMap<String, Vec<String>>>,
}

fn in_list(n: usize) -> String {
    vec!["?"; n].join(",")
}

fn s(v: &str) -> SqlValue {
    SqlValue::Text(v.to_string())
}

impl Store {
    pub fn open(home: &Path) -> Res<Store> {
        fs::create_dir_all(home)?;
        #[cfg(unix)]
        let _ = fs::set_permissions(home, fs::Permissions::from_mode(0o700));
        let existed = home.join("recall.db").is_file();
        let db = Connection::open(home.join("recall.db"))?;
        db.busy_timeout(Duration::from_secs(10))?;
        let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if version > SCHEMA_VERSION {
            return Err(format!(
                "{} uses schema {version}, newer than this recall {} supports ({SCHEMA_VERSION}); run `recall upgrade`",
                home.join("recall.db").display(), env!("CARGO_PKG_VERSION")).into());
        }
        let has_docs: bool = existed && db.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name='docs'", [], |r| r.get::<_, i64>(0))? > 0;
        if has_docs && version < SCHEMA_VERSION {
            // Keep a copy of the pre-upgrade store before touching its schema.
            backup_db(&db, home, &format!("schema{version}"))?;
        }
        db.pragma_update(None, "journal_mode", "WAL")?;
        db.pragma_update(None, "synchronous", "NORMAL")?;
        db.execute_batch(SCHEMA)?;
        let cols: HashSet<String> = {
            let mut st = db.prepare("PRAGMA table_info(docs)")?;
            let v = st.query_map([], |r| r.get::<_, String>(1))?.collect::<Result<_, _>>()?;
            v
        };
        if !cols.contains("uses") {
            db.execute("ALTER TABLE docs ADD COLUMN uses INTEGER DEFAULT 0", [])?;
        }
        if !cols.contains("last_used") {
            db.execute("ALTER TABLE docs ADD COLUMN last_used REAL", [])?;
        }
        db.execute("CREATE INDEX IF NOT EXISTS docs_uses ON docs(uses, last_used)", [])?;
        if version < SCHEMA_VERSION {
            Self::migrate_schema(&db, version)?;
        }
        Ok(Store { home: home.to_path_buf(), db, aliases: None })
    }

    /// Ordered, idempotent schema steps from `from` to SCHEMA_VERSION.
    fn migrate_schema(db: &Connection, from: i64) -> Res<()> {
        if from < 1 {
            // 0 -> 1 (Python -> Rust): columns/indexes above are ensured; drop cached
            // search results so nothing produced by the old engine is served.
            db.execute("DELETE FROM cache", [])?;
        }
        db.pragma_update(None, "user_version", SCHEMA_VERSION)?;
        Ok(())
    }

    /// Re-read aliases.json on the next search (long-lived connections).
    pub fn reset_aliases(&mut self) {
        self.aliases = None;
    }

    fn gen(&self) -> Res<i64> {
        let v: Option<String> = self.db.query_row("SELECT v FROM meta WHERE k='gen'", [], |r| r.get(0)).optional()?;
        Ok(v.and_then(|s| s.trim().parse().ok()).unwrap_or(0))
    }

    fn bump(&self) -> Res<()> {
        self.db.execute(
            "INSERT INTO meta VALUES('gen','1') ON CONFLICT(k) DO UPDATE SET v=CAST(v AS INTEGER)+1",
            [],
        )?;
        Ok(())
    }

    // ------------------------------------------------------------------ write
    /// -> (doc_id, state) with state in new | updated | same | dup | empty.
    pub fn add(&self, text: &str, o: AddOpts) -> Res<(Option<String>, &'static str)> {
        let (red, _) = privacy::redact(text);
        let text = red.trim();
        if text.is_empty() {
            return Ok((None, "empty"));
        }
        let kind = o.kind.clone().unwrap_or_else(|| "note".into());
        let status = o.status.clone().unwrap_or_else(|| "active".into());
        let h = sha1_hex(text);
        let dup: Option<String> = self
            .db
            .query_row(
                "SELECT id FROM docs WHERE hash=? AND status='active' AND id!=?",
                params![h, o.id.clone().unwrap_or_default()],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(d) = dup {
            if kind != "file" {
                return Ok((Some(d), "dup"));
            }
        }
        let id = match o.id.clone().filter(|s| !s.is_empty()) {
            Some(i) => i,
            None => format!("{kind}:{}", &h[..12]),
        };
        let old: Option<Option<String>> =
            self.db.query_row("SELECT hash FROM docs WHERE id=?", [&id], |r| r.get(0)).optional()?;
        if let Some(Some(oh)) = &old {
            if *oh == h {
                self.db.execute(
                    "UPDATE docs SET status=?, mtime=?, size=? WHERE id=?",
                    params![status, o.mtime, o.size, id],
                )?;
                return Ok((Some(id), "same"));
            }
        }
        let lang = detect(text);
        let title_src = match o.title.clone().filter(|t| !t.is_empty()) {
            Some(t) => t,
            None => Self::title_of(text, &id),
        };
        let title: String = title_src.trim().chars().take(120).collect();
        let now = now();
        if old.is_some() {
            self.drop_chunks(&id)?;
        }
        let project = o.project.clone();
        let tags = o.tags.clone().unwrap_or_default();
        let tool = o.tool.clone().unwrap_or_default();
        let source = o.source.clone().unwrap_or_else(|| "manual".into());
        self.db.execute(
            "INSERT INTO docs(id,title,source,kind,project,tags,lang,status,hash,tokens,mtime,size,created,updated,tool,text,uses,last_used)\
             VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?, ?,0,NULL) ON CONFLICT(id) DO UPDATE SET title=excluded.title,\
             source=excluded.source,kind=excluded.kind,project=excluded.project,tags=excluded.tags,lang=excluded.lang,\
             status=excluded.status,hash=excluded.hash,tokens=excluded.tokens,mtime=excluded.mtime,size=excluded.size,\
             updated=excluded.updated,tool=excluded.tool,text=excluded.text",
            params![
                id, title, source, kind, project, tags, lang, status, h, est_tokens(text), o.mtime, o.size, now, now,
                tool, text
            ],
        )?;
        let ttoks = tokenize(&format!("{} {} {}", title, project.clone().unwrap_or_else(|| "None".into()), tags), lang)
            .join(" ");
        for (n, (head, chunk)) in split_chunks(text).into_iter().enumerate() {
            self.db.execute("INSERT INTO chunks(doc,n,head,text) VALUES(?,?,?,?)", params![id, n as i64, head, chunk])?;
            let rowid = self.db.last_insert_rowid();
            let body = tokenize(&format!("{head} {chunk}"), lang).join(" ");
            self.db.execute("INSERT INTO fts(rowid,title,body) VALUES(?,?,?)", params![rowid, ttoks, body])?;
        }
        self.bump()?;
        Ok((Some(id), if old.is_some() { "updated" } else { "new" }))
    }

    /// Idempotency ledger for hooks: True the first time a key is seen.
    pub fn once(&mut self, key: &str) -> Res<bool> {
        let n: usize = self
            .db
            .execute("INSERT OR IGNORE INTO ledger VALUES(?,?)", params![key, now()])?;
        Ok(n == 1)
    }

    /// add() wrapped in its own transaction (Python commit=True).
    pub fn add_commit(&mut self, text: &str, o: AddOpts) -> Res<(Option<String>, &'static str)> {
        let tx = self.db.unchecked_transaction()?;
        let r = self.add(text, o)?;
        tx.commit()?;
        Ok(r)
    }

    fn title_of(text: &str, id: &str) -> String {
        if let Some(m) = rx!(r"(?m)^#\s+(.+)$").captures(text) {
            return m[1].to_string();
        }
        if let Some(p) = id.strip_prefix("file:") {
            return py_stem(Path::new(p));
        }
        py_split(text).into_iter().take(8).collect::<Vec<_>>().join(" ")
    }

    fn drop_chunks(&self, id: &str) -> Res<()> {
        let ids: Vec<i64> = {
            let mut st = self.db.prepare("SELECT id FROM chunks WHERE doc=?")?;
            let v = st.query_map([id], |r| r.get(0))?.collect::<Result<_, _>>()?;
            v
        };
        let mut del = self.db.prepare_cached("DELETE FROM fts WHERE rowid=?")?;
        for i in ids {
            del.execute([i])?;
        }
        self.db.execute("DELETE FROM chunks WHERE doc=?", [id])?;
        Ok(())
    }

    pub fn forget(&self, id: &str) -> Res<bool> {
        let tx = self.db.unchecked_transaction()?;
        let removed = self.db.execute("DELETE FROM docs WHERE id=?", [id])? != 0;
        if removed {
            self.drop_chunks(id)?;
            self.bump()?;
        }
        tx.commit()?;
        Ok(removed)
    }

    pub fn correct(&self, old_id: &str, text: &str) -> Res<Option<String>> {
        let tx = self.db.unchecked_transaction()?;
        let Some(old) = self.get(old_id, false)? else { return Ok(None) };
        let opts = AddOpts {
            kind: old["kind"].as_str().map(str::to_owned),
            project: old["project"].as_str().map(str::to_owned),
            title: old["title"].as_str().map(str::to_owned),
            ..AddOpts::default()
        };
        let (new_id, _) = self.add(text, opts)?;
        if let Some(id) = new_id.as_deref().filter(|id| *id != old_id) {
            self.db.execute("UPDATE docs SET status='superseded' WHERE id=?", [old_id])?;
            self.db.execute("UPDATE docs SET replaces=? WHERE id=?", params![old_id, id])?;
            self.bump()?;
        }
        tx.commit()?;
        Ok(new_id)
    }

    pub fn prune(&self, days: i64) -> Res<usize> {
        let cut = now() - days as f64 * 86400.0;
        let tx = self.db.unchecked_transaction()?;
        let n = self.db.execute("DELETE FROM events WHERE ts<?", [cut])?
            + self.db.execute("DELETE FROM ledger WHERE ts<?", [cut])?
            + self.db.execute("DELETE FROM cache WHERE gen<?", [self.gen()?])?;
        self.db.execute("INSERT INTO fts(fts) VALUES('optimize')", [])?;
        tx.commit()?;
        self.db.execute_batch("VACUUM")?;
        Ok(n)
    }

    // ------------------------------------------------------------------ vault indexing
    pub fn index_dir(&mut self, path: &str) -> Res<Map<String, Value>> {
        self.index_dir_with_prune(path, true)
    }

    pub fn index_dir_with_prune(&mut self, path: &str, prune: bool) -> Res<Map<String, Value>> {
        let exts = [".md", ".txt"];
        let root = fs::canonicalize(expand_user(path))?;
        let mut stats: Vec<(&str, i64)> =
            vec![("new", 0), ("updated", 0), ("same", 0), ("private", 0), ("sensitive", 0), ("removed", 0)];
        let bump = |stats: &mut Vec<(&str, i64)>, k: &str| {
            if let Some(e) = stats.iter_mut().find(|e| e.0 == k) {
                e.1 += 1;
            } else if let Some(e) = stats.iter_mut().find(|e| e.0 == "same") {
                e.1 += 1;
            }
        };
        let mut files = Vec::new();
        walk(&root, &mut files);
        files.sort_by(|a, b| a.components().cmp(b.components()));
        let mut seen = HashSet::new();
        let tx = self.db.unchecked_transaction()?;
        for f in files {
            let rel: Vec<String> = f
                .strip_prefix(&root)
                .unwrap_or(&f)
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect();
            let suffix = py_suffix(&f).to_lowercase();
            if !f.is_file() || !exts.contains(&suffix.as_str()) || rel.iter().any(|p| p.starts_with('.')) {
                continue;
            }
            if privacy::sensitive_path(&rel[..rel.len() - 1]) {
                bump(&mut stats, "sensitive");
                continue;
            }
            let fid = format!("file:{}", f.display());
            let Ok(md) = fs::metadata(&f) else { continue };
            #[cfg(unix)]
            let (mtime, size) = (md.mtime() as f64 + md.mtime_nsec() as f64 * 1e-9, md.size() as i64);
            #[cfg(not(unix))]
            let (mtime, size) = (
                md.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64()),
                md.len() as i64,
            );
            let row: Option<(Option<f64>, Option<i64>)> = self
                .db
                .query_row("SELECT mtime,size FROM docs WHERE id=?", [&fid], |r| Ok((r.get(0)?, r.get(1)?)))
                .optional()?;
            if let Some((Some(m), Some(sz))) = row {
                if m == mtime && sz == size {
                    seen.insert(fid);
                    bump(&mut stats, "same");
                    continue;
                }
            }
            let Ok(bytes) = fs::read(&f) else { continue };
            let raw = String::from_utf8_lossy(&bytes).replace('\u{FFFD}', "").replace("\r\n", "\n").replace('\r', "\n");
            let (meta, body) = privacy::frontmatter(&raw);
            if privacy::is_private(&meta) {
                bump(&mut stats, "private");
                continue;
            }
            let status = if privacy::is_retired(&meta) { "retired" } else { "active" };
            let project = match meta.get("project").filter(|p| !p.is_empty()) {
                Some(p) => p.clone(),
                None if rel.len() > 1 => rel[0].clone(),
                None => String::new(),
            };
            let title = meta.get("title").filter(|t| !t.is_empty()).cloned().unwrap_or_else(|| py_stem(&f));
            let (_, state) = self.add(
                &body,
                AddOpts {
                    id: Some(fid.clone()),
                    source: Some(f.display().to_string()),
                    kind: Some("file".into()),
                    project: Some(project),
                    title: Some(title),
                    tags: Some(meta.get("tags").cloned().unwrap_or_default()),
                    status: Some(status.into()),
                    tool: None,
                    mtime,
                    size,
                },
            )?;
            seen.insert(fid);
            bump(&mut stats, state);
        }
        let ids: Vec<String> = if prune {
            let sep = std::path::MAIN_SEPARATOR;
            let prefix = format!("file:{}{sep}", root.display().to_string().trim_end_matches(sep));
            let mut st = self.db.prepare("SELECT id FROM docs WHERE kind='file' AND substr(id,1,length(?1))=?1")?;
            let rows = st.query_map([prefix], |r| r.get(0))?.collect::<Result<_, _>>()?;
            rows
        } else {
            Vec::new()
        };
        let mut removed = 0;
        for id in ids {
            if !seen.contains(&id) {
                self.drop_chunks(&id)?;
                self.db.execute("DELETE FROM docs WHERE id=?", [&id])?;
                removed += 1;
            }
        }
        if let Some(e) = stats.iter_mut().find(|e| e.0 == "removed") {
            e.1 += removed;
        }
        if removed > 0 {
            self.bump()?;
        }
        tx.commit()?;
        Ok(stats.into_iter().map(|(k, v)| (k.to_string(), json!(v))).collect())
    }

    // ------------------------------------------------------------------ search
    fn aliases(&mut self) -> &HashMap<String, Vec<String>> {
        if self.aliases.is_none() {
            let p = self.home.join("aliases.json");
            let raw: Value = fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
            let mut m = HashMap::new();
            if let Value::Object(o) = raw {
                for (k, v) in o {
                    let vals = v
                        .as_array()
                        .map(|a| a.iter().filter_map(|x| x.as_str()).map(|x| fold(&lower(x))).collect())
                        .unwrap_or_default();
                    m.insert(fold(&lower(&k)), vals);
                }
            }
            self.aliases = Some(m);
        }
        self.aliases.as_ref().unwrap()
    }

    fn query_groups(&mut self, query: &str) -> Vec<Vec<String>> {
        let mut gs = groups(query);
        let al = self.aliases().clone();
        if !al.is_empty() {
            let mut extra: Vec<String> = Vec::new();
            for m in word_re().find_iter(query) {
                if let Some(list) = al.get(&fold(&lower(m.as_str()))) {
                    for a in list {
                        extra.extend(dedupe([norm(a, "tr"), norm(a, "en")]));
                    }
                }
            }
            if !extra.is_empty() {
                gs.push(extra);
            }
        }
        gs
    }

    fn vocab_fix(&self, gs: &[Vec<String>]) -> Res<(Vec<Vec<String>>, bool)> {
        self.db.execute("CREATE VIRTUAL TABLE IF NOT EXISTS vocab USING fts5vocab(fts, 'row')", [])?;
        let mut vocab: Option<Vec<String>> = None;
        let mut fixed = Vec::new();
        let mut changed = false;
        for g in gs {
            let mut known = false;
            for v in g {
                let hit: Option<i64> = self.db.query_row("SELECT 1 FROM vocab WHERE term=?", [v], |r| r.get(0)).optional()?;
                if hit.is_some() {
                    known = true;
                    break;
                }
            }
            if known || g[0].chars().count() < 4 {
                fixed.push(g.clone());
                continue;
            }
            if vocab.is_none() {
                let mut st = self.db.prepare("SELECT term FROM vocab")?;
                let v = st.query_map([], |r| r.get::<_, String>(0))?.collect::<Result<Vec<_>, _>>()?;
                vocab = Some(v);
            }
            let near = get_close_matches(&g[0], vocab.as_ref().unwrap(), 2, 0.8);
            changed = changed || !near.is_empty();
            fixed.push(dedupe(g.iter().cloned().chain(near)));
        }
        Ok((fixed, changed))
    }

    fn run(&self, gs: &[Vec<String>], o: &SearchOpts) -> Vec<Map<String, Value>> {
        let q = |v: &String| format!("\"{v}\"");
        let m = if o.strict {
            gs.iter()
                .map(|g| format!("({})", g.iter().map(q).collect::<Vec<_>>().join(" OR ")))
                .collect::<Vec<_>>()
                .join(" AND ")
        } else {
            gs.iter().flatten().map(q).collect::<Vec<_>>().join(" OR ")
        };
        let mut sql = String::from(
            "SELECT c.id cid, c.doc, c.head, c.text, f.body, bm25(fts, 4.0, 1.0) s, \
             d.title, d.source, d.kind, d.project, d.updated, d.tokens, d.tool, d.uses \
             FROM fts f JOIN chunks c ON c.id=f.rowid JOIN docs d ON d.id=c.doc \
             WHERE fts MATCH ? AND d.status='active'",
        );
        let mut args = vec![s(&m)];
        if let Some(p) = o.project {
            sql += " AND d.project=?";
            args.push(s(p));
        }
        if let Some(k) = o.kinds.as_ref().filter(|k| !k.is_empty()) {
            sql += &format!(" AND d.kind IN ({})", in_list(k.len()));
            args.extend(k.iter().map(|x| s(x)));
        }
        sql += " ORDER BY s LIMIT ?";
        args.push(SqlValue::Integer((o.limit * 10).max(40)));
        query_maps(&self.db, &sql, &args).unwrap_or_default()
    }

    /// Python json.dumps([...], sort_keys=True) of the cache key (ensure_ascii, default separators).
    fn cache_key(query: &str, o: &SearchOpts) -> String {
        fn js(s: &str) -> String {
            let mut out = String::from("\"");
            for c in s.chars() {
                match c {
                    '"' => out += "\\\"",
                    '\\' => out += "\\\\",
                    '\n' => out += "\\n",
                    '\r' => out += "\\r",
                    '\t' => out += "\\t",
                    '\u{8}' => out += "\\b",
                    '\u{c}' => out += "\\f",
                    c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                        let mut b = [0u16; 2];
                        for u in c.encode_utf16(&mut b) {
                            out += &format!("\\u{:04x}", u);
                        }
                    }
                    c => out.push(c),
                }
            }
            out + "\""
        }
        let words: Vec<String> = py_split(&lower(query)).into_iter().map(js).collect();
        let project = o.project.map(js).unwrap_or_else(|| "null".into());
        let kinds = match &o.kinds {
            Some(k) => format!("[{}]", k.iter().map(|x| js(x)).collect::<Vec<_>>().join(", ")),
            None => "null".into(),
        };
        let cov = format!("{:?}", o.min_coverage);
        let raw = format!(
            "[[{}], {}, {}, {}, {}, {}]",
            words.join(", "),
            o.limit,
            project,
            if o.strict { "true" } else { "false" },
            kinds,
            cov
        );
        sha1_hex(&raw)
    }

    /// -> hits sorted best-first. One hit per note, near-duplicates removed.
    pub fn search(&mut self, query: &str, o: &SearchOpts) -> Res<Vec<Map<String, Value>>> {
        let t0 = now();
        let key = Self::cache_key(query, o);
        let gen = self.gen()?;
        let cached: Option<String> = self
            .db
            .query_row("SELECT val FROM cache WHERE key=? AND gen=?", params![key, gen], |r| r.get(0))
            .optional()?;
        if let Some(val) = cached {
            if let Ok(Value::Array(a)) = serde_json::from_str::<Value>(&val) {
                let hits: Vec<Map<String, Value>> = a.into_iter().filter_map(|v| v.as_object().cloned()).collect();
                self.log(o.tool, "search", query, &hits, 1, t0, None)?;
                return Ok(hits);
            }
        }
        let mut gs = self.query_groups(query);
        if gs.is_empty() {
            return Ok(vec![]);
        }
        let mut rows = self.run(&gs, o);
        if rows.is_empty() {
            let (gs2, changed) = self.vocab_fix(&gs)?;
            if changed {
                rows = self.run(&gs2, o);
                gs = gs2;
            }
        }
        let hits = rank(&rows, &gs, o.limit, o.min_coverage);
        // one transaction for cache + event, like Python's implicit transaction before commit()
        let tx = self.db.unchecked_transaction()?;
        self.db.execute("DELETE FROM cache WHERE gen<?", [gen])?;
        self.db.execute(
            "INSERT OR REPLACE INTO cache VALUES(?,?,?,?)",
            params![key, gen, serde_json::to_string(&hits)?, now()],
        )?;
        self.log(o.tool, "search", query, &hits, 0, t0, None)?;
        tx.commit()?;
        Ok(hits)
    }

    // ------------------------------------------------------------------ misc
    pub fn touch(&self, ids: &[String]) -> Res<()> {
        let ids = dedupe(ids.iter().cloned());
        if ids.is_empty() {
            return Ok(());
        }
        let now = now();
        let tx = self.db.unchecked_transaction()?;
        for i in ids {
            self.db.execute("UPDATE docs SET uses=COALESCE(uses,0)+1, last_used=? WHERE id=?", params![now, i])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn get(&self, id: &str, count_use: bool) -> Res<Option<Map<String, Value>>> {
        let rows = query_maps(&self.db, "SELECT * FROM docs WHERE id=?", &[s(id)])?;
        let Some(mut d) = rows.into_iter().next() else { return Ok(None) };
        if count_use {
            self.touch(&[id.to_string()])?;
            let uses = d.get("uses").and_then(Value::as_i64).unwrap_or(0) + 1;
            d.insert("uses".into(), json!(uses));
            d.insert("last_used".into(), json!(now()));
        }
        Ok(Some(d))
    }

    pub fn recent(&self, project: Option<&str>, limit: i64) -> Res<Vec<Map<String, Value>>> {
        let mut sql = String::from("SELECT * FROM docs WHERE status='active'");
        let mut args = vec![];
        if let Some(p) = project {
            sql += " AND project=?";
            args.push(s(p));
        }
        sql += " ORDER BY updated DESC LIMIT ?";
        args.push(SqlValue::Integer(limit));
        query_maps(&self.db, &sql, &args)
    }

    #[allow(clippy::too_many_arguments)]
    fn log(&self, tool: &str, kind: &str, q: &str, hits: &[Map<String, Value>], cached: i64, t0: f64, out_tokens: Option<i64>) -> Res<()> {
        let full: i64 = hits.iter().map(|h| h.get("doc_tokens").and_then(Value::as_i64).unwrap_or(0)).sum();
        let out = out_tokens.unwrap_or_else(|| {
            hits.iter().map(|h| est_tokens(h.get("text").and_then(Value::as_str).unwrap_or(""))).sum()
        });
        let q: String = q.chars().take(200).collect();
        self.db.execute(
            "INSERT INTO events VALUES(?,?,?,?,?,?,?,?,?)",
            params![now(), tool, kind, q, hits.len() as i64, out, full, cached, (now() - t0) * 1000.0],
        )?;
        Ok(())
    }

    pub fn log_context(&self, tool: &str, query: &str, hits: &[Map<String, Value>], delivered: i64, t0: f64) -> Res<()> {
        self.log(tool, "context", query, hits, 0, t0, Some(delivered))
    }

    pub fn stats(&self) -> Res<Map<String, Value>> {
        let db = &self.db;
        let q = |sql: &str| query_value(db, sql, &[]);
        let ev = db.query_row(
            "SELECT COUNT(*), COALESCE(SUM(out_tokens),0), COALESCE(SUM(full_tokens),0), \
             COALESCE(SUM(cached),0), COALESCE(AVG(ms),0) FROM events WHERE kind='context'",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)),
        )?;
        let (n, out, full) = ev;
        let se = db.query_row(
            "SELECT COUNT(*), COALESCE(SUM(cached),0), COALESCE(AVG(ms),0) FROM events WHERE kind='search'",
            [],
            |r| Ok((value_of(r.get_ref(0)?), value_of(r.get_ref(1)?), value_of(r.get_ref(2)?))),
        )?;
        let avg_ms = match se.2 {
            Value::Number(ref x) if x.is_f64() => json!(round_to(x.as_f64().unwrap(), 2)),
            other => other,
        };
        let top = query_maps(
            db,
            "SELECT id, title, kind, project, COALESCE(uses,0) AS uses, last_used FROM docs \
             WHERE status='active' ORDER BY COALESCE(uses,0) DESC, updated DESC LIMIT 5",
            &[],
        )?;
        let pairs = |sql: &str, dash: bool| -> Res<Map<String, Value>> {
            let mut st = db.prepare(sql)?;
            let rows = st.query_map([], |r| Ok((value_of(r.get_ref(0)?), value_of(r.get_ref(1)?))))?;
            let mut m = Map::new();
            for row in rows {
                let (k, v) = row?;
                let key = match k {
                    Value::String(s) if !(dash && s.is_empty()) => s,
                    Value::Null if !dash => "null".into(),
                    Value::String(_) | Value::Null => "-".into(),
                    other => other.to_string(),
                };
                m.insert(key, v);
            }
            Ok(m)
        };
        let saved_pct = if full != 0 { json!(round_to((full - out) as f64 / full as f64 * 100.0, 1)) } else { json!(0.0) };
        let db_mb = fs::metadata(self.home.join("recall.db")).map(|m| m.len()).unwrap_or(0) as f64 / 1e6;
        let mut m = Map::new();
        m.insert("docs".into(), q("SELECT COUNT(*) FROM docs WHERE status='active'")?);
        m.insert("retired".into(), q("SELECT COUNT(*) FROM docs WHERE status!='active'")?);
        m.insert("chunks".into(), q("SELECT COUNT(*) FROM chunks")?);
        m.insert("by_kind".into(), Value::Object(pairs("SELECT kind, COUNT(*) FROM docs GROUP BY kind", false)?));
        m.insert("by_tool".into(), Value::Object(pairs("SELECT tool, COUNT(*) FROM docs GROUP BY tool", true)?));
        m.insert("searches".into(), se.0);
        m.insert("search_cache_hits".into(), se.1);
        m.insert("search_avg_ms".into(), avg_ms);
        m.insert("contexts".into(), json!(n));
        m.insert("tokens_delivered".into(), json!(out));
        m.insert("tokens_if_full_notes".into(), json!(full));
        m.insert("tokens_saved".into(), json!((full - out).max(0)));
        m.insert("saved_percent".into(), saved_pct);
        m.insert("db_mb".into(), json!(round_to(db_mb, 2)));
        m.insert("never_used".into(), q("SELECT COUNT(*) FROM docs WHERE status='active' AND COALESCE(uses,0)=0")?);
        m.insert("used_once_plus".into(), q("SELECT COUNT(*) FROM docs WHERE status='active' AND COALESCE(uses,0)>=1")?);
        m.insert("top_used".into(), Value::Array(top.into_iter().map(Value::Object).collect()));
        Ok(m)
    }

    pub fn clean(&mut self, days: i64, never_used: bool, min_uses: i64, kinds: Option<Vec<String>>, execute: bool) -> Res<Map<String, Value>> {
        let cut = now() - days as f64 * 86400.0;
        let mut sql = String::from(
            "SELECT id, title, kind, project, COALESCE(uses,0) AS uses, created, updated, last_used \
             FROM docs WHERE status='active' AND kind!='file' AND COALESCE(created,updated)< ? \
             AND COALESCE(uses,0) <= ?",
        );
        let mut args = vec![SqlValue::Real(cut), SqlValue::Integer(min_uses)];
        if let Some(k) = kinds.as_ref().filter(|k| !k.is_empty()) {
            sql += &format!(" AND kind IN ({})", in_list(k.len()));
            args.extend(k.iter().map(|x| s(x)));
        }
        if never_used {
            sql += " AND COALESCE(uses,0)=0";
        }
        sql += " ORDER BY COALESCE(last_used, updated) ASC, id";
        let rows = query_maps(&self.db, &sql, &args)?;
        let mut n = 0i64;
        if execute && !rows.is_empty() {
            let tx = self.db.unchecked_transaction()?;
            for r in &rows {
                let id = r["id"].as_str().unwrap_or_default();
                self.drop_chunks(id)?;
                n += self.db.execute("DELETE FROM docs WHERE id=?", [id])? as i64;
            }
            if n > 0 {
                self.bump()?;
                self.db.execute("INSERT INTO fts(fts) VALUES('optimize')", [])?;
            }
            tx.commit()?;
            if n > 0 {
                self.db.execute_batch("VACUUM")?;
            }
        }
        let mut m = Map::new();
        m.insert("candidates".into(), json!(rows.len()));
        m.insert("deleted".into(), json!(n));
        m.insert("rows".into(), Value::Array(rows.into_iter().map(Value::Object).collect()));
        Ok(m)
    }
}

type Best = (f64, Map<String, Value>, HashSet<String>);

fn rank(rows: &[Map<String, Value>], gs: &[Vec<String>], limit: i64, min_coverage: f64) -> Vec<Map<String, Value>> {
    let now = now();
    let f = |r: &Map<String, Value>, k: &str| r.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let st = |r: &Map<String, Value>, k: &str| r.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    // insertion-ordered "best per doc"
    let mut order: Vec<String> = Vec::new();
    let mut best: HashMap<String, Best> = HashMap::new();
    for r in rows {
        let body: HashSet<String> = st(r, "body").split_whitespace().map(String::from).collect();
        let cov = gs.iter().filter(|g| g.iter().any(|v| body.contains(v))).count() as f64 / gs.len() as f64;
        if cov < min_coverage {
            continue;
        }
        let fresh = 1.0 + 0.15 / (1.0 + (now - f(r, "updated")) / 2592000.0);
        let weight = if st(r, "kind") == "turn" { 0.85 } else { 1.0 };
        let uses = r.get("uses").and_then(Value::as_i64).unwrap_or(0);
        let popularity = 1.0 + 0.10 * (uses as f64 / (uses as f64 + 3.0));
        let score = -f(r, "s") * (0.4 + 0.6 * cov) * fresh * weight * popularity;
        let doc = st(r, "doc");
        let better = best.get(&doc).is_none_or(|cur| score > cur.0);
        if better {
            let mut h = Map::new();
            h.insert("id".into(), json!(doc));
            h.insert("score".into(), json!(round_to(score, 4)));
            h.insert("coverage".into(), json!(round_to(cov, 2)));
            for k in ["title", "head", "text", "source", "kind", "project", "tool"] {
                h.insert(k.into(), r.get(k).cloned().unwrap_or(Value::Null));
            }
            h.insert("doc_tokens".into(), r.get("tokens").cloned().unwrap_or(Value::Null));
            h.insert("uses".into(), json!(uses));
            if !best.contains_key(&doc) {
                order.push(doc.clone());
            }
            best.insert(doc, (score, h, body));
        }
    }
    let mut hits: Vec<(f64, Map<String, Value>, HashSet<String>)> =
        order.into_iter().map(|d| best.remove(&d).unwrap()).collect();
    // sort on the rounded score, like Python's key=-h["score"] (stable)
    hits.sort_by(|a, b| {
        let (x, y) = (a.1["score"].as_f64().unwrap(), b.1["score"].as_f64().unwrap());
        y.partial_cmp(&x).unwrap_or(std::cmp::Ordering::Equal)
    });
    let top = hits.first().map(|h| h.1["score"].as_f64().unwrap()).unwrap_or(0.0);
    let mut out = Vec::new();
    let mut seen_sig: Vec<HashSet<String>> = Vec::new();
    for (_, h, sig) in hits {
        let sc = h["score"].as_f64().unwrap();
        if sc < top * 0.3 {
            break;
        }
        let dup = seen_sig.iter().any(|s2| {
            let inter = sig.intersection(s2).count() as f64;
            let uni = sig.union(s2).count().max(1) as f64;
            inter / uni > 0.8
        });
        if dup {
            continue;
        }
        seen_sig.push(sig);
        out.push(h);
        if out.len() as i64 >= limit {
            break;
        }
    }
    out
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// Consistent online copy of the store into `<home>/backups/recall-<tag>-<unix>.db`
/// (VACUUM INTO); keeps the newest 10 backups. Returns the backup path.
pub fn backup_db(db: &Connection, home: &Path, tag: &str) -> Res<PathBuf> {
    let dir = home.join("backups");
    fs::create_dir_all(&dir)?;
    let safe: String = tag.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
    let mut path = dir.join(format!("recall-{safe}-{}.db", now() as i64));
    let mut n = 1;
    while path.exists() { path = dir.join(format!("recall-{safe}-{}-{n}.db", now() as i64)); n += 1; }
    db.execute("VACUUM INTO ?1", [path.to_string_lossy().as_ref()])?;
    let mut olds: Vec<PathBuf> = fs::read_dir(&dir)?.flatten().map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("recall-") && n.ends_with(".db")))
        .collect();
    olds.sort_by_key(|p| fs::metadata(p).and_then(|m| m.modified()).ok());
    while olds.len() > 10 { let _ = fs::remove_file(olds.remove(0)); }
    Ok(path)
}

pub fn expand_user(p: &str) -> PathBuf {
    if let Some(rest) = p.strip_prefix('~') {
        if rest.is_empty() || rest.starts_with('/') || rest.starts_with('\\') {
            // HOME first (Unix, and lets tests/CI override on Windows), then USERPROFILE.
            if let Some(h) = std::env::var("HOME").ok().or_else(|| std::env::var("USERPROFILE").ok()).filter(|h| !h.is_empty()) {
                return PathBuf::from(format!("{h}{rest}"));
            }
        }
    }
    PathBuf::from(p)
}

/// pathlib suffix: last ".xxx" of the name, ignoring a leading dot.
fn py_suffix(p: &Path) -> String {
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match name.rfind('.') {
        Some(i) if i > 0 && i < name.len() - 1 => name[i..].to_string(),
        _ => String::new(),
    }
}

fn py_stem(p: &Path) -> String {
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let suf = py_suffix(p);
    name[..name.len() - suf.len()].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_and_tokens() {
        assert_eq!(est_tokens("abc"), 1);
        let c = split_chunks("# Title\n\nHello **world**.\n\n| a | b |\n|---|---|\n| 1 | 2 |");
        assert_eq!(c[0].0, "Title");
        assert!(c[0].1.contains("Hello world."));
        assert!(c[0].1.contains("a; b"));
    }

    #[test]
    fn sentence_split() {
        assert_eq!(split_sentences("A. B\nC", false), vec!["A.", "B", "C"]);
        assert_eq!(split_sentences("A.\n\nB\n\nC", true), vec!["A.", "B", "C"]);
    }
}
