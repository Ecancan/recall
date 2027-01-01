//! Rust port of the legacy Python suite tests/test_recall.py (tag python-final).
//! Black-box: every check goes through the built `recall` binary; internal state is
//! observed via sqlite on recall.db. Test names match the Python originals.

mod common;
use common::*;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn vault(s: &Sandbox) -> PathBuf {
    let v = s.root.join("vault");
    write(
        &v.join("Projeler/ev.md"),
        "---\ntitle: Ev Otomasyonu\nproject: ev\n---\n# Ev\n\n## Mutfak\nMutfak ışıkları tezgah ve tavan olmak üzere iki gruptur. \
         Tezgah ışığı light.wiz_a06aa4 entity'sidir.\n\n## Yatak odası\nYatak odasında yedi lamba var.\n",
    );
    write(&v.join("Projeler/n8n.md"), "# n8n\n\nThe workflow runs every morning and sends a daily report to Obsidian.\n");
    write(&v.join("Projeler/gizli.md"), "---\nprivate: true\n---\nBu not asla görünmemeli xyzsecretword\n");
    write(&v.join("Projeler/eski.md"), "---\nstatus: superseded\n---\nEski kural oldkuralword\n");
    write(&v.join("şifreler/banka.md"), "banka parolasi bankasecretword\n");
    v
}

fn hits(s: &Sandbox, q: &str) -> Vec<Value> {
    s.json(&["search", q, "--json"]).as_array().unwrap().clone()
}

fn saved_id(out: &str) -> String {
    out.split_whitespace().last().unwrap().to_string()
}

fn index(s: &Sandbox, v: &Path) -> String {
    s.out(&["index", v.to_str().unwrap()])
}

#[test]
fn test_turkish_normalization() {
    let s = Sandbox::new("tr");
    // tr_lower: dotted/dotless I; norm: stemming + ascii folding (observed via search)
    s.out(&["save", "İSTANBUL IŞIK ayarları burada", "--title", "upper"]);
    s.out(&["save", "Mutfak ışıkları açık ve otomasyonlarında sorun yok", "--title", "tr"]);
    s.out(&["save", "the quick brown fox jumps over the lazy dog", "--title", "en"]);
    s.out(&["save", "привет мир как дела", "--title", "ru"]);
    assert_eq!(hits(&s, "istanbul ışık")[0]["title"], "upper");
    // "ışıkları" and "IŞIK" share the stem "isik": both match (tie, same as Python)
    let titles: Vec<_> = hits(&s, "isiklar").iter().map(|h| h["title"].as_str().unwrap().to_string()).collect();
    assert!(titles.contains(&"tr".into()) && titles.contains(&"upper".into()), "{titles:?}");
    assert_eq!(hits(&s, "otomasyon")[0]["title"], "tr");
    // detect(): stored as docs.lang
    let db = s.db();
    let lang = |t: &str| -> String {
        db.query_row("SELECT lang FROM docs WHERE title=?", [t], |r| r.get(0)).unwrap()
    };
    assert_eq!(lang("tr"), "tr");
    assert_eq!(lang("en"), "en");
    assert_eq!(lang("ru"), "xx");
}

#[test]
fn test_search_tr_en_and_ascii_query() {
    let s = Sandbox::new("search");
    let v = vault(&s);
    index(&s, &v);
    assert_eq!(hits(&s, "mutfak ışıkları")[0]["title"], "Ev Otomasyonu");
    assert_eq!(hits(&s, "mutfak isiklari")[0]["title"], "Ev Otomasyonu");
    assert_eq!(hits(&s, "daily report workflow")[0]["title"], "n8n");
    assert!(hits(&s, "zzzqqq").is_empty());
}

#[test]
fn test_privacy_private_sensitive_retired() {
    let s = Sandbox::new("privacy");
    let v = vault(&s);
    let out = index(&s, &v);
    assert!(out.contains("private=1") && out.contains("sensitive=1"), "{out}");
    for w in ["xyzsecretword", "bankasecretword", "oldkuralword"] {
        assert!(hits(&s, w).is_empty(), "{w}");
        assert_eq!(s.out(&["search", w]), "no match\n");
    }
}

