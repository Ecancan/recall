//! `recall migrate`: move a machine from the legacy Python Recall (or an older Rust
//! release) to this binary. Dry-run by default; `--apply` changes things.
//!
//! What it looks at:
//! - harness configs: Claude (~/.claude/settings.json hooks + mcpServers, ~/.claude.json),
//!   Codex (~/.codex/config.toml), Hermes (~/.hermes/config.yaml), OpenCode (~/.config/opencode/opencode.json)
//! - autostart units: launchd com.ecancan.recall, systemd user recall-serve.service
//! - system units with `--system`: /etc/systemd/system/recall-*.service (+ drop-ins)
//! - old `recall` entry points on PATH (pip console scripts, bash wrappers running `python -m recall`)
//! - the store: backup on version change, integrity check, schema upgrade
//! - installed recall skill files
//!
//! `upgrade`: self-update from GitHub releases via the release installer, which then runs
//! `recall migrate --apply`.
use crate::store::{self, Res, Store};
use crate::tools::{self, Mcp};
use serde_json::{json, Value};
use std::{env, fs, path::{Path, PathBuf}, process::Command};

#[derive(Debug, Clone, PartialEq)]
enum State { Missing, Current, Remote, Legacy(String), Foreign }

/// One Recall MCP registration as found in a harness config.
#[derive(Debug, Clone)]
struct Entry { command: String, args: Vec<String>, env_pythonpath: bool, url: bool }

#[derive(Default)]
pub struct Report { lines: Vec<Value>, pub pending: usize, pub changed: usize, pub failed: usize }

impl Report {
    fn add(&mut self, area: &str, status: &str, detail: String) {
        match status { "todo" => self.pending += 1, "done" => self.changed += 1, "error" | "manual" => self.failed += 1, _ => {} }
        self.lines.push(json!({"area": area, "status": status, "detail": detail}));
    }
}

fn exe_path() -> Res<String> {
    let exe = env::current_exe()?;
    let exe = exe.canonicalize().unwrap_or(exe);
    Ok(exe.to_str().ok_or("Recall executable path is not UTF-8")?.to_string())
}

fn same_file(a: &str, b: &str) -> bool {
    let ca = Path::new(a).canonicalize().ok();
    let cb = Path::new(b).canonicalize().ok();
    a == b || (ca.is_some() && ca == cb)
}

/// A text/launcher file that runs the Python implementation (pip console script,
/// bash wrapper with `python -m recall`, Windows pip launcher with an embedded script).
pub fn is_python_launcher(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else { return false };
    if !meta.is_file() || meta.len() > 8 * 1024 * 1024 { return false; }
    let Ok(bytes) = fs::read(path) else { return false };
    let has = |needle: &[u8]| bytes.windows(needle.len()).any(|w| w == needle);
    has(b"recall.cli") || has(b"from recall") || (has(b"python") && (has(b"-m recall") || has(b"PYTHONPATH")))
}

fn classify(e: &Option<Entry>, exe: &str) -> State {
    let Some(e) = e else { return State::Missing };
    if e.url { return State::Remote; }
    let base = Path::new(&e.command).file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
    let pyish = base.starts_with("python") || e.args.iter().take(2).any(|a| a == "-m") || e.env_pythonpath;
    if pyish { return State::Legacy(format!("runs Python: {} {}", e.command, e.args.join(" "))); }
    if same_file(&e.command, exe) { return State::Current; }
    if !Path::new(&e.command).exists() && !e.command.contains('/') && !e.command.contains('\\') {
        // bare name resolved through PATH ("recall")
        return match which("recall") {
            Some(p) if same_file(&p.to_string_lossy(), exe) => State::Current,
            Some(p) if is_python_launcher(&p) => State::Legacy(format!("`recall` on PATH is the Python version ({})", p.display())),
            _ => State::Legacy(format!("bare command {:?} (pin to this binary)", e.command)),
        };
    }
    if !Path::new(&e.command).exists() { return State::Legacy(format!("command missing: {}", e.command)); }
    if is_python_launcher(Path::new(&e.command)) { return State::Legacy(format!("Python launcher: {}", e.command)); }
    if base.contains("recall") { return State::Legacy(format!("other recall binary: {}", e.command)); }
    State::Foreign
}

