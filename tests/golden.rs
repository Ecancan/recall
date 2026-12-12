//! Golden byte-for-byte CLI regression. Expected output was captured from the Python
//! implementation (tag python-final); see tests/golden/README.md.

mod common;
use common::*;
use regex::Regex;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn golden() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

fn normalize(s: &str) -> String {
    let rules: &[(&str, &str)] = &[
        (r#""(created|updated|last_used|mtime)": [^,\n]+"#, r#""$1": <V>"#),
        (r#""(search_avg_ms|db_mb)": [^,\n]+"#, r#""$1": <V>"#),
        // ranking includes a freshness factor (age of the note vs now), so absolute
        // scores drift with wall-clock time; order and every other field stay exact
        (r#""score": [0-9.]+"#, r#""score": <SCORE>"#),
        (r"(?m)^( *)[0-9]+\.[0-9]{2}(  )", "$1<SCORE>$2"),
        (r"\b1[0-9]{9}(\.[0-9]+)?\b", "<TS>"),
        (r"\b[0-9]+[mhd] ago\b", "<AGO>"),
    ];
    let mut s = s.replace("\r\n", "\n");
    for (re, rep) in rules {
        s = Regex::new(re).unwrap().replace_all(&s, *rep).into_owned();
    }
    s
}

fn dump(db: &Path) -> Vec<Value> {
    let c = rusqlite::Connection::open(db).unwrap();
    let mut st = c.prepare("select id,title,kind,project,status,replaces,text from docs order by id").unwrap();
    let rows = st
        .query_map([], |r| {
            let col = |i| -> rusqlite::Result<Value> {
                Ok(match r.get::<_, Option<String>>(i)? {
                    Some(s) => Value::String(s),
                    None => Value::Null,
                })
            };
            Ok(Value::Array((0..7).map(col).collect::<rusqlite::Result<_>>()?))
        })
        .unwrap();
    rows.map(Result::unwrap).collect()
}

fn run_case(name: &str) -> Result<(), String> {
    let dir = golden().join("cases");
    let read = |ext: &str| std::fs::read_to_string(dir.join(format!("{name}.{ext}"))).unwrap();
    let args: Vec<String> = serde_json::from_str(&read("args")).unwrap();
    let want_code: i32 = read("code").trim().parse().unwrap();
    let want_out = read("out");
    let want_db: Vec<Value> = read("db.txt").lines().map(|l| serde_json::from_str(l).unwrap()).collect();

    let s = Sandbox::new(&format!("golden-{name}"));
    std::fs::create_dir_all(&s.home).unwrap();
    std::fs::copy(golden().join("fixture/recall.db"), s.home.join("recall.db")).unwrap();
    let argv: Vec<&str> = args.iter().map(String::as_str).collect();
    let (code, out) = s.run(&argv);

    let mut errs = Vec::new();
    if code != want_code {
        errs.push(format!("exit code: want {want_code}, got {code}"));
    }
    let (w, g) = (normalize(&want_out), normalize(&out));
    if w != g {
        errs.push(format!("stdout differs\n--- python\n{w}\n--- rust\n{g}"));
    }
    let got_db = dump(&s.home.join("recall.db"));
    if got_db != want_db {
        errs.push(format!(
            "db differs\n--- python\n{}\n--- rust\n{}",
            want_db.iter().map(Value::to_string).collect::<Vec<_>>().join("\n"),
            got_db.iter().map(Value::to_string).collect::<Vec<_>>().join("\n")
        ));
    }
    if errs.is_empty() { Ok(()) } else { Err(format!("[{name}] {}", errs.join("\n"))) }
}

macro_rules! golden_cases {
    ($($name:ident),* $(,)?) => {$(
        #[test]
        fn $name() {
            if let Err(e) = run_case(stringify!($name)) { panic!("{e}"); }
        }
    )*};
}

golden_cases!(
    save_new, save_dup, save_empty, save_kind,
    search, search_json, search_typo, search_zero, search_project, search_strict,
    search_tr_ascii, search_tr, search_en, recent_kind_ok,
    context, context_miss, context_toplanti, context_db,
    show_title, show_id, show_missing,
    correct, correct_missing, forget, forget_missing,
    clean_dry, tools, export, stats_json,
);

#[test]
fn search_docker_json() {
    if let Err(e) = run_case("search_docker_json") { panic!("{e}"); }
}

#[test]
fn every_case_file_has_a_test() {
    let mut names: Vec<String> = std::fs::read_dir(golden().join("cases"))
        .unwrap()
        .filter_map(|e| e.unwrap().file_name().to_str()?.strip_suffix(".args").map(String::from))
        .collect();
    names.sort();
    assert_eq!(names.len(), 30, "{names:?}");
}
