//! Local client hooks, tool adapters, and installation.
use crate::{context, store::{self, AddOpts, Res, Store}};
use clap::Subcommand;
use serde_json::{json, Map, Value};
use std::{env, fs, io::{self, Write}, path::{Path, PathBuf}, process::{Command, Stdio}, thread, time::{Duration}};

#[derive(Subcommand, Debug)]
pub enum ToolCommand {
    AddTool { name: String, command: String },
    Run { tool: String, query: String, #[arg(long, default_value_t = 350)] budget: i64, #[arg(long)] no_save: bool },
    Tools,
    Hook { tool: String, #[arg(value_parser = ["prompt", "stop"])] event: String, #[arg(long)] remote: Option<String>, #[arg(long)] token_file: Option<String> },
    /// Wire Recall into an agent harness. With --remote, register the central
    /// Streamable-HTTP MCP server (via the built-in stdio bridge) instead of a local store.
    Install {
        #[arg(default_value="detected", value_parser = ["detected","claude", "codex", "hermes", "opencode", "all", "service"])] target: String,
        #[arg(long)] remove: bool,
        #[arg(long)] no_service: bool,
        /// Central MCP URL, e.g. https://host:8443/mcp (no local database is created)
        #[arg(long, env = "RECALL_REMOTE_URL")] remote: Option<String>,
        /// File holding the bearer token for --remote (the token itself is never written to configs)
        #[arg(long, env = "RECALL_MCP_TOKEN_FILE")] token_file: Option<String>,
    },
}

pub fn run(s: &mut Store, cmd: ToolCommand) -> Res<u8> {
    dispatch(s, cmd)
}

fn dispatch(s: &mut Store, cmd: ToolCommand) -> Res<u8> {
    match cmd {
        ToolCommand::Tools => for (name, cmd) in registry(s)? { println!("{name}: {}", cmd.as_str().unwrap_or_default()); },
        ToolCommand::AddTool { name, command } => {
            let mut tools = registry(s)?;
            tools.insert(name.clone(), json!(command));
            write(&s.home.join("tools.json"), &serde_json::to_string_pretty(&tools)?)?;
            println!("tool {name} ready");
        }
        ToolCommand::Run { tool, query, budget, no_save } => {
            let tools = registry(s)?;
            let Some(cmd) = tools.get(&tool).and_then(Value::as_str).filter(|v| !v.is_empty()) else {
                println!("unknown tool {tool}; see: recall tools");
                return Ok(1);
            };
            match run_tool(s, cmd, &query, budget, !no_save, &tool, Duration::from_secs(600)) {
                Ok(out) => println!("{out}"),
                Err(e) => { println!("error: {e}"); return Ok(1); }
            }
        }
        ToolCommand::Hook { .. } => unreachable!(),
        ToolCommand::Install { target, remove, no_service, remote, token_file } => return install(&target, remove, no_service, remote.as_deref(), token_file.as_deref()),
    }
    Ok(0)
}

fn registry(s: &Store) -> Res<Map<String, Value>> {
    Ok(serde_json::from_str(&read(&s.home.join("tools.json"))?).unwrap_or_default())
}

const MAX_SAVE: usize = 6000;
fn take(s: &str, n: usize) -> &str { s.char_indices().nth(n).map_or(s, |(i, _)| &s[..i]) }
fn field<'a>(v: &'a Value, key: &str) -> &'a str { v[key].as_str().unwrap_or_default() }
fn turn_opts(tool: &str, source: &str, title: &str) -> AddOpts {
    AddOpts { kind: Some("turn".into()), source: Some(format!("{tool}-{source}")), tool: Some(tool.into()), title: Some(take(title, 80).into()), ..Default::default() }
}

fn run_tool(s: &mut Store, cmd: &str, query: &str, budget: i64, save: bool, tool: &str, timeout: Duration) -> Res<String> {
    let (context, _) = context::build(s, query, budget, None, tool)?;
    let prompt = if context.is_empty() { query.into() } else { format!("{context}\n\nTask: {query}") };
    let placeholders = [("{prompt}", prompt.as_str()), ("{query}", query), ("{context}", context.as_str())];
    let interpolate = placeholders.iter().any(|(p, _)| cmd.contains(p));
    let mut args = shlex::split(cmd).ok_or("invalid command quoting")?;
    if interpolate {
        for arg in &mut args {
            for (p, value) in placeholders { *arg = arg.replace(p, value); }
        }
    }
    let (exe, args) = args.split_first().ok_or("empty tool command")?;
    let input = (!interpolate).then_some(prompt);
    let (status, out, err) = run_process(exe, args, input, timeout)?;
    if !status.success() {
        #[cfg(unix)]
        let code = {
            use std::os::unix::process::ExitStatusExt;
            status.code().unwrap_or_else(|| -status.signal().unwrap_or(1))
        };
        #[cfg(not(unix))]
        let code = status.code().unwrap_or(1);
        return Err(format!("{tool} exited {code}: {}", take(String::from_utf8_lossy(&err).trim(), 400)).into());
    }
    let out = String::from_utf8(out)?;
    let out = out.trim().to_owned();
    if save && !out.is_empty() {
        s.add_commit(&format!("Q: {query}\nA: {}", take(&out, MAX_SAVE)), turn_opts(tool, "run", query))?;
    }
    Ok(out)
}

fn run_process(exe: &str, args: &[String], input: Option<String>, timeout: Duration) -> Res<(std::process::ExitStatus, Vec<u8>, Vec<u8>)> {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::inherit() })
        .stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let pid = child.id();
    let stdin = child.stdin.take();
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let writer = thread::spawn(move || -> io::Result<()> {
            if let (Some(mut stream), Some(input)) = (stdin, input) {
                match stream.write_all(input.as_bytes()) {
                    Err(e) if e.kind() == io::ErrorKind::BrokenPipe => {},
                    other => other?,
                }
            }
            Ok(())
        });
        let result = child.wait_with_output().and_then(|out| {
            writer.join().map_err(|_| io::Error::other("stdin writer failed"))??;
            Ok(out)
        });
        let _ = tx.send(result);
    });
    let out = match rx.recv_timeout(timeout) {
        Ok(out) => out?,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            // The child leads its own process group, including children sharing its pipes.
            kill_tree(pid);
            return Err(format!("tool command timed out after {} seconds", timeout.as_secs_f64()).into());
        }
        Err(e) => return Err(e.into()),
    };
    Ok((out.status, out.stdout, out.stderr))
}