fn mode_of(e: &Entry) -> (Option<String>, Option<String>) {
    let pos = |flag: &str| e.args.iter().position(|a| a == flag).and_then(|i| e.args.get(i + 1)).cloned();
    (pos("--remote"), pos("--token-file"))
}

fn entry_from_json(v: &Value, cmd_key_array: bool) -> Option<Entry> {
    if !v.is_object() { return None; }
    let url = v.get("url").is_some() || matches!(v["type"].as_str(), Some("http" | "sse" | "remote" | "streamable-http"));
    let (command, args) = if cmd_key_array {
        let arr: Vec<String> = v["command"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default();
        let mut it = arr.into_iter();
        (it.next().unwrap_or_default(), it.collect())
    } else {
        (v["command"].as_str().unwrap_or("").to_string(),
         v["args"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect()).unwrap_or_default())
    };
    let envs = [&v["env"], &v["environment"]];
    let env_pythonpath = envs.iter().any(|e| e.get("PYTHONPATH").is_some());
    Some(Entry { command, args, env_pythonpath, url })
}

fn json_file(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

fn claude_entries(home: &Path) -> (Option<Entry>, Vec<String>) {
    let mut entry = None;
    for p in [home.join(".claude.json"), home.join(".claude/settings.json")] {
        if let Some(v) = json_file(&p) {
            if let Some(e) = entry_from_json(&v["mcpServers"]["recall"], false) { entry.get_or_insert(e); }
        }
    }
    let mut hooks = vec![];
    if let Some(v) = json_file(&home.join(".claude/settings.json")) {
        for (_, groups) in v["hooks"].as_object().into_iter().flatten() {
            for g in groups.as_array().into_iter().flatten() {
                for h in g["hooks"].as_array().into_iter().flatten() {
                    let c = h["command"].as_str().unwrap_or("");
                    if c.contains("recall") && c.contains(" hook claude ") { hooks.push(c.to_string()); }
                }
            }
        }
    }
    (entry, hooks)
}

fn codex_entry(home: &Path) -> Option<Entry> {
    let text = fs::read_to_string(home.join(".codex/config.toml")).ok()?;
    let mut inside = false;
    let (mut command, mut args, mut url, mut pyenv) = (None, vec![], false, false);
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') {
            inside = t.starts_with("[mcp_servers.recall]") || t.starts_with("[mcp_servers.recall.");
            if t.starts_with("[mcp_servers.recall.env") { pyenv |= text.contains("PYTHONPATH"); }
            continue;
        }
        if !inside { continue; }
        if let Some(v) = t.strip_prefix("command").map(str::trim_start).and_then(|r| r.strip_prefix('=')) {
            command = serde_json::from_str::<String>(v.trim()).ok().or_else(|| Some(v.trim().trim_matches('\'').to_string()));
        } else if let Some(v) = t.strip_prefix("args").map(str::trim_start).and_then(|r| r.strip_prefix('=')) {
            args = serde_json::from_str::<Vec<String>>(v.trim()).unwrap_or_default();
        } else if t.starts_with("url") {
            url = true;
        } else if t.contains("PYTHONPATH") {
            pyenv = true;
        }
    }
    if command.is_none() && !url { return None; }
    Some(Entry { command: command.unwrap_or_default(), args, env_pythonpath: pyenv, url })
}

fn hermes_entry(home: &Path) -> Option<Entry> {
    let text = fs::read_to_string(home.join(".hermes/config.yaml")).ok()?;
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().position(|l| l.starts_with("mcp_servers:"))?;
    let indent = |l: &str| l.len() - l.trim_start().len();
    let mut i = start + 1;
    while i < lines.len() {
        let l = lines[i];
        if !l.trim().is_empty() && indent(l) == 0 && !l.starts_with('#') { break; }
        let key = l.trim_start();
        if ["recall:", "\"recall\":", "'recall':"].iter().any(|k| key.starts_with(k)) {
            let depth = indent(l);
            let (mut command, mut args, mut url, mut pyenv, mut in_args) = (String::new(), vec![], false, false, false);
            for l2 in &lines[i + 1..] {
                if !l2.trim().is_empty() && indent(l2) <= depth { break; }
                let t = l2.trim();
                let unq = |s: &str| serde_json::from_str::<String>(s).unwrap_or_else(|_| s.trim_matches('\'').to_string());
                if let Some(v) = t.strip_prefix("command:") { command = unq(v.trim()); in_args = false; }
                else if t == "args:" { in_args = true; }
                else if let Some(v) = t.strip_prefix("- ").filter(|_| in_args) { args.push(unq(v.trim())); }
                else if t.starts_with("url:") { url = true; in_args = false; }
                else if t.starts_with("PYTHONPATH") { pyenv = true; }
                else if t.ends_with(':') || t.contains(": ") { in_args = false; }
            }
            return Some(Entry { command, args, env_pythonpath: pyenv, url });
        }
        i += 1;
    }
    None
}

