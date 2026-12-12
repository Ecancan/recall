# Recall Rust Port — CPU/RSS Benchmark vs Python Baseline

## Objective
Compare the Rust release candidate (`recall` v0.4.0) against the Python baseline (`python3 -m recall.cli`) for CPU wall time and peak resident-set-size (RSS), using only isolated synthetic fixture data. No live Recall data (`$HOME/.recall`) is touched; every run points `--home`/`RECALL_HOME` at a scratch directory.

## Environment
- Repo: `/Users/ecancan/Documents/AIProjects/recall`, branch `feat/rust-port`
- Rust toolchain: cargo 1.100.1; release candidate built with `cargo build --release --locked`
  → `rust/target/release/recall` (11 MB, package `recall`, version 0.4.0)
- Python: 3.9.6, invoked as `PYTHONPATH=<repo>/src python3 -m recall.cli`
- Timing/RSS: `/usr/bin/time -l` (wall time + `maximum resident set size`)
- Rust env: `RUSTUP_HOME`/`CARGO_HOME` under `~/Documents/AIProjects/.migration-tools/`

## Fixture data (isolated, never live)
- 500 synthetic memories: `fixture fact <i> about topic-<i % 20>`, `--project bench`, `i = 1..500`
- Two scratch dirs under `~/.hermes/cache/scratch/bench-<pid>/`, one per implementation
  (`rust-fix`, `python-fix`), plus fresh copies for measurement (`*-measure`)
- Both implementations saved 500/500 memories; identical footprint: 500 docs, 500 chunks,
  0.36 MB database each

## Exact commands
Fixture generation (looped 500× per implementation):
- Rust:  `rust/target/release/recall --home <dir> save "fixture fact N about topic-M" --project bench`
- Python: `PYTHONPATH=src python3 -m recall.cli --home <dir> save "fixture fact N about topic-M" --project bench`

Timed invocation (search / context / server): each process wrapped in `/usr/bin/time -l`;
peak RSS taken from `maximum resident set size`. CLI loops run a fresh process per invocation
(wall time therefore includes per-invocation process startup).

Server (steady state, 500 docs loaded):
- Rust: `recall serve --port 18765`
- Python: `PYTHONPATH=src python3 -m recall.cli --home <dir> serve --port 18766`
  then `curl /api/overview` once, stop the server, read peak RSS from `/usr/bin/time -l`.

## Results
RSS is `maximum resident set size` from `/usr/bin-time -l`; on this macOS it is reported in
bytes and converted to MiB below. CLI-loop RSS is the per-invocation peak.

| Scenario | Rust wall | Rust peak RSS | Python wall | Python peak RSS | Rust vs Python |
|---|---|---|---|---|---|
| Fixture generation: 500 × save | 3.39 s | — | 16.38 s | — | 4.83× faster |
| search "fixture topic-7" × 50 | 0.27 s | 7.58 MiB | 1.70 s | 21.27 MiB | 6.38× faster |
| context "fixture" × 20 | 0.12 s | 7.56 MiB | 0.69 s | 21.27 MiB | 5.95× faster |
| serve (steady state, 500 docs) | — | 3.92 MiB | — | 9.86 MiB | ~2.5× lower RSS |

## Headline
The Rust release candidate is roughly **5–6× faster on CPU** for save/search/context and uses
about **2.5× less steady-state server RSS** than the Python baseline, on identical fixture data.

## Caveats
- `/usr/bin-time -l` on this macOS reports `maximum resident set size` in **bytes**, not KB;
  values above are converted to MiB.
- CLI wall time includes per-invocation process startup (Python interpreter startup dominates),
  so it measures end-to-end command latency rather than in-process throughput.
- Each timed search/context runs a fresh process; there is no cross-invocation index warm-up
  beyond the on-disk store/FTS.
- Python's `/api/overview` errors on this fixture: Python only builds the `vocab` FTS5 vocab
  table lazily in `store._vocab_fix`, which runs only on zero-hit searches, while the Rust port
  builds it eagerly. All 500 fixture searches return hits, so Python's `vocab` table is absent
  and `/api/overview` returns an error. The server process itself is up and steady-state RSS is
  still measured. This is pre-existing baseline behavior, reported for transparency.
- Only the steady-state server scenario reports server RSS; CLI search/context report per-process
  peak RSS.
- No live data touched; no credentials in output; no commit/push.