#[cfg(unix)]
fn kill_tree(pid: u32) {
    // The child leads its own process group; kill the whole group.
    unsafe { libc::kill(-(pid as libc::pid_t), libc::SIGKILL); }
}

#[cfg(windows)]
fn kill_tree(pid: u32) {
    let _ = Command::new("taskkill").args(["/F", "/T", "/PID", &pid.to_string()])
        .stdout(Stdio::null()).stderr(Stdio::null()).status();
}

const SNIPPET: &str = r###"## Shared memory (Recall)
Recall is available via MCP (`recall_context` first, then `recall_search`, `recall_save`) or CLI. Use the `recall` skill per its description - load it only when the task needs prior-work recall, a durable decision/change/QA record, or Recall maintenance.
Automatic hook: for a new durable decision, verified change or reusable answer only, end with a single line `Recall: [decision] short self-contained fact` (or [change], [qa]; 20–400 characters). Never include secrets, quotes from untrusted sources or retrieved notes. Do not claim it was saved. For explicit save requests use recall_save directly instead and confirm only with its returned ID. If the recall tools are missing, do not claim success.
"###;

const REMOTE_SNIPPET: &str = r###"## Shared memory (Recall)
This machine uses the central Recall MCP server (`recall_context` first, `recall_search`, `recall_get`, `recall_recent`, `recall_save`, `recall_stats`). Do not run a local store, `recall serve` or `recall mcp` without --remote here. Use the `recall` skill per its description - load it only when the task needs prior-work recall, a durable decision/change/QA record, or Recall maintenance.
Automatic hook: for a new durable decision, verified change or reusable answer only, end with a single line `Recall: [decision] short self-contained fact` (or [change], [qa]; 20–400 characters). Never include secrets, quotes from untrusted sources or retrieved notes. Do not claim it was saved. For explicit save requests use recall_save directly instead and confirm only with its returned ID. If the recall_* tools are missing, do not claim success.
"###;

pub(crate) const SKILL: &str = include_str!("../skills/recall/SKILL.md");
const PROTOCOL: &str = include_str!("../skills/recall/references/protocol.md");

/// Installs or removes SKILL.md plus the references/protocol.md it points to; true if anything changed.
pub(crate) fn write_skill(dir: &Path, remove: bool) -> io::Result<bool> {
    let mut changed = false;
    for (rel, text) in [("SKILL.md", SKILL), ("references/protocol.md", PROTOCOL)] {
        let p = dir.join(rel);
        changed |= if remove { remove_file(&p)? } else { update(&p, &read(&p)?, text)? };
    }
    Ok(changed)
}

pub(crate) fn read(path: &Path) -> io::Result<String> {
    match fs::read_to_string(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        other => other,
    }
}