fn opencode_entry(home: &Path) -> Option<Entry> {
    entry_from_json(&json_file(&home.join(".config/opencode/opencode.json"))?["mcp"]["recall"], true)
}

pub fn which(name: &str) -> Option<PathBuf> {
    which_all(name).into_iter().next()
}

fn which_all(name: &str) -> Vec<PathBuf> {
    let exts: Vec<String> = if cfg!(windows) {
        env::var("PATHEXT").unwrap_or(".EXE;.CMD;.BAT".into()).split(';').map(|e| e.to_lowercase()).chain([String::new()]).collect()
    } else { vec![String::new()] };
    let mut out = vec![];
    for dir in env::split_paths(&env::var_os("PATH").unwrap_or_default()) {
        for ext in &exts {
            let p = dir.join(format!("{name}{ext}"));
            if p.is_file() && !out.iter().any(|o: &PathBuf| same_file(&o.to_string_lossy(), &p.to_string_lossy())) { out.push(p); }
        }
    }
    out
}

/// Legacy findings for `recall doctor` (no changes).
pub fn legacy_summary() -> Vec<String> {
    let Ok(exe) = exe_path() else { return vec![] };
    let home = store::expand_user("~");
    let mut out = vec![];
    let (claude, hooks) = claude_entries(&home);
    for (name, e) in [("claude", claude), ("codex", codex_entry(&home)), ("hermes", hermes_entry(&home)), ("opencode", opencode_entry(&home))] {
        if let State::Legacy(why) = classify(&e, &exe) { out.push(format!("{name} MCP entry: {why}")); }
    }
    if hooks.iter().any(|h| !h.starts_with(&shell_q(&exe))) { out.push("claude hooks call an old recall".into()); }
    for p in which_all("recall") { if is_python_launcher(&p) { out.push(format!("Python recall on PATH: {}", p.display())); } }
    out
}

fn shell_q(s: &str) -> String {
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&b)) { s.into() }
    else { format!("'{}'", s.replace('\'', "'\"'\"'")) }
}

/// Running as root against another user's HOME (e.g. `sudo` keeping HOME) would leave
/// root-owned files (configs, recall.db-wal) that the user's tools then cannot write.
#[cfg(unix)]
fn foreign_home_as_root(home: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let euid = unsafe { libc::geteuid() };
    euid == 0 && fs::metadata(home).is_ok_and(|m| m.uid() != 0)
}
#[cfg(not(unix))]
fn foreign_home_as_root(_: &Path) -> bool { false }

