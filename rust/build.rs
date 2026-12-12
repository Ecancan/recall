//! Embed the prebuilt web dashboard (web/dist) so a single `recall` binary
//! serves the UI without any extra files. If web/dist is missing at build time
//! the binary still builds; `recall serve` then needs --dist / RECALL_WEB_DIST.
use std::{env, fs, path::{Path, PathBuf}};

fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, PathBuf)>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.path());
    for e in entries {
        let p = e.path();
        if p.is_dir() { walk(root, &p, out); }
        else if p.is_file() {
            let rel = p.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            out.push((rel, p.canonicalize().unwrap()));
        }
    }
}

fn main() {
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let dist = env::var_os("RECALL_EMBED_DIST").map(PathBuf::from).unwrap_or_else(|| manifest.join("../web/dist"));
    println!("cargo:rerun-if-env-changed=RECALL_EMBED_DIST");
    println!("cargo:rerun-if-changed={}", dist.display());
    let mut files = Vec::new();
    if dist.join("index.html").is_file() { walk(&dist, &dist, &mut files); }
    for (_, p) in &files { println!("cargo:rerun-if-changed={}", p.display()); }
    let mut code = String::from("pub static ASSETS: &[(&str, &[u8])] = &[\n");
    for (rel, p) in &files {
        code.push_str(&format!("    ({:?}, include_bytes!({:?})),\n", rel, p.display().to_string()));
    }
    code.push_str("];\n");
    fs::write(PathBuf::from(env::var("OUT_DIR").unwrap()).join("web_assets.rs"), code).unwrap();
}
