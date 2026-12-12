# Rust Anything whole-app replay: Python original vs Rust binary

Tool: rust-anything v5.3.1 (`app record` on the Python original, `app replay` on the Rust release binary).
Isolated: every case resets a scratch store from a fixture built by the Python CLI; `~/.recall` is never used.

| Surface | Script | Cases | Result (2026-12-12, macOS arm64) |
|---|---|---|---|
| CLI (stdout, stderr, exit code + SQLite state dump after each case) | `cli-replay.sh` + `cli.jsonl` | 19 | 19/19 passed |
| MCP Streamable HTTP (auth, 405/401, initialize, tools/list, tools/call, errors, notifications) | `svc-replay.sh` + `mcp.jsonl` | 15 | 15/15 passed |
| Web API (`/api/overview`, `/api/docs`, `/api/doc`, 501 on POST) | `svc-replay.sh` + `web.jsonl` | 6 | 6/6 passed |

Gaps found by replay and fixed in the port:
- `recall export` used 2-space JSON; Python prints `json.dumps(..., indent=1)`.
- Web API JSON used compact separators; Python uses `", "` / `": "`.
- Web 501 page and headers now match Python `http.server.send_error`.

Run:

```bash
export PATH=/path/to/rust-anything:$PATH
rust/verification/cli-replay.sh . rust/target/release/recall
rust/verification/svc-replay.sh . rust/target/release/recall
```

Not covered: semantic-trap inputs (`--no-traps`), argparse vs clap help/usage text (intentionally different),
`recall install` (covered by the scratch-HOME smoke test in CI instead).