pub fn migrate(home_dir: &Path, apply: bool, system: bool, as_json: bool) -> Res<u8> {
    let exe = exe_path()?;
    let home = store::expand_user("~");
    let mut r = Report::default();
    if foreign_home_as_root(&home) {
        r.add("user", "warn", format!("running as root with HOME={}; per-user steps skipped (run `recall migrate --apply` as that user)", home.display()));
        if system { migrate_system_units(&exe, apply, &mut r); }
        return finish(&exe, apply, as_json, r);
    }
    let verb = |done: bool| if done { "done" } else { "todo" };

    // 2. store: backup on version change, integrity, schema
    let db = home_dir.join("recall.db");
    if db.is_file() {
        match migrate_store(home_dir, apply) {
            Ok(Some(msg)) => r.add("store", verb(apply), msg),
            Ok(None) => r.add("store", "ok", format!("{} is current", db.display())),
            Err(e) => r.add("store", "error", format!("{}: {e}", db.display())),
        }
    } else {
        r.add("store", "ok", format!("no local store at {} (fine for central-server clients)", db.display()));
    }

    // 3. harness configs
    let (claude, hooks) = claude_entries(&home);
    let stale_hooks = !hooks.is_empty() && hooks.iter().any(|h| !h.starts_with(&format!("{} hook claude", shell_q(&exe))));
    let targets = [("claude", claude), ("codex", codex_entry(&home)), ("hermes", hermes_entry(&home)), ("opencode", opencode_entry(&home))];
    for (name, entry) in targets {
        let mut state = classify(&entry, &exe);
        if name == "claude" && stale_hooks && matches!(state, State::Current | State::Missing) {
            state = State::Legacy("Claude hooks call an old recall".into());
        }
        match state {
            State::Missing => {}
            State::Current => r.add(name, "ok", "points at this binary".into()),
            State::Remote => r.add(name, "ok", "uses a native remote MCP URL (left unchanged)".into()),
            State::Foreign => r.add(name, "warn", format!("`recall` entry runs an unrelated command: {:?}", entry.map(|e| e.command))),
            State::Legacy(why) => {
                let (remote, token) = entry.as_ref().map(mode_of).unwrap_or((None, None));
                let mode = if remote.is_some() { "central" } else { "local" };
                if apply {
                    let mut args = vec!["mcp".to_string()];
                    if let Some(u) = &remote {
                        args.extend(["--remote".into(), u.clone()]);
                        if let Some(t) = &token { args.extend(["--token-file".into(), t.clone()]); }
                    }
                    let mcp = Mcp { exe: exe.clone(), args, remote: remote.is_some(), force: true };
                    match tools::install_one(&home, &mcp, name, false) {
                        Ok(0) => r.add(name, "done", format!("rewired to this binary ({mode} mode); was: {why}")),
                        Ok(_) | Err(_) => r.add(name, "error", format!("could not rewrite config ({why})")),
                    }
                } else {
                    r.add(name, "todo", format!("{why} -> will point at {exe} ({mode} mode)"));
                }
            }
        }
    }

    // 3b. PATH (after configs, so their old targets are still classified correctly): old entry points that shadow or duplicate this binary
    for p in which_all("recall") {
        let ps = p.to_string_lossy().to_string();
        if same_file(&ps, &exe) || !is_python_launcher(&p) { continue; }
        let mut aside = p.clone().into_os_string();
        aside.push(".python-legacy");
        if apply {
            match fs::rename(&p, &aside) {
                Ok(()) => r.add("path", "done", format!("moved Python entry point {ps} -> {}", Path::new(&aside).display())),
                Err(e) => r.add("path", "manual", format!("cannot move {ps} ({e}); run `pip uninstall recall` or delete it")),
            }
        } else {
            r.add("path", "todo", format!("Python entry point {ps} will be moved to {}", Path::new(&aside).display()));
        }
    }
    if let Some(first) = which("recall") {
        if !same_file(&first.to_string_lossy(), &exe) && !(apply && is_python_launcher(&first)) {
            r.add("path", "warn", format!("`recall` on PATH resolves to {} not {exe}; put {} first in PATH",
                first.display(), Path::new(&exe).parent().map(|p| p.display().to_string()).unwrap_or_default()));
        }
    }

    // 4. user autostart units
    migrate_user_service(&home, &exe, apply, &mut r);

    // 5. installed skill copies
    for dir in [".hermes", ".claude", ".codex", ".config/opencode"] {
        let d = home.join(dir).join("skills/recall");
        let p = d.join("SKILL.md");
        if !p.is_file() { continue; }
        if tools::read(&p)? == tools::SKILL && d.join("references/protocol.md").is_file() { continue; }
        if apply { tools::write_skill(&d, false)?; r.add("skill", "done", format!("refreshed {}", p.display())); }
        else { r.add("skill", "todo", format!("{} will be refreshed", p.display())); }
    }

    // 6. system units (servers)
    if system { migrate_system_units(&exe, apply, &mut r); }
    finish(&exe, apply, as_json, r)
}