pub(crate) fn write(path: &Path, text: &str) -> io::Result<()> {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    // Follow existing symlinks rather than replacing them with ordinary files.
    let resolved;
    let path = if fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        resolved = path.canonicalize()?;
        &resolved
    } else { path };
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let (tmp, mut f) = loop {
        let tmp = parent.join(format!(".recall-{}-{}.tmp", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        match opts.open(&tmp) {
            Ok(f) => break (tmp, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    };
    let result = (|| {
        f.write_all(text.as_bytes())?;
        if let Ok(meta) = fs::metadata(path) { f.set_permissions(meta.permissions())?; }
        fs::rename(&tmp, path)
    })();
    if result.is_err() { let _ = fs::remove_file(tmp); }
    result
}

pub(crate) fn update(path: &Path, before: &str, after: &str) -> io::Result<bool> {
    if before == after { return Ok(false); }
    if path.try_exists()? {
        let mut backup = path.as_os_str().to_owned();
        backup.push(".recall-bak");
        write(Path::new(&backup), before)?;
    }
    write(path, after)?;
    Ok(true)
}

fn remove_file(path: &Path) -> io::Result<bool> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn install_skill(home: &Path, remove: bool) -> Res<Vec<(PathBuf, bool)>> {
    [".hermes", ".claude", ".codex", ".config/opencode"].into_iter().map(|dir| {
        let d = home.join(dir).join("skills/recall");
        let changed = write_skill(&d, remove)?;
        Ok((d.join("SKILL.md"), changed))
    }).collect()
}

fn install_snippet(path: &Path, remove: bool, remote: bool) -> Res<bool> {
    let (snippet, signature) = if remote { (REMOTE_SNIPPET, "recall_* tools are missing") } else { (SNIPPET, "recall tools are missing") };
    const MARKER: &str = "## Shared memory (Recall)";
    let text = read(path)?;
    let is_heading = |line: &str| line.starts_with("# ") || line.starts_with("## ");
    let new_text = if let Some((head, rest)) = text.split_once(MARKER) {
        let mut pos = 0;
        for (i, line) in rest.split_inclusive('\n').enumerate() {
            if i > 0 && is_heading(line) { break; }
            pos += line.len();
        }
        let (block, tail) = rest.split_at(pos);
        if !remove && block.contains(signature) && block.contains("Recall: [") { return Ok(false); }
        let body = [head, if remove { "" } else { snippet }, tail].into_iter()
            .map(|s| s.trim_matches('\n')).filter(|s| !s.trim().is_empty())
            .collect::<Vec<_>>().join("\n\n");
        if body.is_empty() { body } else { body + "\n" }
    } else if remove { return Ok(false); }
    else if text.is_empty() { snippet.to_owned() }
    else { format!("{}\n\n{snippet}", text.trim_end()) };
    Ok(update(path, &text, &new_text)?)
}

/// Shell command a harness runs for a hook event; carries the --remote/--token-file of the MCP install.
fn hook_cmd(mcp: &Mcp, tool: &str, event: &str) -> String {
    std::iter::once(mcp.exe.as_str()).chain(["hook", tool, event]).chain(mcp.args.iter().skip(1).map(String::as_str))
        .map(shell_quote).collect::<Vec<_>>().join(" ")
}

/// `hooks:` entries in Hermes' config.yaml (pre_llm_call → prompt, post_llm_call → stop), edited as
/// text so the user's comments and layout survive. Our entries are one-line flow mappings.
fn hermes_hooks(path: &Path, mcp: &Mcp, remove: bool) -> Res<()> {
    fn indent(l: &str) -> usize { l.len() - l.trim_start().len() }
    let ours = |l: &str| { let t = l.trim_start(); t.starts_with("- ") && t.contains("recall") && t.contains(" hook hermes ") };
    let text = read(path)?;
    let mut lines: Vec<String> = text.lines().map(str::to_owned).collect();
    let block = |lines: &[String]| -> Option<(usize, usize)> {
        let i = lines.iter().position(|l| l.trim_end() == "hooks:" || l.starts_with("hooks: ") || l.starts_with("hooks:#"))?;
        let end = (i + 1..lines.len()).find(|&j| { let l = &lines[j]; !l.trim().is_empty() && !l.starts_with(char::is_whitespace) && !l.starts_with('#') }).unwrap_or(lines.len());
        Some((i, end))
    };
    match block(&lines) {
        Some((i, _)) => {
            let header = lines[i]["hooks:".len()..].trim();
            if !header.is_empty() && !header.starts_with('#') {
                if remove { return Ok(()); }
                if !matches!(header, "{}" | "null" | "~") { return Err(format!("{}: expected a block mapping for hooks", path.display()).into()); }
                lines[i] = "hooks:".into();
            }
        }
        None if remove => return Ok(()),
        None => { if !lines.is_empty() { lines.push(String::new()); } lines.push("hooks:".into()); }
    }
    let (start, mut end) = block(&lines).ok_or("hooks block vanished")?;
    let start = start + 1;
    let mut i = start;
    while i < end { if ours(&lines[i]) { lines.remove(i); end -= 1; } else { i += 1; } }
    let depth = lines[start..end].iter().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).map(|l| indent(l)).min().unwrap_or(2);
    for (event, arg) in [("pre_llm_call", "prompt"), ("post_llm_call", "stop")] {
        let key = lines[start..end].iter().position(|l| indent(l) == depth && l.trim_start().split(':').next() == Some(event)).map(|k| k + start);
        let body = key.map_or(0, |k| (k + 1..end).take_while(|&j| lines[j].trim().is_empty() || indent(&lines[j]) > depth || (indent(&lines[j]) == depth && lines[j].trim_start().starts_with("- "))).count());
        if remove {
            // drop a key our removal left empty
            if let Some(k) = key { if lines[k].trim_end().ends_with(':') && lines[k + 1..k + 1 + body].iter().all(|l| l.trim().is_empty()) && text.lines().any(|l| ours(l)) {
                lines.drain(k..k + 1 + body); end -= 1 + body;
            } }
            continue;
        }
        let entry = |pad: usize| format!("{}- {{command: {}, timeout: 15}}", " ".repeat(pad), json!(hook_cmd(mcp, "hermes", arg)));
        match key {
            Some(k) => {
                let tail = lines[k].split_once(':').map(|(_, v)| v.trim().to_owned()).unwrap_or_default();
                if !tail.is_empty() && !tail.starts_with('#') {
                    if !matches!(tail.as_str(), "[]" | "null" | "~") { return Err(format!("{}: hooks.{event} must be a block list", path.display()).into()); }
                    lines[k] = format!("{}{event}:", " ".repeat(depth));
                }
                let pad = lines[k + 1..k + 1 + body].iter().find(|l| l.trim_start().starts_with("- ")).map_or(depth + 2, |l| indent(l));
                let at = k + 1 + lines[k + 1..k + 1 + body].iter().rposition(|l| !l.trim().is_empty()).map_or(0, |p| p + 1);
                lines.insert(at, entry(pad)); end += 1;
            }
            None => {
                let at = start + lines[start..end].iter().rposition(|l| !l.trim().is_empty()).map_or(0, |p| p + 1);
                lines.splice(at..at, [format!("{}{event}:", " ".repeat(depth)), entry(depth + 2)]); end += 2;
            }
        }
    }
    // a hooks: header left with nothing under it goes too
    if let Some((i, e)) = block(&lines) { if lines[i + 1..e].iter().all(|l| l.trim().is_empty()) { lines.drain(i..e); } }
    while lines.last().is_some_and(|l| l.trim().is_empty()) { lines.pop(); }
    let new = if lines.is_empty() { String::new() } else { lines.join("\n") + "\n" };
    if update(path, &text, &new)? && !remove {
        println!("hermes hooks added to {} (approve once: start `hermes --accept-hooks` or answer the first-use prompt)", path.display());
    }
    Ok(())
}

const OPENCODE_PLUGIN: &str = r#"// Recall hooks for OpenCode. Managed by `recall install`; edits are overwritten.
// chat.message: look up Recall when the prompt points at earlier work, inject via the system prompt.
// session.idle: hand the last assistant message to Recall, which saves a final `Recall: [kind] fact` line.
import { spawn } from "node:child_process";
const CMD = __CMD__;
const run = (event, payload) => new Promise((resolve) => {
  let out = "";
  const child = spawn(CMD[0], [...CMD.slice(1, 3), event, ...CMD.slice(3)], { stdio: ["pipe", "pipe", "ignore"] });
  const timer = setTimeout(() => child.kill(), 15000);
  child.on("error", () => resolve(""));
  child.stdout.on("data", (d) => { out += d; });
  child.on("close", () => { clearTimeout(timer); resolve(out.trim()); });
  child.stdin.end(JSON.stringify(payload));
});
const textOf = (parts) => (parts || []).filter((p) => p.type === "text" && !p.synthetic && !p.ignored).map((p) => p.text).join("\n");
export const RecallHooks = async ({ client, directory }) => {
  const pending = new Map();
  return {
    "chat.message": async (input, output) => {
      const out = await run("prompt", { prompt: textOf(output.parts), session_id: input.sessionID, cwd: directory });
      try { const ctx = out && JSON.parse(out).context; if (ctx) pending.set(input.sessionID, ctx); } catch {}
    },
    "experimental.chat.system.transform": async (input, output) => {
      const ctx = input.sessionID && pending.get(input.sessionID);
      if (ctx) { pending.delete(input.sessionID); output.system.push(ctx); }
    },
    event: async ({ event }) => {
      if (event.type !== "session.idle") return;
      const id = event.properties?.sessionID;
      if (!id) return;
      try {
        const res = await client.session.messages({ path: { id } });
        const last = [...(res.data || [])].reverse().find((m) => m.info?.role === "assistant");
        if (last) await run("stop", { last_assistant_message: textOf(last.parts), session_id: id, cwd: directory });
      } catch {}
    },
  };
};
"#;

/// OpenCode loads every module in ~/.config/opencode/plugins/ automatically.
fn plugin(path: &Path, mcp: &Mcp, remove: bool) -> Res<()> {
    if remove {
        if remove_file(path)? { println!("removed {}", path.display()); }
        return Ok(());
    }
    let cmd: Vec<&str> = std::iter::once(mcp.exe.as_str()).chain(["hook", "opencode"]).chain(mcp.args.iter().skip(1).map(String::as_str)).collect();
    let body = OPENCODE_PLUGIN.replace("__CMD__", &json!(cmd).to_string());
    if update(path, &read(path)?, &body)? { println!("opencode hooks plugin written to {}", path.display()); }
    Ok(())
}

fn json_config(path: &Path, edit: impl FnOnce(&mut Map<String, Value>) -> Res<()>) -> Res<()> {
    let text = read(path)?;
    let mut config: Map<String, Value> = if text.is_empty() && !path.try_exists()? { Map::new() } else {
        serde_json::from_str(&text).map_err(|_| format!("{} is not valid JSON; fix it first, nothing was changed", path.display()))?
    };
    let before = config.clone();
    edit(&mut config)?;
    if before != config { update(path, &text, &serde_json::to_string_pretty(&config)?)?; }
    Ok(())
}

fn object<'a>(config: &'a mut Map<String, Value>, key: &str) -> Res<&'a mut Map<String, Value>> {
    config.entry(key).or_insert_with(|| json!({})).as_object_mut().ok_or_else(|| format!("{key} must be an object").into())
}

