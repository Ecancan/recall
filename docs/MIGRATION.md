# Migrating from Python Recall to the Rust binary

Recall up to tag `python-final` was a Python package (`pip install -e .`,
`python3 -m recall`, `PYTHONPATH`, launchd/systemd units running
`python -m recall serve`). From **v0.5.0** Recall is a single Rust binary, `recall`.

**Your data does not move.** The binary uses the same database file
(`~/.recall/recall.db`, or `$RECALL_HOME/recall.db`), the same CLI commands and the
same MCP tools. Migration only rewires the things that launch Recall.

## What `recall migrate` does

`recall migrate` prints a dry-run plan. `recall migrate --apply` executes it:

1. **Harness configs** — rewrites Recall entries that point at `python`, `-m recall`,
   `PYTHONPATH` or old entry scripts so they call the binary, preserving local vs
   `--remote` mode:
   - `~/.claude/settings.json` (hooks and `mcpServers`), `~/.claude.json`
   - `~/.codex/config.toml`
   - `~/.hermes/config.yaml`
   - `~/.config/opencode/opencode.json`
2. **Services** — replaces the legacy launchd agent (`com.ecancan.recall`) or systemd
   user unit (`recall-serve.service`) with one that runs `recall serve`.
3. **Shadowing entry points** — an old Python `recall` script found earlier on `PATH`
   is moved aside to `<path>.python-legacy`.
4. **Database** — before a version/schema change, backs it up to `~/.recall/backups/`
   (`VACUUM INTO`), runs an integrity check and upgrades the schema
   (`PRAGMA user_version`).
5. **Agent instructions** — refreshes installed `recall` skill files and AGENTS.md
   snippets.

Every edited config file leaves a **`.recall-bak`** copy next to it.
`--system` (run with `sudo`, servers) additionally rewrites
`/etc/systemd/system/recall-*.service` `ExecStart` lines that run the Python venv,
then runs `systemctl daemon-reload` and restarts the units. `--json` gives
machine-readable output. `recall doctor` reports leftover legacy references and
suggests `recall migrate`.

## (a) Personal machine: pip / PYTHONPATH install with a local store

```bash
# 1. Install the binary. The installer runs `recall migrate --apply` itself.
curl -fsSL https://github.com/Ecancan/recall/releases/latest/download/install.sh | sh

# 2. Make sure ~/.local/bin comes first on PATH, open a new shell, then check:
recall --version          # recall 0.5.0 (or newer)
recall doctor             # should report no legacy references

# 3. If you want to review first instead (or doctor still complains):
recall migrate            # dry run
recall migrate --apply

# 4. Optional cleanup of the old package
pip uninstall recall
```

Also remove any `PYTHONPATH=.../recall/src` export or shell alias you added for
the old version. `pip uninstall` is optional: migrate already moves the old entry
point aside so it cannot shadow the binary.

Restart Claude Code / Codex / Hermes / OpenCode so they pick up the new hook and
MCP commands. To rewire from scratch instead: `recall install all`.

## (b) Client machine wired to a central server

Clients never hold a local database; they reach the server through the built-in
stdio bridge (`recall mcp --remote URL --token-file FILE`).

```bash
curl -fsSL https://github.com/Ecancan/recall/releases/latest/download/install.sh | \
  sh -s -- --remote https://your-host:8443/mcp --token-file ~/.config/recall/mcp.token
```

or, with the binary already installed:

```bash
recall migrate --apply    # keeps remote mode for entries that were remote
# or rewire explicitly:
recall install all --remote https://your-host:8443/mcp --token-file ~/.config/recall/mcp.token
```

`--remote` removes local Claude hooks, never creates a local DB and keeps the token
only in its file. Verify with `recall doctor` and a `recall_stats` call from an agent.

## (c) Server running `recall-mcp` / `recall-web` systemd units from a venv