fn finish(exe: &str, apply: bool, as_json: bool, r: Report) -> Res<u8> {
    if as_json {
        println!("{}", serde_json::to_string_pretty(&json!({
            "version": env!("CARGO_PKG_VERSION"), "binary": exe, "apply": apply,
            "pending": r.pending, "changed": r.changed, "problems": r.failed, "items": r.lines }))?);
    } else {
        println!("recall {} migrate ({})  binary: {exe}", env!("CARGO_PKG_VERSION"), if apply { "apply" } else { "dry-run" });
        for l in &r.lines {
            println!("  [{:6}] {:8} {}", l["status"].as_str().unwrap_or(""), l["area"].as_str().unwrap_or(""), l["detail"].as_str().unwrap_or(""));
        }
        if !apply && r.pending > 0 { println!("{} change(s) pending; run `recall migrate --apply`", r.pending); }
        else if apply { println!("migrate: {} change(s) applied, {} problem(s)", r.changed, r.failed); }
        else { println!("nothing to migrate"); }
    }
    Ok(if r.failed > 0 { 1 } else { 0 })
}

fn migrate_store(home_dir: &Path, apply: bool) -> Res<Option<String>> {
    let path = home_dir.join("recall.db");
    let probe = rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let user_version: i64 = probe.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    let stamped: Option<String> = probe.query_row("SELECT v FROM meta WHERE k='binary_version'", [], |r| r.get(0)).ok();
    let check: String = probe.query_row("PRAGMA quick_check", [], |r| r.get(0))?;
    drop(probe);
    if check != "ok" { return Err(format!("integrity check failed: {check}; restore from {}/backups", home_dir.display()).into()); }
    if user_version > store::SCHEMA_VERSION {
        return Err(format!("schema {user_version} is newer than this binary supports; run `recall upgrade`").into());
    }
    let current = env!("CARGO_PKG_VERSION");
    if user_version == store::SCHEMA_VERSION && stamped.as_deref() == Some(current) { return Ok(None); }
    let from = stamped.clone().unwrap_or_else(|| "legacy".into());
    if !apply {
        return Ok(Some(format!("store from {from} (schema {user_version}) -> {current} (schema {}): backup + upgrade", store::SCHEMA_VERSION)));
    }
    let s = Store::open(home_dir)?; // schema upgrade (backs up first when schema changes)
    let backup = store::backup_db(&s.db, home_dir, &format!("pre-{current}-from-{from}"))?;
    s.db.execute("INSERT INTO meta(k,v) VALUES('binary_version',?1) ON CONFLICT(k) DO UPDATE SET v=excluded.v", [current])?;
    Ok(Some(format!("store upgraded {from} -> {current}; backup {}", backup.display())))
}

fn migrate_user_service(home: &Path, exe: &str, apply: bool, r: &mut Report) {
    let unit = if cfg!(target_os = "macos") { home.join("Library/LaunchAgents/com.ecancan.recall.plist") }
        else if cfg!(target_os = "linux") { home.join(".config/systemd/user/recall-serve.service") }
        else { return };
    let Ok(text) = fs::read_to_string(&unit) else { return };
    let current = text.contains(exe) && !text.contains("python") && !text.contains("PYTHONPATH");
    if current { r.add("service", "ok", format!("{} runs this binary", unit.display())); return; }
    if !apply { r.add("service", "todo", format!("{} runs an old recall; will be reinstalled", unit.display())); return; }
    let res = tools::install_service(home, exe, true).and_then(|_| tools::install_service(home, exe, false));
    match res {
        Ok((true, msg)) => r.add("service", "done", msg),
        Ok((false, msg)) => r.add("service", "manual", msg),
        Err(e) => r.add("service", "error", e.to_string()),
    }
}