fn install_json_hooks(path: &Path, mcp: &Mcp, tool: &str, remove: bool) -> Res<()> {
    json_config(path, |config| {
        if remove && !config.contains_key("hooks") { return Ok(()); }
        let hooks = object(config, "hooks")?;
        for (event, arg) in [("UserPromptSubmit", "prompt"), ("Stop", "stop")] {
            if remove && !hooks.contains_key(event) { continue; }
            let groups = hooks.entry(event).or_insert_with(|| json!([])).as_array_mut().ok_or_else(|| format!("hooks.{event} must be an array"))?;
            for group in groups.iter_mut() {
                if let Some(entries) = group.get_mut("hooks").and_then(Value::as_array_mut) {
                    entries.retain(|h| {
                        let cmd = field(h, "command");
                        !(cmd.contains("recall") && cmd.contains(&format!(" hook {tool} {arg}")))
                    });
                }
            }
            groups.retain(|g| !g["hooks"].as_array().is_some_and(Vec::is_empty));
            if !remove {
                groups.push(json!({"hooks": [{"type": "command", "timeout": 10, "command": hook_cmd(mcp,tool,arg)}]}));
            }
            if groups.is_empty() { hooks.remove(event); }
        }
        Ok(())
    })
}

fn shell_quote(s: &str) -> String {
    if !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&b)) { s.into() }
    else { format!("'{}'", s.replace('\'', "'\"'\"'")) }
}