#[test]
fn test_secrets_redacted() {
    let s = Sandbox::new("secrets");
    let token = format!("ghp_{}", "aB3dE5gH7jK9mN1pQ3sT5vW7yZ9bC1dE3fG5");
    let text = format!("deploy token {token} and password=hunter2222 db postgres://u:pa55word99@host/db");
    let id = saved_id(&s.out(&["save", &text]));
    let t = s.out(&["show", &id]);
    assert!(!t.contains("ghp_") && !t.contains("hunter2222") && !t.contains("pa55word99") && t.contains("[REDACTED"), "{t}");
    // stored text is redacted too, not only the rendering
    let stored: String = s.db().query_row("SELECT text FROM docs WHERE id=?", [&id], |r| r.get(0)).unwrap();
    assert!(!stored.contains("hunter2222") && !stored.contains("pa55word99") && !stored.contains("ghp_"), "{stored}");
}

#[test]
fn test_incremental_and_prune() {
    let s = Sandbox::new("incr");
    let v = vault(&s);
    assert!(index(&s, &v).contains("new=3"));
    let r = index(&s, &v);
    assert!(r.contains("same=3") && !r.contains("new="), "{r}");
    write(&v.join("Projeler/n8n.md"), "# n8n\n\nYeni içerik: kubernetes cluster kurulumu.\n");
    assert!(index(&s, &v).contains("updated=1"));
    assert!(!hits(&s, "kubernetes").is_empty());
    std::fs::remove_file(v.join("Projeler/n8n.md")).unwrap();
    assert!(index(&s, &v).contains("removed=1"));
    assert!(hits(&s, "kubernetes").is_empty());
}

#[test]
fn test_dedup_and_correct() {
    let s = Sandbox::new("dedup");
    let a = s.out(&["save", "Wifi şifresi router etiketinde yazıyor.", "--title", "wifi"]);
    let b = s.out(&["save", "Wifi şifresi router etiketinde yazıyor.", "--title", "wifi"]);
    assert!(a.starts_with("saved ") && b.starts_with("already known: "), "{a} {b}");
    let a = saved_id(&a);
    assert_eq!(a, saved_id(&b));
    let c = s.out(&["correct", &a, "Wifi şifresi kasada saklanıyor."]);
    let new = c.trim().strip_prefix("corrected -> ").expect(&c).to_string();
    let ids: Vec<_> = hits(&s, "wifi şifresi").iter().map(|h| h["id"].as_str().unwrap().to_string()).collect();
    assert_eq!(ids, vec![new]);
    let status: String = s.db().query_row("SELECT status FROM docs WHERE id=?", [&a], |r| r.get(0)).unwrap();
    assert_eq!(status, "superseded");
}

#[test]
fn test_cache_invalidates_on_write() {
    let s = Sandbox::new("cache");
    s.out(&["save", "Kahve makinesi mutfakta duruyor."]);
    assert_eq!(hits(&s, "kahve makinesi").len(), 1);
    // generation is stable between reads (Python: s._gen() == s._gen()) => second search is a cache hit
    hits(&s, "kahve makinesi");
    let cached: i64 = s
        .db()
        .query_row("SELECT SUM(cached) FROM events WHERE kind='search'", [], |r| r.get(0))
        .unwrap();
    assert_eq!(cached, 1);
    s.out(&["save", "Kahve değirmeni dolapta."]);
    assert_eq!(hits(&s, "kahve").len(), 2);
}

#[test]
fn test_typo_tolerance() {
    let s = Sandbox::new("typo");
    s.out(&["save", "Home Assistant otomasyonlari yaml dosyasinda tutuluyor.", "--title", "ha"]);
    assert!(!hits(&s, "otomasyonalri").is_empty());
    assert!(hits(&s, "qqqqwwww").is_empty());
}