/// Rewrite ExecStart lines of /etc/systemd/system/recall-*.service (and their drop-ins)
/// that run the Python implementation so they run this binary with the same arguments.
fn migrate_system_units(exe: &str, apply: bool, r: &mut Report) {
    let root = Path::new("/etc/systemd/system");
    let Ok(rd) = fs::read_dir(root) else { r.add("system", "ok", "no /etc/systemd/system".into()); return };
    let mut files = vec![];
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !name.starts_with("recall") { continue; }
        if name.ends_with(".service") { files.push((name.clone(), e.path())); }
        if name.ends_with(".service.d") {
            for d in fs::read_dir(e.path()).into_iter().flatten().flatten() {
                if d.path().extension().is_some_and(|x| x == "conf") { files.push((name.trim_end_matches(".d").to_string(), d.path())); }
            }
        }
    }
    let mut restart = vec![];
    for (unit, path) in files {
        let Ok(text) = fs::read_to_string(&path) else { continue };
        let mut changed = false;
        let mut out = String::new();
        for line in text.split_inclusive('\n') {
            let body = line.trim_end_matches(['\n', '\r']);
            if body.starts_with("Environment=PYTHONPATH") { changed = true; continue; }
            if let Some(cmd) = body.strip_prefix("ExecStart=").filter(|c| !c.is_empty()) {
                if let Some(rest) = legacy_exec_args(cmd, exe) {
                    out.push_str(&format!("ExecStart={exe}{rest}\n"));
                    changed = true;
                    continue;
                }
            }
            out.push_str(line);
        }
        if !changed { continue; }
        if !apply { r.add("system", "todo", format!("{} runs Python; ExecStart will use {exe}", path.display())); continue; }
        match tools::update(&path, &text, &out) {
            Ok(_) => { r.add("system", "done", format!("rewrote {}", path.display())); if !restart.contains(&unit) { restart.push(unit); } }
            Err(e) => r.add("system", "manual", format!("{}: {e} (run with sudo)", path.display())),
        }
    }
    if apply && !restart.is_empty() {
        let ok = Command::new("systemctl").arg("daemon-reload").status().is_ok_and(|s| s.success())
            && Command::new("systemctl").arg("restart").args(&restart).status().is_ok_and(|s| s.success());
        r.add("system", if ok { "done" } else { "manual" }, format!("daemon-reload + restart {}", restart.join(" ")));
    }
}

/// For a legacy ExecStart command line return the argument tail (" mcp --http ...") to keep.
fn legacy_exec_args(cmd: &str, exe: &str) -> Option<String> {
    let parts = shlex::split(cmd)?;
    let first = parts.first()?;
    let base = Path::new(first).file_name()?.to_string_lossy().to_lowercase();
    let tail_from = |i: usize| -> String {
        parts[i..].iter().map(|a| format!(" {}", shlex::try_quote(a).map(|c| c.into_owned()).unwrap_or_else(|_| a.clone()))).collect()
    };
    if base.starts_with("python") {
        let i = parts.iter().position(|a| a == "recall")?;
        if i >= 1 && parts[i - 1] == "-m" { return Some(tail_from(i + 1)); }
        return None;
    }
    if base == "recall" && !same_file(first, exe) && (first.contains("venv") || is_python_launcher(Path::new(first)) || !Path::new(first).exists()) {
        return Some(tail_from(1));
    }
    None
}

// ----------------------------------------------------------------------------- upgrade

const DEFAULT_REPO: &str = "Ecancan/recall";

/// Latest release tag. Uses the github.com redirect (`/releases/latest` -> `/releases/tag/vX`),
/// which has no API rate limit; falls back to the REST API (GITHUB_TOKEN honoured).
fn latest_tag(repo: &str) -> Res<String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().max_redirects(0).http_status_as_error(false).build().into();
    let ua = concat!("recall/", env!("CARGO_PKG_VERSION"));
    if let Ok(resp) = agent.get(&format!("https://github.com/{repo}/releases/latest")).header("User-Agent", ua).call() {
        if let Some(tag) = resp.headers().get("location").and_then(|l| l.to_str().ok())
            .and_then(|l| l.rsplit_once("/tag/").map(|(_, t)| t.to_string())).filter(|t| !t.is_empty()) {
            return Ok(tag);
        }
    }
    let mut req = ureq::get(&format!("https://api.github.com/repos/{repo}/releases/latest"))
        .header("User-Agent", ua).header("Accept", "application/vnd.github+json");
    if let Ok(tok) = env::var("GITHUB_TOKEN") { req = req.header("Authorization", &format!("Bearer {tok}")); }
    let mut resp = req.call().map_err(|e| format!("cannot look up the latest release ({e}); pass --version vX.Y.Z"))?;
    let v: Value = serde_json::from_str(&resp.body_mut().read_to_string()?)?;
    v["tag_name"].as_str().map(str::to_owned).ok_or_else(|| "no published release found".into())
}

fn version_tuple(v: &str) -> Vec<u64> {
    v.trim_start_matches('v').split(['.', '-']).map_while(|p| p.parse().ok()).collect()
}