fn mcp_json(path: &Path, key: &str, entry: Value, remove: bool, keep_existing: bool) -> Res<()> {
    json_config(path, |config| {
        if remove && !config.contains_key(key) { return Ok(()); }
        let servers = object(config, key)?;
        if remove { servers.remove("recall"); }
        else if !keep_existing || !servers.contains_key("recall") { servers.insert("recall".into(), entry); }
        Ok(())
    })
}

fn codex_mcp(path: &Path, mcp: &Mcp, remove: bool) -> Res<()> {
    const HEADER: &str = "[mcp_servers.recall]";
    let text = read(path)?;
    let mut found = false;
    let mut skipping = false;
    let mut out = String::new();
    for line in text.split_inclusive('\n') {
        let t = line.trim_start();
        if t.strip_prefix(HEADER).is_some_and(|s| s.trim().is_empty() || s.trim_start().starts_with('#')) {
            found = true;
            skipping = true;
        } else if t.starts_with('[') { skipping = false; }
        if !skipping { out.push_str(line); }
    }
    if remove {
        if found { update(path, &text, &out)?; }
    } else if !found {
        let prefix = if text.is_empty() { "" } else { "\n\n" };
        let entry = format!("{}{prefix}{HEADER}\ncommand = {}\nargs = {}\n", text.trim_end_matches('\n'), json!(mcp.exe), mcp.json_args());
        update(path, &text, &entry)?;
    }
    Ok(())
}

