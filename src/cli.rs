//! Data commands for the Recall CLI.

use serde_json::{Map, Value};

use crate::store::{now, query_maps, query_value, AddOpts, Res, SearchOpts, Store};

#[derive(clap::Subcommand)]
pub enum DataCommand {
    /// Save a fact or note.
    Save {
        text: String,
        #[arg(long, default_value = "")]
        project: String,
        #[arg(long)]
        title: Option<String>,
        #[arg(long, default_value = "")]
        tool: String,
        #[arg(long, default_value = "note")]
        kind: String,
    },
    /// Search memories, ranked by relevance.
    Search {
        query: String,
        #[arg(short, default_value_t = 5, allow_negative_numbers = true)]
        n: i64,
        #[arg(long)]
        project: Option<String>,
        #[arg(long)]
        strict: bool,
        #[arg(long)]
        json: bool,
    },
    /// Build a compact context block for a prompt.
    Context {
        query: String,
        #[arg(long, default_value_t = 350, allow_negative_numbers = true)]
        budget: i64,
        #[arg(long)]
        project: Option<String>,
        #[arg(long, default_value = "cli")]
        tool: String,
    },
    /// Print one memory.
    Show { id: String },
    /// List recent memories.
    Recent {
        #[arg(short, default_value_t = 8, allow_negative_numbers = true)]
        n: i64,
        #[arg(long)]
        project: Option<String>,
    },
    /// Index a notes folder incrementally.
    Index {
        path: String,
        #[arg(long)]
        no_prune: bool,
    },
    /// Replace a wrong memory, retaining its history.
    Correct { id: String, text: String },
    /// Delete a memory.
    Forget { id: String },
    /// Show usage, speed, and token savings.
    Stats {
        #[arg(long)]
        json: bool,
    },
    /// Check health and find duplicate or stale notes.
    Doctor {
        #[arg(long)]
        fix: bool,
    },
    /// Find unused memories; dry-run unless --execute is passed.
    Clean {
        #[arg(long, default_value_t = 90, allow_negative_numbers = true)]
        days: i64,
        #[arg(long)]
        never_used: bool,
        #[arg(long, default_value_t = 0, allow_negative_numbers = true)]
        min_uses: i64,
        #[arg(long)]
        kind: Vec<String>,
        #[arg(long)]
        execute: bool,
        #[arg(long)]
        json: bool,
    },
    /// Export all memories as JSON.
    Export {
        #[arg(long)]
        out: Option<std::path::PathBuf>,
    },
}

pub fn run(s: &mut Store, cmd: DataCommand) -> Result<u8, Box<dyn std::error::Error + Send + Sync>> {
    run_data(s, cmd)
}

