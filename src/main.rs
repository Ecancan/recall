mod hooks;
mod cli;
mod context;
mod difflib;
mod http_mcp;
mod mcp;
mod migrate;
mod privacy;
mod remote;
mod store;
mod text;
mod tools;
mod web;

#[cfg(test)]
mod tests;

use clap::{CommandFactory, Parser, Subcommand};
use std::{path::PathBuf, process::ExitCode};

#[derive(Parser)]
#[command(version, about, disable_help_subcommand = true)]
struct Args {
    #[arg(long, env = "RECALL_HOME", default_value = "~/.recall")]
    home: String,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Serve the web UI on loopback
    Serve {
        #[arg(long, default_value_t = 8765)]
        port: u16,
        #[arg(long, env = "RECALL_WEB_DIST")]
        dist: Option<PathBuf>,
    },
    /// Serve MCP over stdio or Streamable HTTP
    Mcp {
        #[arg(long)]
        http: bool,
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        #[arg(long, default_value_t = 8767)]
        port: u16,
        #[arg(long, env = "RECALL_MCP_TOKEN_FILE", default_value = "")]
        token_file: String,
        #[arg(long)]
        remote: Option<String>,
    },
    /// Move this machine from the legacy Python Recall (or an older release) to this binary.
    /// Dry-run unless --apply.
    Migrate {
        #[arg(long)]
        apply: bool,
        /// Also rewrite /etc/systemd/system/recall-*.service (run with sudo on servers)
        #[arg(long)]
        system: bool,
        #[arg(long)]
        json: bool,
    },
    /// Update this binary from GitHub releases (checksum verified), then run `migrate --apply`.
    Upgrade {
        /// Release tag, e.g. v0.5.1 (default: latest)
        #[arg(long)]
        version: Option<String>,
        /// Only report whether a newer release exists (exit 10 if so)
        #[arg(long)]
        check: bool,
        /// Reinstall even if already on that version
        #[arg(long)]
        force: bool,
    },
    #[command(flatten)]
    Data(cli::DataCommand),
    #[command(flatten)]
    Tool(tools::ToolCommand),
}

pub async fn shutdown() {
    let ctrl_c = async { let _ = tokio::signal::ctrl_c().await; };
    #[cfg(unix)]
    let term = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => { signal.recv().await; }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
}

fn runtime() -> std::io::Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_current_thread().max_blocking_threads(4).enable_all().build()
}

/// Explicit --dist wins; otherwise the dashboard compiled into the binary;
/// otherwise a dev checkout or a system share dir.
fn web_dist(explicit: Option<PathBuf>) -> Option<PathBuf> {
    if explicit.is_some() { return explicit; }
    if web::has_embedded() { return None; }
    let dev = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("web/dist");
    if dev.join("index.html").is_file() { return Some(dev); }
    Some(PathBuf::from("/usr/local/share/recall/web"))
}

fn run(args: Args) -> store::Res<u8> {
    let home = store::expand_user(&args.home);
    match args.command {
        None => { Args::command().print_help()?; println!(); }
        Some(Command::Serve { port, dist }) => {
            runtime()?.block_on(web::serve(home, web_dist(dist), "127.0.0.1", port))?;
        }
        Some(Command::Mcp { http, host, port, token_file, remote }) => {
            let token = if token_file.is_empty() { None } else {
                Some(std::fs::read_to_string(store::expand_user(&token_file))?.trim().to_owned()).filter(|t| !t.is_empty())
            };
            if let Some(url) = remote {
                remote::serve_stdio_bridge(&url, token.as_deref())?;
            } else if http {
                runtime()?.block_on(http_mcp::serve(home, &host, port, token))?;
            } else {
                mcp::serve_stdio(&home)?;
            }
        }
        Some(Command::Migrate { apply, system, json }) => return migrate::migrate(&home, apply, system, json),
        Some(Command::Upgrade { version, check, force }) => return migrate::upgrade(version, check, force),
        Some(Command::Data(cmd)) => {
            let mut s = store::Store::open(&home)?;
            return cli::run(&mut s, cmd);
        }
        // install only edits harness configs; never create a local store for it
        Some(Command::Tool(tools::ToolCommand::Install { target, remove, no_service, remote, token_file })) => {
            return tools::install(&target, remove, no_service, remote.as_deref(), token_file.as_deref());
        }
        Some(Command::Tool(tools::ToolCommand::Hook{tool,event,remote,token_file})) => {
            if hooks::run(&home,&tool,&event,remote,token_file).is_err() { eprintln!("Recall hook unavailable; no confirmation"); }
        }
        Some(Command::Tool(cmd)) => {
            let mut s = store::Store::open(&home)?;
            return tools::run(&mut s, cmd);
        }
    }
    Ok(0)
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(code) => ExitCode::from(code),
        Err(error) => { eprintln!("recall: {error}"); ExitCode::FAILURE }
    }
}

#[cfg(test)]
mod parser_tests {
    use super::*;

    #[test]
    fn original_command_surface_parses() {
        Args::command().debug_assert();
        for argv in [
            "save hello --kind task", "search hello -n 2 --strict --json", "context hello --budget 12",
            "show id", "recent -n 2", "index path --no-prune", "correct id hello", "forget id",
            "add-tool test true", "run test hello --no-save", "tools", "hook claude stop",
            "install all --no-service", "install all --remote https://h:8443/mcp --token-file ~/.config/recall/token", "stats --json", "doctor --fix", "clean --kind note --kind task",
            "export --out file", "serve --port 9876", "mcp --http --token-file file", "mcp --remote https://localhost/mcp", "migrate", "migrate --apply --system --json", "upgrade --check", "upgrade --version v0.5.1 --force",
        ] {
            assert!(Args::try_parse_from(std::iter::once("recall").chain(argv.split_whitespace())).is_ok(), "{argv}");
        }
    }
}