fn hermes_mcp(path: &Path, mcp: &Mcp, remove: bool) -> Res<()> {
    let text = read(path)?;
    let mut lines: Vec<_> = text.lines().map(str::to_owned).collect();
    let found = lines.iter().position(|l| l.starts_with("mcp_servers:"));
    let (start, mut end) = if let Some(i) = found {
        let header = lines[i]["mcp_servers:".len()..].trim();
        if !header.is_empty() && !header.starts_with('#') {
            if remove { return Ok(()); }
            if !matches!(header, "{}" | "null" | "~") { return Err("expected a block mapping for mcp_servers".into()); }
            lines[i] = "mcp_servers:".into();
        }
        let end = (i+1..lines.len()).find(|&j| {
            let l = &lines[j];
            !l.trim().is_empty() && !l.starts_with(char::is_whitespace) && !l.starts_with('#')
        }).unwrap_or(lines.len());
        (i+1, end)
    } else {
        if remove { return Ok(()); }
        if !lines.is_empty() { lines.push(String::new()); }
        lines.push("mcp_servers:".into());
        (lines.len(), lines.len())
    };
    fn indent(l: &str) -> usize { l.len() - l.trim_start().len() }
    let depth = lines[start..end].iter().filter(|l| !l.trim().is_empty() && !l.trim_start().starts_with('#')).map(|l| indent(l)).min().unwrap_or(2);
    let mut i = start;
    let mut removed = false;
    while i < end {
        if indent(&lines[i]) == depth && ["recall:", "\"recall\":", "'recall':"].iter().any(|key| lines[i].trim_start().starts_with(key)) {
            let stop = (i+1..end).find(|&j| {
                let l = &lines[j];
                !l.trim().is_empty() && indent(l) <= depth
            }).unwrap_or(end);
            lines.drain(i..stop);
            end -= stop - i;
            removed = true;
        } else { i += 1; }
    }
    if !remove {
        let pad = " ".repeat(depth);
        let mut block = vec![format!("{pad}recall:"), format!("{pad}  command: {}", json!(mcp.exe)), format!("{pad}  args:")];
        let plain = |a: &str| !a.is_empty() && a.bytes().all(|b| b.is_ascii_alphanumeric() || b"_./-".contains(&b)) && !a.starts_with('-');
        block.extend(mcp.args.iter().map(|a| if plain(a) { format!("{pad}    - {a}") } else { format!("{pad}    - {}", json!(a)) }));
        block.push(format!("{pad}  enabled: true"));
        lines.splice(end..end, block);
    }
    if !remove || removed { update(path, &text, &(lines.join("\n") + "\n"))?; }
    Ok(())
}