```bash
# 1. Back up the database (with the services still running is fine)
sudo sqlite3 /var/lib/recall/recall.db ".backup /var/lib/recall/recall-pre-rust.db"

# 2. Install the binary system-wide
curl -fsSL https://github.com/Ecancan/recall/releases/latest/download/install.sh | \
  sudo sh -s -- --dir /usr/local/bin

# 3. Rewrite the units and restart them (root only touches /etc/systemd/system)
sudo recall migrate --system          # dry run
sudo recall migrate --system --apply  # rewrites ExecStart, daemon-reload, restart

# 4. Stamp/back up the service store AS THE SERVICE USER (never as root: root-owned
#    recall.db-wal/-shm files would lock the service out)
sudo -u hermes RECALL_HOME=/var/lib/recall recall migrate --apply

# 5. Check
systemctl status recall-mcp recall-web
curl -s http://127.0.0.1:8767/health
```

Manual alternative: edit the units so they match
[`deploy/recall-mcp.service`](../deploy/recall-mcp.service) and
[`deploy/recall-web.service`](../deploy/recall-web.service):

```ini
Environment=RECALL_HOME=/var/lib/recall
User=hermes
ExecStart=/usr/local/bin/recall mcp --http --host 127.0.0.1 --port 8767 --token-file /etc/recall/mcp.token
# recall-web.service:
ExecStart=/usr/local/bin/recall serve --port 8765
```

then `sudo systemctl daemon-reload && sudo systemctl restart recall-mcp recall-web`.
Reverse proxies such as `tailscale serve` need no change (same ports). Once stable,
the old venv can be deleted.

## (d) Windows

```powershell
irm https://github.com/Ecancan/recall/releases/latest/download/install.ps1 | iex
# remote client:
& ([scriptblock]::Create((irm https://github.com/Ecancan/recall/releases/latest/download/install.ps1))) -Remote https://your-host:8443/mcp -TokenFile $HOME\.config\recall\mcp.token
```

The binary goes to `%LOCALAPPDATA%\Programs\recall` (added to the user PATH) and the
installer runs `recall migrate --apply`. Open a new terminal, then
`recall --version`, `recall doctor`, and optionally `pip uninstall recall`.

## Upgrading later

```bash
recall upgrade --check
recall upgrade                 # or: recall upgrade --version vX.Y.Z
```

`upgrade` verifies the release checksum, replaces the binary and runs
`recall migrate --apply`. A database written by a newer version refuses to open on an
older binary with a clear message — there is no silent downgrade.

## Rollback

1. **Configs:** restore each `<file>.recall-bak` over `<file>` (e.g.
   `cp ~/.claude/settings.json.recall-bak ~/.claude/settings.json`). On servers restore
   `/etc/systemd/system/recall-*.service.recall-bak`, then `systemctl daemon-reload`.
2. **Old entry point:** rename `<path>.python-legacy` back to `<path>`.
3. **Database:** only needed if the schema was upgraded — copy the newest file from
   `~/.recall/backups/` (or your `.backup` copy) over `recall.db` while nothing is
   running.
4. **Old code:** `git clone https://github.com/Ecancan/recall && cd recall && git checkout python-final && pip install -e .`
5. Remove the binary (`~/.local/bin/recall`, `/usr/local/bin/recall` or
   `%LOCALAPPDATA%\Programs\recall`).

## Compatibility

| Area | Status |
|---|---|
| Database format | Unchanged — same `recall.db`; schema versioned via `PRAGMA user_version` |
| CLI | Identical commands and flags (new: `migrate`, `upgrade`, `install --remote`, `mcp --remote`) |
| MCP tools | Identical: `recall_search`, `recall_context`, `recall_get`, `recall_recent`, `recall_save`, `recall_index`, `recall_stats`, `recall_clean` |
| Outputs | Byte-identical except `--help` text |
| `tools.json`, `aliases.json` | Kept and read as before |
| Web UI | Same dashboard, now embedded in the binary |

Evidence: [migration/README.md](migration/README.md).

## FAQ

**Does my data move?** No. Same file, read in place. A backup is taken before any
schema change.

**What about my hooks?** Rewritten by `recall migrate --apply` to call `recall hook …`;
the originals are in `.recall-bak`.

**Is the tool registry kept?** Yes, `tools.json` (`recall add-tool`) and
`aliases.json` are untouched.

**Do I need Python afterwards?** No.

**Can old and new run side by side?** Against the same DB, yes for reading, but don't
— after a schema upgrade the old version may not understand the database. Migrate
every machine that opens it.
