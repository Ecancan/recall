# Migration verification reports

Evidence that the Rust binary (v0.5.0) behaves like the last Python release
(git tag `python-final`). Everything lives in [`verification/`](verification/).

| Report | What it shows |
|---|---|
| [parity.md](verification/parity.md) | Output parity of CLI, MCP and web endpoints (byte-identical except help text) |
| [replay.md](verification/replay.md) | Recorded sessions replayed against both versions: CLI 19/19, MCP HTTP 15/15, web 6/6 |
| [benchmark.md](verification/benchmark.md) | Performance: CLI ~5–6× faster; server RSS 21.9 MB → 6.4 MB on the production host |

The scripts and recordings in `verification/` (`cli-replay.sh`, `cli-run.sh`,
`svc-replay.sh`, `svc-run.sh`, `verify.sh`, `verify.mjs`, `*.jsonl`) compare against
the old implementation, so re-running them **requires a checkout of the
`python-final` tag** (`git worktree add ../recall-python-final python-final`). They are
not needed to use or build Recall.

User-facing migration steps: [../MIGRATION.md](../MIGRATION.md).