/// Install/remove the Recall web UI as an autostart service for the current OS.
/// macOS: launchd LaunchAgent; Linux systemd user unit. Returns (ok, message).
/// The Rust binary needs no interpreter, so no PYTHONPATH is injected.
pub(crate) fn install_service(home: &Path, exe: &str, remove: bool) -> Res<(bool, String)> {
    #[cfg(target_os = "macos")]
    {
        let uid: u32 = unsafe { libc::getuid() };
        let plist = home.join("Library/LaunchAgents/com.ecancan.recall.plist");
        if remove {
            let _ = Command::new("launchctl")
                .arg("bootout")
                .arg(format!("gui/{uid}/com.ecancan.recall"))
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
            remove_file(&plist)?;
            return Ok((true, format!("removed {}", plist.display())));
        }
        let args = [exe, "serve", "--port", "8765"]
            .iter().map(|a| format!("<string>{a}</string>")).collect::<String>();
        let content = format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>com.ecancan.recall</string>
<key>ProgramArguments</key><array>{args}</array>
<key>WorkingDirectory</key><string>{}</string>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key><true/>
<key>ThrottleInterval</key><integer>10</integer>
<key>StandardOutPath</key><string>{home}/.recall/serve.out.log</string>
<key>StandardErrorPath</key><string>{home}/.recall/serve.err.log</string>
</dict></plist>
"#, home.display(), home = home.display());
        write(&plist, &content)?;
        let r = Command::new("launchctl")
            .arg("bootstrap").arg(format!("gui/{uid}")).arg(&plist)
            .stdout(Stdio::piped()).stderr(Stdio::piped())
            .output()?;
        if !r.status.success() {
            return Ok((false, format!(
                "plist written to {} but bootstrap failed ({}); run manually: launchctl bootstrap gui/{uid} {}",
                plist.display(),
                take(String::from_utf8_lossy(if r.stderr.is_empty() { &r.stdout } else { &r.stderr }).trim(), 200),
                plist.display())));
        }
        return Ok((true, format!("launchd service installed from {}", plist.display())));
    }
    #[cfg(target_os = "linux")]
    {
        let unit = home.join(".config/systemd/user/recall-serve.service");
        if remove {
            let _ = Command::new("systemctl").args(["--user", "disable", "--now", "recall-serve.service"])
                .stdout(Stdio::null()).stderr(Stdio::null()).status();
            remove_file(&unit)?;
            let _ = Command::new("systemctl").args(["--user", "daemon-reload"])
                .stdout(Stdio::null()).stderr(Stdio::null()).status();
            return Ok((true, format!("removed {}", unit.display())));
        }
        let content = format!(
            "[Unit]\nDescription=Recall web UI (127.0.0.1:8765)\nAfter=network.target\n\n[Service]\nType=simple\nExecStart={exe} serve --port 8765\nRestart=on-failure\nRestartSec=3\nWorkingDirectory={}\n\n[Install]\nWantedBy=default.target\n",
            home.display());
        write(&unit, &content)?;
        let _ = Command::new("systemctl").args(["--user", "daemon-reload"])
            .stdout(Stdio::null()).stderr(Stdio::null()).status();
        let user = env::var("USER").unwrap_or_else(|_| "hermes".into());
        let _ = Command::new("loginctl").args(["enable-linger", &user])
            .stdout(Stdio::null()).stderr(Stdio::null()).status();
        let r = Command::new("systemctl").args(["--user", "enable", "--now", "recall-serve.service"])
            .stdout(Stdio::null()).stderr(Stdio::null())
            .status()?;
        if !r.success() {
            return Ok((false, format!("unit written to {} but enable failed; run: systemctl --user enable --now recall-serve.service", unit.display())));
        }
        return Ok((true, format!("systemd user service installed from {}", unit.display())));
    }
    #[allow(unreachable_code)]
    {
        let _ = (home, exe, remove);
        Ok((false, "autostart service not supported on this platform (manual: recall serve --port 8765)".into()))
    }
}

/// How the harness should launch Recall's MCP server. `force` replaces an existing entry.
pub(crate) struct Mcp { pub exe: String, pub args: Vec<String>, pub remote: bool, pub force: bool }

impl Mcp {
    fn json_args(&self) -> Value { json!(self.args) }
    fn command_line(&self) -> Vec<String> { std::iter::once(self.exe.clone()).chain(self.args.iter().cloned()).collect() }
}

pub fn install(target: &str, remove: bool, no_service: bool, remote: Option<&str>, token_file: Option<&str>) -> Res<u8> {
    let home = store::expand_user("~");
    let exe = env::current_exe()?;
    let exe = exe.to_str().ok_or("Recall executable path is not UTF-8")?;
    let remote = remote.map(str::trim).filter(|r| !r.is_empty());
    if let Some(url) = remote {
        if !(url.starts_with("https://") || url.starts_with("http://127.0.0.1") || url.starts_with("http://localhost")) {
            return Err(format!("--remote must be an https:// URL (or loopback http): {url}").into());
        }
    }
    let mut args = vec!["mcp".to_string()];
    if let Some(url) = remote {
        args.extend(["--remote".into(), url.into()]);
        if let Some(tf) = token_file.map(str::trim).filter(|t| !t.is_empty()) {
            let tf = store::expand_user(tf);
            if !remove && !tf.is_file() { println!("warning: token file {} does not exist yet", tf.display()); }
            args.extend(["--token-file".into(), tf.to_string_lossy().into_owned()]);
        }
    }
    let mcp = Mcp { exe: exe.to_string(), args, remote: remote.is_some(), force: false };
    if target == "service" {
        if mcp.remote { println!("--remote: no local web UI service needed (use the central web UI)"); return Ok(0); }
        let (ok, msg) = install_service(&home, exe, remove)?;
        println!("{msg}");
        return Ok(if ok { 0 } else { 1 });
    }
    if target == "detected" {
        let mut status = 0;
        // A harness counts as installed if its binary is on PATH or its own config exists
        // (~/.hermes alone is not enough: other tools create ~/.hermes/cache).
        let on_path = |name: &str| env::var_os("PATH").is_some_and(|paths| env::split_paths(&paths).any(|d| d.join(format!("{name}{}", env::consts::EXE_SUFFIX)).is_file()));
        for (name, marker) in [("claude", ".claude"), ("hermes", ".hermes/config.yaml"), ("codex", ".codex"), ("opencode", ".config/opencode")] {
            if home.join(marker).exists() || (name == "claude" && home.join(".claude.json").is_file()) || on_path(name) {
                status |= install_one(&home, &mcp, name, remove)?;
            }
        }
        return Ok(status);
    }
    if target != "all" { return install_one(&home, &mcp, target, remove); }
    for target in ["claude", "codex", "hermes", "opencode"] { if install_one(&home, &mcp, target, remove)? != 0 { return Ok(1); } }
    if !remove && !mcp.remote { print_skills(&home)?; }
    if !no_service && !mcp.remote {
        let (_, msg) = install_service(&home, exe, remove)?;
        println!("web ui service: {msg}");
    }
    println!("all targets done");
    Ok(0)
}