#[test]
fn test_context_is_small_and_empty_when_irrelevant() {
    let s = Sandbox::new("ctx");
    let v = vault(&s);
    index(&s, &v);
    let out = s.out(&["context", "mutfak ışıkları entity", "--budget", "120"]);
    let out = out.strip_suffix('\n').unwrap();
    assert!(out.starts_with("Recall:") && out.contains("light.wiz_a06aa4"), "{out}");
    assert!(out.chars().count() as f64 / 3.6 <= 140.0, "{}", out.chars().count());
    assert_eq!(s.out(&["context", "kuantum fiziği formülleri"]), "\n");
    let st = s.json(&["stats", "--json"]);
    assert!(st["tokens_saved"].as_f64().unwrap() > 0.0, "{st}");
}

#[test]
fn test_hooks_roundtrip_and_idempotent() {
    let s = Sandbox::new("hooks");
    s.out(&["save", "Karar: veritabanı olarak SQLite kullanılacak çünkü bağımlılık istemiyoruz.", "--title", "karar"]);
    let (code, out) = s.run_stdin(
        &["hook", "claude", "prompt"],
        r#"{"prompt": "önceki karar veritabanı olarak ne kullanacağız sqlite mi", "cwd": "/x/proj"}"#,
    );
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(&out).expect(&out);
    assert_eq!(v["hookSpecificOutput"]["hookEventName"], "UserPromptSubmit");
    assert!(v["hookSpecificOutput"]["additionalContext"].as_str().unwrap().contains("SQLite"));
    assert_eq!(s.run_stdin(&["hook", "claude", "prompt"], r#"{"prompt": "ok"}"#), (0, String::new()));

    let tr = s.root.join("t.jsonl");
    let lines = [
        serde_json::json!({"message": {"role": "user", "content": "deploy nasıl yapılır sorusu burada"}}),
        serde_json::json!({"message": {"role": "assistant", "content": [{"type": "text", "text": "Önce testleri çalıştır sonra docker build yap ve push et."}]}}),
    ];
    write(&tr, &lines.iter().map(|l| l.to_string()).collect::<Vec<_>>().join("\n"));
    let p = serde_json::json!({"transcript_path": tr, "session_id": "s1", "cwd": "/x/proj"}).to_string();
    let turns = |s: &Sandbox| -> i64 {
        s.db().query_row("SELECT COUNT(*) FROM docs WHERE kind='turn'", [], |r| r.get(0)).unwrap()
    };
    assert_eq!(s.run_stdin(&["hook", "claude", "stop"], &p).0, 0);
    assert_eq!(turns(&s), 0);
    let note = serde_json::json!({"last_assistant_message":"Done.\nRecall: [decision] Project chose SQLite because offline access is required."}).to_string();
    for _ in 0..2 { s.run_stdin(&["hook","claude","stop"], &note); }
    assert_eq!(hits(&s,"offline access").len(),1);
    assert_eq!(turns(&s),0);
}

#[test]
fn detected_hooks() {
    let s = Sandbox::new("detected");
    for dir in [".hermes",".codex",".config/opencode",".fake"] { std::fs::create_dir_all(s.user_home.join(dir)).unwrap(); }
    write(&s.user_home.join(".hermes/config.yaml"), "model: x\n");
    for _ in 0..2 {
        // detection must not depend on what is on the test runner's PATH
        let out = s.cmd(&["install", "--remote", "https://example.org/mcp"]).env("PATH", "").output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
    }
    for (path, marker) in [(".hermes/config.yaml","hook hermes stop"),(".codex/hooks.json","hook codex stop"),(".config/opencode/plugins/recall-hooks.js","event.type !== \"session.idle\"")] {
        let body=std::fs::read_to_string(s.user_home.join(path)).unwrap();
        assert_eq!(body.matches(marker).count(),1);
    }
    assert!(!s.user_home.join(".claude").exists());
    let bare = Sandbox::new("detected-bare");
    std::fs::create_dir_all(bare.user_home.join(".hermes/cache")).unwrap();
    assert!(bare.cmd(&["install", "--remote", "https://example.org/mcp"]).env("PATH", "").output().unwrap().status.success());
    assert!(!bare.user_home.join(".hermes/config.yaml").exists(), "a bare ~/.hermes is not a Hermes install");
}

#[test]
fn test_install_claude_idempotent_and_reversible() {
    let s = Sandbox::new("claude");
    let p = s.user_home.join(".claude/settings.json");
    write(&p, r#"{"hooks": {"Stop": [{"hooks": [{"type": "command", "command": "other-tool"}]}]}, "x": 1}"#);
    for _ in 0..2 {
        s.out(&["install", "claude"]);
    }
    let data: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    assert_eq!(data["hooks"]["UserPromptSubmit"].as_array().unwrap().len(), 1, "{data}");
    assert_eq!(data["hooks"]["Stop"].as_array().unwrap().len(), 2, "{data}");
    assert_eq!(data["x"], 1);
    s.out(&["install", "claude", "--remove"]);
    let data: Value = serde_json::from_str(&std::fs::read_to_string(&p).unwrap()).unwrap();
    assert!(data["hooks"].get("UserPromptSubmit").is_none(), "{data}");
    assert_eq!(data["hooks"]["Stop"][0]["hooks"][0]["command"], "other-tool");
    assert!(!s.home.exists(), "install must not create a local store");
}

fn agents(s: &Sandbox) -> PathBuf {
    s.user_home.join(".codex/AGENTS.md")
}

fn install_codex(s: &Sandbox, remove: bool) -> bool {
    let mut args = vec!["install", "codex"];
    if remove {
        args.push("--remove");
    }
    let out = s.out(&args);
    let first = out.lines().next().unwrap();
    assert!(first.contains("AGENTS.md: "), "{out}");
    first.ends_with(": updated")
}

#[test]
fn test_snippet_install() {
    let s = Sandbox::new("snip");
    let f = agents(&s);
    write(&f, "# mine\n");
    assert!(install_codex(&s, false));
    assert!(!install_codex(&s, false));
    install_codex(&s, true);
    assert_eq!(std::fs::read_to_string(&f).unwrap().trim(), "# mine");
}

#[test]
fn test_skill_install_includes_protocol_reference() {
    let s = Sandbox::new("skillref");
    let protocol = s.user_home.join(".codex/skills/recall/references/protocol.md");
    s.out(&["install", "codex", "--remote", "https://example.invalid/mcp"]);
    assert!(protocol.is_file(), "SKILL.md points to references/protocol.md");
    s.out(&["install", "codex", "--remote", "https://example.invalid/mcp", "--remove"]);
    assert!(!protocol.exists());
}

#[test]
fn test_snippet_remove_keeps_content_after_block() {
    let s = Sandbox::new("sniprm");
    let f = agents(&s);
    write(&f, "# mine\n\n## Shared memory (Recall)\nold snippet\n\n# below\nkept\n");
    assert!(install_codex(&s, true));
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "# mine\n\n# below\nkept\n");
    assert!(s.user_home.join(".codex/AGENTS.md.recall-bak").exists());
}

#[test]
fn test_snippet_refresh_keeps_content_after_block() {
    let s = Sandbox::new("snipref");
    let f = agents(&s);
    write(&f, "# mine\n\n## Shared memory (Recall)\nstale block\n\n# below\nkept\n");
    assert!(install_codex(&s, false));
    let content = std::fs::read_to_string(&f).unwrap();
    assert!(content.contains("Automatic hook"));
    assert!(content.contains("# below\nkept\n"));
    assert!(content.find("## Shared memory (Recall)").unwrap() < content.find("# below").unwrap());
    assert!(s.user_home.join(".codex/AGENTS.md.recall-bak").exists());
}

#[test]
fn test_snippet_remove_block_at_eof() {
    let s = Sandbox::new("snipeof");
    let f = agents(&s);
    write(&f, "user content\n\n## Shared memory (Recall)\nstale block\n");
    install_codex(&s, true);
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "user content\n");
}

#[test]
fn test_run_tool_injects_and_saves() {
    let s = Sandbox::new("runtool");
    s.out(&["save", "Proje kod adı Recall ve veriler ~/.recall altında durur.", "--title", "proje"]);
    assert_eq!(s.out(&["add-tool", "echoer", "echo {prompt}"]), "tool echoer ready\n");
    assert!(s.out(&["tools"]).contains("echoer: echo {prompt}"));
    let out = s.out(&["run", "echoer", "recall verileri nerede duruyor"]);
    assert!(out.contains("~/.recall"), "{out}");
    let tool = hits(&s, "verileri nerede duruyor")[0]["tool"].as_str().unwrap_or("").to_string();
    assert!(tool == "echoer" || tool.is_empty(), "{tool}");
}

#[test]
fn test_cli() {
    let s = Sandbox::new("cli");
    assert!(s.out(&["save", "Toplantı salı günü saat 14:00'te yapılacak", "--project", "is"]).contains("saved"));
    assert!(s.out(&["save", "Toplantı salı günü saat 14:00'te yapılacak"]).contains("already known"));
    assert!(s.out(&["search", "toplantı ne zaman"]).to_lowercase().contains("toplant"));
    assert!(s.out(&["context", "toplantı ne zaman"]).contains("14:00"));
    let st = s.out(&["stats"]);
    assert!(st.contains("saved") || st.contains("tokens"), "{st}");
    let (code, doc) = s.run(&["doctor"]);
    assert_eq!(code, 0);
    assert!(doc.contains("clean"), "{doc}");
}

#[test]
fn test_ago_clamps_future_timestamps() {
    let s = Sandbox::new("ago");
    let id = saved_id(&s.out(&["save", "ago probe note for recent listing"]));
    let db = s.db();
    for (offset, want) in [(60.0, "0m"), (7200.0, "0m"), (-120.0, "2m"), (-2.0 * 3600.0, "2h"), (-3.0 * 86400.0, "3d")] {
        db.execute("UPDATE docs SET updated=? WHERE id=?", rusqlite::params![now() + offset, id]).unwrap();
        let out = s.out(&["recent"]);
        let got = out.split_whitespace().next().unwrap();
        assert_eq!(got, want, "offset {offset}: {out}");
    }
}

fn uses(s: &Sandbox, id: &str) -> Option<i64> {
    s.db()
        .query_row("SELECT uses FROM docs WHERE id=?", [id], |r| r.get(0))
        .ok()
}

fn clean_json(s: &Sandbox, extra: &[&str]) -> Value {
    let mut args = vec!["clean", "--days", "90", "--json"];
    args.extend_from_slice(extra);
    s.json(&args)
}

fn row_ids(r: &Value) -> Vec<String> {
    r["rows"].as_array().unwrap().iter().map(|x| x["id"].as_str().unwrap().to_string()).collect()
}

#[test]
fn test_uses_tracking_and_clean() {
    let s = Sandbox::new("uses");
    let old = saved_id(&s.out(&["save", "Eski hic kullanilmayan not alphaqx.", "--title", "eski"]));
    let hot = saved_id(&s.out(&["save", "Cok kullanilan onemli not betaqw.", "--title", "hot"]));
    let mid = saved_id(&s.out(&["save", "Bir kez kullanilan not gammaqw.", "--title", "mid"]));
    let past = now() - 100.0 * 86400.0;
    s.db()
        .execute(
            "UPDATE docs SET created=?1, updated=?1 WHERE id IN (?2,?3,?4)",
            rusqlite::params![past, old, hot, mid],
        )
        .unwrap();
    for _ in 0..3 {
        s.out(&["show", &hot]);
    }
    s.out(&["context", "betaxw gammaqw", "--budget", "500"]);
    assert_eq!(uses(&s, &old), Some(0));
    assert!(uses(&s, &hot).unwrap() >= 3);
    let st = s.json(&["stats", "--json"]);
    assert_eq!(st["never_used"], 1, "{st}");
    assert!(st["top_used"][0]["uses"].as_i64().unwrap() >= 3);
    // dry-run reports but deletes nothing
    let r = clean_json(&s, &[]);
    assert!(r["candidates"].as_i64().unwrap() >= 1 && r["deleted"] == 0, "{r}");
    assert!(uses(&s, &old).is_some());
    // execute deletes only the never-used old note
    let r = clean_json(&s, &["--execute"]);
    assert_eq!(r["deleted"], 1, "{r}");
    assert!(uses(&s, &old).is_none());
    assert!(uses(&s, &hot).is_some());
    // fresh never-used docs are protected by the age gate
    let fresh = saved_id(&s.out(&["save", "Taze hic kullanilmayan not deltaqw.", "--title", "fresh"]));
    assert!(!row_ids(&clean_json(&s, &[])).contains(&fresh));
    // min_uses widens the net (mid used once)
    let ids = row_ids(&clean_json(&s, &["--min-uses", "1"]));
    assert!(ids.contains(&mid) && !ids.contains(&hot), "{ids:?}");
}

#[test]
fn test_clean_never_touches_file_docs() {
    let s = Sandbox::new("cleanfiles");
    let v = vault(&s);
    index(&s, &v);
    let past = now() - 200.0 * 86400.0;
    s.db().execute("UPDATE docs SET created=?1, updated=?1", [past]).unwrap();
    let r = clean_json(&s, &["--execute"]);
    assert_eq!(r["deleted"], 0, "{r}");
    assert_eq!(s.json(&["stats", "--json"])["docs"], 2);
}

#[test]
fn test_cli_clean() {
    let s = Sandbox::new("cliclean");
    let rid = saved_id(&s.out(&["save", "CLI temizlik eski not epsqw", "--title", "eski"]));
    let past = now() - 100.0 * 86400.0;
    s.db()
        .execute("UPDATE docs SET created=?1, updated=?1 WHERE id=?2", rusqlite::params![past, rid])
        .unwrap();
    let out = s.out(&["clean", "--days", "90"]);
    assert!(out.contains("dry-run") && out.contains(&rid), "{out}");
    let out = s.out(&["clean", "--days", "90", "--execute"]);
    assert!(out.contains("cleaned 1"), "{out}");
    assert!(!s.out(&["search", "epsqw"]).contains(&rid));
}

#[test]
fn test_speed_on_large_corpus() {
    let s = Sandbox::new("speed");
    let v = s.root.join("corpus");
    std::fs::create_dir_all(&v).unwrap();
    let mut words: Vec<String> = (0..3000).map(|i| format!("kelime{i}")).collect();
    words.extend(["otomasyon", "ışık", "workflow", "mutfak"].map(String::from));
    let mut seed: u64 = 1;
    let mut rnd = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) as usize
    };
    for i in 0..3000 {
        let body: Vec<&str> = (0..120).map(|_| words[rnd() % words.len()].as_str()).collect();
        std::fs::write(v.join(format!("n{i}.md")), format!("{} benzersiz{i}\n", body.join(" "))).unwrap();
    }
    std::fs::write(v.join("target.md"), "Hedef not: mutfak tezgah ışığı entity kimliği light.hedef123\n").unwrap();
    let out = index(&s, &v);
    assert!(out.contains("new=3001"), "{out}");
    let t = std::time::Instant::now();
    let r = hits(&s, "mutfak ışığı entity");
    let miss = t.elapsed();
    let t = std::time::Instant::now();
    hits(&s, "mutfak ışığı entity");
    let hit = t.elapsed();
    eprintln!("    3000 notes (CLI incl. process start): miss {miss:?}, hit {hit:?}");
    assert!(r[0]["text"].as_str().unwrap().contains("light.hedef123"), "{:?}", r[0]);
    assert!(miss.as_millis() < 2000 && hit.as_millis() < 2000);
}

