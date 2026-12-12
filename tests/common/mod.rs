//! Shared helpers for black-box tests against the built `recall` binary.
//! Every test gets its own temp dir used as both RECALL_HOME's parent and HOME,
//! so the real ~/.recall and real harness configs are never touched.
#![allow(dead_code)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

pub const BIN: &str = env!("CARGO_BIN_EXE_recall");

static NEXT: AtomicUsize = AtomicUsize::new(0);

pub fn unique_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let d = std::env::temp_dir().join(format!(
        "recall-it-{tag}-{}-{}-{nanos}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Temp sandbox: `root/h` is the Recall home, `root/home` is $HOME.
pub struct Sandbox {
    pub root: PathBuf,
    pub home: PathBuf,
    pub user_home: PathBuf,
}

impl Sandbox {
    pub fn new(tag: &str) -> Self {
        let root = unique_dir(tag);
        let home = root.join("h");
        let user_home = root.join("home");
        std::fs::create_dir_all(&user_home).unwrap();
        Sandbox { root, home, user_home }
    }

    pub fn cmd(&self, args: &[&str]) -> Command {
        let mut c = Command::new(BIN);
        c.arg("--home").arg(&self.home).args(args);
        c.env("HOME", &self.user_home)
            .env("USERPROFILE", &self.user_home)
            .env("RECALL_HOME", &self.home)
            .env_remove("RECALL_REMOTE_URL")
            .env_remove("RECALL_MCP_TOKEN_FILE")
            .env_remove("RECALL_WEB_DIST");
        c
    }

    /// Run with empty stdin; returns (exit code, stdout).
    pub fn run(&self, args: &[&str]) -> (i32, String) {
        self.run_stdin(args, "")
    }

    pub fn run_stdin(&self, args: &[&str], input: &str) -> (i32, String) {
        let mut child = self
            .cmd(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn recall");
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        (
            out.status.code().unwrap_or(-1),
            String::from_utf8(out.stdout).expect("utf8 stdout"),
        )
    }

    pub fn out(&self, args: &[&str]) -> String {
        let (code, out) = self.run(args);
        assert_eq!(code, 0, "recall {args:?} exited {code}: {out}");
        out
    }

    pub fn json(&self, args: &[&str]) -> serde_json::Value {
        let out = self.out(args);
        serde_json::from_str(&out).unwrap_or_else(|e| panic!("bad json from {args:?}: {e}\n{out}"))
    }

    pub fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.home.join("recall.db")).unwrap()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub fn write(p: &Path, text: &str) {
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(p, text).unwrap();
}

pub fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
}
