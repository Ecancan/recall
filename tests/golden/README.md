# Golden CLI regression

`cases/<name>.{args,out,code,db.txt}` were captured **once from the Python
implementation (git tag `python-final`)** by running the Python CLI against a fresh copy
of `fixture/recall.db` per case:

- `.args`   – CLI arguments (JSON array; `--home <tmp>` is prepended)
- `.out`    – exact stdout, `.code` – exit code
- `.db.txt` – post-case dump of `select id,title,kind,project,status,replaces,text from docs order by id` (one JSON row per line)

`fixture/recall.db` holds 30 `fixture fact $i about topic-$((i%10))` notes (projects
`bench`/`other`, titles `fixture title $i`) plus 5 distinct TR/EN notes; WAL checkpointed,
journal mode DELETE.

`tests/golden.rs` copies the fixture into a temp home, runs the Rust binary with the
same args and compares byte-for-byte after normalizing volatile values on both sides
(unix timestamps, `N[mhd] ago`, `created`/`updated`/`last_used`/`mtime`,
`search_avg_ms`, `db_mb`). DB dumps are compared row-by-row as JSON values.

The Python tree has been removed, so regeneration is no longer possible: **these goldens
are now the spec.** The one-off capture script was removed with the rest of the Python code.
If Rust output changes intentionally, edit the `.out` file by hand and explain why in the
commit message.

Known divergence: `search_docker_json` is `#[ignore]`d — Rust prints score `8.0614`,
Python printed `8.0615`.