#[test]
fn hermes_hooks_keep_user_entries() {
    let s = Sandbox::new("hermeshooks");
    let p = s.user_home.join(".hermes/config.yaml");
    let original = "model: x # keep\nhooks:\n  pre_llm_call:\n  - command: /usr/bin/mine\n  on_session_end:\n    - command: other\nlast: 1\n";
    write(&p, original);
    for _ in 0..2 { s.out(&["install", "hermes", "--remote", "https://example.org/mcp"]); }
    let body = std::fs::read_to_string(&p).unwrap();
    assert_eq!(body.matches("hook hermes prompt").count(), 1, "{body}");
    assert_eq!(body.matches("hook hermes stop").count(), 1, "{body}");
    assert!(body.contains("  pre_llm_call:\n  - command: /usr/bin/mine\n  - {command:"), "{body}");
    assert!(body.contains("model: x # keep") && body.contains("last: 1") && body.contains("    - command: other"), "{body}");
    s.out(&["install", "hermes", "--remote", "https://example.org/mcp", "--remove"]);
    let body = std::fs::read_to_string(&p).unwrap();
    assert!(!body.contains("hook hermes"), "{body}");
    assert!(!body.contains("post_llm_call"), "{body}");
    assert!(body.contains("  pre_llm_call:\n  - command: /usr/bin/mine\n") && body.contains("    - command: other"), "{body}");
}