fn run_data(s: &mut Store, cmd: DataCommand) -> Res<u8> {
    match cmd {
        DataCommand::Save {
            text,
            project,
            title,
            tool,
            kind,
        } => {
            let (id, state) = s.add_commit(
                &text,
                AddOpts {
                    source: Some("cli".into()),
                    project: Some(project),
                    title,
                    tool: Some(tool),
                    kind: Some(kind),
                    ..AddOpts::default()
                },
            )?;
            let id = id.unwrap_or_default();
            println!(
                "{}",
                match state {
                    "new" => format!("saved {id}"),
                    "dup" => format!("already known: {id}"),
                    "updated" => format!("updated {id}"),
                    "same" => format!("unchanged {id}"),
                    _ => "nothing to save".into(),
                }
            );
        }
        DataCommand::Search {
            query,
            n,
            project,
            strict,
            json,
        } => {
            let hits = s.search(
                &query,
                &SearchOpts {
                    limit: n,
                    project: project.as_deref(),
                    strict,
                    tool: "cli",
                    ..SearchOpts::default()
                },
            )?;
            if json {
                println!("{}", serde_json::to_string_pretty(&hits)?);
            } else if hits.is_empty() {
                println!("no match");
            } else {
                for h in hits {
                    let score = h["score"].as_f64().unwrap_or_default();
                    let title = truncate(&h["title"], 40);
                    let text = truncate(&h["text"], 90).replace('\n', " ");
                    println!(
                        "{score:6.2}  {title:40}  {text}\n        {}",
                        text_of(&h["id"])
                    );
                }
            }
        }
        DataCommand::Context {
            query,
            budget,
            project,
            tool,
        } => {
            println!(
                "{}",
                crate::context::build(s, &query, budget, project.as_deref(), &tool)?.0
            );
        }
        DataCommand::Show { id } => {
            let Some(d) = s.get(&id, true)? else {
                println!("not found");
                return Ok(1);
            };
            println!(
                "# {}  [{}/{}] {}\n{}",
                text_of(&d["title"]),
                text_of(&d["kind"]),
                text_of(&d["status"]),
                text_of(&d["project"]),
                text_of(&d["text"])
            );
        }
        DataCommand::Recent { n, project } => {
            for d in s.recent(project.as_deref(), n)? {
                println!(
                    "{:>4}  {:5}  {:50}  {}",
                    ago(d["updated"].as_f64().unwrap_or_default()),
                    text_of(&d["kind"]),
                    truncate(&d["title"], 50),
                    text_of(&d["id"])
                );
            }
        }
        DataCommand::Index { path, no_prune } => {
            let r = s.index_dir_with_prune(&path, !no_prune)?;
            println!(
                "{}",
                ["new", "updated", "same", "private", "sensitive", "removed"]
                    .iter()
                    .filter(|&&k| r[k].as_i64().unwrap_or_default() != 0)
                    .map(|&k| format!("{k}={}", r[k]))
                    .collect::<Vec<_>>()
                    .join("  ")
            );
        }
        DataCommand::Correct { id, text } => match s.correct(&id, &text)? {
            Some(id) => println!("corrected -> {id}"),
            None => println!("not found"),
        },
        DataCommand::Forget { id } => {
            println!(
                "{}",
                if s.forget(&id)? {
                    "forgotten"
                } else {
                    "not found"
                }
            );
        }
        DataCommand::Stats { json } => {
            let st = s.stats()?;
            if json {
                println!("{}", serde_json::to_string_pretty(&st)?);
            } else {
                print_stats(&st);
            }
        }
        DataCommand::Doctor { fix } => doctor(s, fix)?,
        DataCommand::Clean {
            days,
            never_used,
            min_uses,
            kind,
            execute,
            json,
        } => {
            let never = never_used || min_uses == 0;
            let r = s.clean(days, never, min_uses, Some(kind), execute)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&r)?);
            } else {
                for row in r["rows"].as_array().into_iter().flatten().take(20) {
                    let verb = if execute { "del" } else { "would delete" };
                    println!(
                        "{verb}  {:10} uses={}  {}  {}",
                        text_of(&row["kind"]),
                        row["uses"],
                        truncate(&row["title"], 60),
                        text_of(&row["id"])
                    );
                }
                if r["deleted"].as_u64().unwrap_or_default() > 0 {
                    let usage = if never {
                        "never used".into()
                    } else {
                        format!("uses<={min_uses}")
                    };
                    println!("cleaned {} doc(s) (>{days}d old, {usage})", r["deleted"]);
                } else if r["candidates"].as_u64().unwrap_or_default() > 0 && !execute {
                    println!(
                        "dry-run: {} candidate(s) — add --execute to delete",
                        r["candidates"]
                    );
                } else {
                    println!("nothing to clean");
                }
            }
        }
        DataCommand::Export { out } => {
            let rows = query_maps(&s.db, "SELECT * FROM docs", &[])?;
            // Python: json.dumps(data, ensure_ascii=False, indent=1)
            let mut buf = Vec::new();
            let mut ser = serde_json::Serializer::with_formatter(&mut buf, serde_json::ser::PrettyFormatter::with_indent(b" "));
            serde::Serialize::serialize(&rows, &mut ser)?;
            let json = String::from_utf8(buf)?;
            if let Some(path) = out {
                std::fs::write(&path, json)?;
                println!("exported {} -> {}", rows.len(), path.display());
            } else {
                println!("{json}");
            }
        }
    }
    Ok(0)
}