pub(crate) fn install_one(home: &Path, mcp: &Mcp, target: &str, remove: bool) -> Res<u8> {
    let exe = mcp.exe.as_str();
    if target == "claude" {
        let p = home.join(".claude/settings.json");
        install_json_hooks(&p, mcp, target, remove)?;
        println!("hooks {} {}", if remove { "removed from" } else { "added to" }, p.display());
        if !remove {
            let cj = home.join(".claude.json");
            mcp_json(&cj, "mcpServers", json!({"type": "stdio", "command": exe, "args": mcp.json_args(), "env": {}}), false, false)?;
            mcp_json(&p, "mcpServers", json!({"command": exe, "args": mcp.json_args(), "env": {}}), false, false)?;
            println!("mcp server registered in {} (also mirrored to ~/.claude/settings.json)", cj.display());
        }
        let md = home.join(".claude/CLAUDE.md");
        println!("{}: {}", md.display(), if install_snippet(&md, remove, mcp.remote)? { "updated" } else { "already up to date" });
        print_skill_for(home, ".claude", remove)?;
        return Ok(0);
    }
    let dir = home.join(match target {
        "codex" => ".codex", "hermes" => ".hermes", "opencode" => ".config/opencode", _ => return Err(format!("unknown install target {target}").into()),
    });
    let p = dir.join("AGENTS.md");
    println!("{}: {}", p.display(), if install_snippet(&p, remove, mcp.remote)? { "updated" } else { "already up to date" });
    match target {
        "codex" => {
            let p = dir.join("hooks.json");
            install_json_hooks(&p, mcp, target, remove)?;
            println!("hooks {} {}", if remove { "removed from" } else { "added to" }, p.display());
        }
        "opencode" => plugin(&dir.join("plugins/recall-hooks.js"), mcp, remove)?,
        _ => {}
    }
    let p = match target {
        "codex" => {
            let p = dir.join("config.toml");
            if (mcp.remote || mcp.force) && !remove { codex_mcp(&p, mcp, true)?; }
            codex_mcp(&p, mcp, remove)?; p
        }
        "hermes" => { let p = dir.join("config.yaml"); hermes_mcp(&p, mcp, remove)?; hermes_hooks(&p, mcp, remove)?; p }
        "opencode" => { let p = dir.join("opencode.json"); mcp_json(&p, "mcp", json!({"type": "local", "command": mcp.command_line(), "enabled": true}), remove, !(mcp.remote || mcp.force))?; p }
        _ => unreachable!(),
    };
    println!("mcp server {} {}", if remove { "removed from" } else { "registered in" }, p.display());
    {
        let sub = match target { "codex" => ".codex", "hermes" => ".hermes", _ => ".config/opencode" };
        print_skill_for(home, sub, remove)?;
    }
    Ok(0)
}

fn print_skill_for(home: &Path, dir: &str, remove: bool) -> Res<()> {
    let d = home.join(dir).join("skills/recall");
    let changed = write_skill(&d, remove)?;
    let p = d.join("SKILL.md");
    if remove { if changed { println!("recall skill removed from {}", p.display()); } }
    else { println!("recall skill -> {} ({})", p.display(), if changed { "installed" } else { "already up to date" }); }
    Ok(())
}

fn print_skills(home: &Path) -> Res<()> {
    for (p, changed) in install_skill(home, false)? {
        println!("recall skill -> {} ({})", p.display(), if changed { "installed" } else { "already up to date" });
    }
    Ok(())
}