pub fn upgrade(version: Option<String>, check: bool, force: bool) -> Res<u8> {
    let repo = env::var("RECALL_REPO").unwrap_or_else(|_| DEFAULT_REPO.into());
    let current = env!("CARGO_PKG_VERSION");
    let target = match version { Some(v) => if v.starts_with('v') { v } else { format!("v{v}") }, None => latest_tag(&repo)? };
    let newer = version_tuple(&target) > version_tuple(current);
    if check {
        println!("recall {current}; latest release {target}{}", if newer { " (upgrade available: recall upgrade)" } else { " (up to date)" });
        return Ok(if newer { 10 } else { 0 });
    }
    if !newer && !force && version_tuple(&target) == version_tuple(current) {
        println!("recall {current} is already {target}; nothing to do (use --force to reinstall)");
        return Ok(0);
    }
    let exe = PathBuf::from(exe_path()?);
    let dir = exe.parent().ok_or("cannot determine install directory")?.to_path_buf();
    let base = env::var("RECALL_BASE_URL").unwrap_or_else(|_| format!("https://github.com/{repo}/releases/download/{target}"));
    let script = if cfg!(windows) { "install.ps1" } else { "install.sh" };
    let tmp = env::temp_dir().join(format!("recall-upgrade-{}-{script}", std::process::id()));
    let mut resp = ureq::get(&format!("{base}/{script}")).header("User-Agent", "recall-upgrade").call()?;
    fs::write(&tmp, resp.body_mut().read_to_vec()?)?;
    println!("upgrading recall {current} -> {target} in {}", dir.display());
    let status = if cfg!(windows) {
        Command::new("powershell").args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]).arg(&tmp)
            .args(["-Version", &target, "-Dir"]).arg(&dir).status()?
    } else {
        Command::new("sh").arg(&tmp).args(["--version", &target, "--dir"]).arg(&dir).status()?
    };
    let _ = fs::remove_file(&tmp);
    if !status.success() { return Err(format!("installer failed ({status}); recall {current} left in place").into()); }
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exec_start_rewrites_python_and_venv_only() {
        let exe = "/usr/local/bin/recall";
        assert_eq!(legacy_exec_args("/usr/bin/python3 -m recall serve --port 8765", exe).as_deref(), Some(" serve --port 8765"));
        assert_eq!(legacy_exec_args("/opt/recall/.venv/bin/recall mcp --http --port 8767 --token-file /etc/recall/mcp.token", exe).as_deref(),
            Some(" mcp --http --port 8767 --token-file /etc/recall/mcp.token"));
        assert_eq!(legacy_exec_args("/usr/bin/python3 other.py", exe), None);
        assert_eq!(legacy_exec_args("/usr/bin/nginx -g x", exe), None);
    }

    #[test]
    fn parses_legacy_and_remote_entries() {
        let home = std::env::temp_dir().join(format!("recall-mig-{}-{}", std::process::id(), store::now()));
        fs::create_dir_all(home.join(".hermes")).unwrap();
        fs::create_dir_all(home.join(".codex")).unwrap();
        fs::write(home.join(".hermes/config.yaml"), "mcp_servers:\n  recall:\n    command: /usr/bin/python3\n    args:\n      - -m\n      - recall\n      - mcp\n    env:\n      PYTHONPATH: /x/src\n    enabled: true\n").unwrap();
        fs::write(home.join(".codex/config.toml"), "[mcp_servers.recall]\ncommand = \"/old/recall\"\nargs = [\"mcp\", \"--remote\", \"https://h/mcp\", \"--token-file\", \"/t\"]\n").unwrap();
        let h = hermes_entry(&home).unwrap();
        assert_eq!(h.command, "/usr/bin/python3");
        assert!(h.env_pythonpath && h.args == ["-m", "recall", "mcp"]);
        assert!(matches!(classify(&Some(h), "/bin/recall"), State::Legacy(_)));
        let c = codex_entry(&home).unwrap();
        assert_eq!(mode_of(&c), (Some("https://h/mcp".into()), Some("/t".into())));
        assert!(matches!(classify(&Some(c), "/bin/recall"), State::Legacy(_)));
        let url = Entry { command: String::new(), args: vec![], env_pythonpath: false, url: true };
        assert_eq!(classify(&Some(url), "/bin/recall"), State::Remote);
        let _ = fs::remove_dir_all(home);
    }
}