#[test]
fn hooks_skip_unrelated_prompts_and_unsafe_notes() {
    let s = Sandbox::new("hookskip");
    s.out(&["save", "Karar: veritabanı olarak SQLite kullanılacak.", "--title", "karar"]);
    assert_eq!(s.run_stdin(&["hook", "hermes", "prompt"], r#"{"extra": {"user_message": "veritabanı nasıl kurulur"}}"#), (0, String::new()));
    let (code, out) = s.run_stdin(&["hook", "hermes", "prompt"], r#"{"extra": {"user_message": "önceki veritabanı kararı neydi"}}"#);
    assert_eq!(code, 0);
    assert!(serde_json::from_str::<Value>(&out).unwrap()["context"].as_str().unwrap().contains("SQLite"), "{out}");
    for answer in ["Recall: [decision] the api_key for prod is abc123 and lives here",
                   "Recall: [decision] too short",
                   "Recall: [opinion] this is a long enough but wrong kind of note",
                   "Recall: [qa] a valid looking note that is not the last line\nmore text"] {
        let p = serde_json::json!({"extra": {"assistant_response": answer}}).to_string();
        s.run_stdin(&["hook", "hermes", "stop"], &p);
    }
    assert!(hits(&s, "api_key").is_empty() && hits(&s, "valid looking").is_empty() && hits(&s, "wrong kind").is_empty());
    let p = serde_json::json!({"extra": {"assistant_response": "ok\nRecall: [change] Hermes post_llm_call hook saves Recall notes."}, "cwd": "/x/proj"}).to_string();
    s.run_stdin(&["hook", "hermes", "stop"], &p);
    let h = hits(&s, "post_llm_call hook");
    assert_eq!(h.len(), 1);
    assert_eq!(h[0]["kind"], "change");
    assert_eq!(h[0]["project"], "proj");
}

#[test]
fn hook_notes_carry_session() {
    let s = Sandbox::new("session");
    let note = serde_json::json!({"session_id": "abc-123", "cwd": "/x/proj", "last_assistant_message": "Done.\nRecall: [change] Added the sessions page to the dashboard for grouped notes."}).to_string();
    s.run_stdin(&["hook", "codex", "stop"], &note);
    let (source, tool): (String, String) = s.db().query_row("SELECT source, tool FROM docs WHERE kind='change'", [], |r| Ok((r.get(0)?, r.get(1)?))).unwrap();
    assert_eq!((source.as_str(), tool.as_str()), ("session:codex:abc-123", "codex"));
}