fn text_of(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn truncate(v: &Value, n: usize) -> String {
    text_of(v).chars().take(n).collect()
}

fn ago(ts: f64) -> String {
    let d = (now() - ts).max(0.0) as u64;
    if d >= 86400 {
        format!("{}d", d / 86400)
    } else if d >= 3600 {
        format!("{}h", d / 3600)
    } else {
        format!("{}m", d / 60)
    }
}

fn print_stats(st: &Map<String, Value>) {
    println!(
        "memories {} ({} chunks, {} MB)  history {}",
        st["docs"], st["chunks"], st["db_mb"], st["retired"]
    );
    for (label, key) in [("by kind", "by_kind"), ("by tool", "by_tool")] {
        let pairs = st[key]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join("  ");
        println!("{label}   {pairs}");
    }
    println!(
        "search    {} runs, {} cached, avg {} ms",
        st["searches"], st["search_cache_hits"], st["search_avg_ms"]
    );
    println!(
        "tokens    delivered {} vs {} if whole notes -> saved {} ({}%)",
        st["tokens_delivered"], st["tokens_if_full_notes"], st["tokens_saved"], st["saved_percent"]
    );
    println!(
        "usage     never used {} · used ≥1 {}",
        st["never_used"], st["used_once_plus"]
    );
    if let Some(top) = st["top_used"].as_array().filter(|top| !top.is_empty()) {
        let names = top
            .iter()
            .take(5)
            .map(|t| {
                let title = truncate(&t["title"], 30);
                let name = if title.is_empty() {
                    text_of(&t["id"])
                } else {
                    &title
                };
                format!("{name} ({}×)", t["uses"])
            })
            .collect::<Vec<_>>()
            .join(", ");
        println!("top used  {names}");
    }
}

fn doctor(s: &Store, fix: bool) -> Res<()> {
    let stats = s.stats()?;
    println!("ok  {} memories, {} MB", stats["docs"], stats["db_mb"]);
    let mut problems = 0;
    let duplicates = query_maps(
        &s.db,
        "SELECT hash FROM docs WHERE status='active' GROUP BY hash HAVING COUNT(*)>1",
        &[],
    )?;
    for row in duplicates {
        problems += 1;
        let hash = text_of(&row["hash"]);
        let ids = query_maps(
            &s.db,
            "SELECT id FROM docs WHERE hash=? AND status='active' ORDER BY updated DESC,id",
            &[hash.to_owned().into()],
        )?;
        if let Some(keep) = ids.first() {
            println!("dup  {}x  keep {}", ids.len(), text_of(&keep["id"]));
            if fix {
                for row in &ids[1..] {
                    s.forget(text_of(&row["id"]))?;
                }
            }
        }
    }
    for row in query_maps(&s.db, "SELECT id,source FROM docs WHERE kind='file'", &[])? {
        if std::path::Path::new(text_of(&row["source"])).try_exists()? {
            continue;
        }
        problems += 1;
        let id = text_of(&row["id"]);
        println!("gone {id}");
        if fix {
            s.forget(id)?;
        }
    }
    let empty = query_value(
        &s.db,
        "SELECT COUNT(*) FROM docs WHERE id NOT IN (SELECT doc FROM chunks)",
        &[],
    )?;
    if empty.as_i64().unwrap_or_default() > 0 {
        problems += 1;
        println!("warn {empty} memories without chunks");
    }
    if fix {
        println!("pruned {} old log rows", s.prune(90)?);
    }
    if problems == 0 {
        println!("clean");
    } else {
        let hint = if fix {
            ""
        } else {
            "  (run: recall doctor --fix)"
        };
        println!("{problems} issue(s){hint}");
    }
    // Leftovers of the Python version are reported separately (they never block `clean`).
    for line in crate::migrate::legacy_summary() {
        println!("legacy {line}  (run: recall migrate)");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    #[derive(Parser)]
    struct Args {
        #[command(subcommand)]
        cmd: DataCommand,
    }

    #[test]
    fn correction_preserves_history_and_clean_requires_execute() {
        let home =
            std::env::temp_dir().join(format!("recall-cli-{}-{}", std::process::id(), now()));
        let mut store = Store::open(&home).unwrap();
        let mut call = |args: &[&str]| {
            let cmd = Args::try_parse_from(std::iter::once("recall").chain(args.iter().copied()))
                .unwrap()
                .cmd;
            run(&mut store, cmd).unwrap()
        };
        let old = format!("note:{}", &crate::store::sha1_hex("Wrong entry")[..12]);
        let new = format!("note:{}", &crate::store::sha1_hex("Corrected entry")[..12]);
        assert_eq!(call(&["save", "Wrong entry", "--project", "test"]), 0);
        assert_eq!(call(&["correct", &old, "Corrected entry"]), 0);
        assert_eq!(
            call(&["clean", "--days", "-1", "--kind", "note", "--kind", "task"]),
            0
        );
        assert_eq!(call(&["show", &new]), 0);
        assert_eq!(
            call(&["clean", "--days", "-1", "--min-uses", "1", "--execute"]),
            0
        );
        assert_eq!(call(&["show", &new]), 1);
        assert_eq!(
            store.get(&old, false).unwrap().unwrap()["status"],
            "superseded"
        );
        assert!(store.forget(&old).unwrap());
        assert!(!store.forget(&old).unwrap());
        drop(store);
        std::fs::remove_dir_all(home).unwrap();
    }
}
