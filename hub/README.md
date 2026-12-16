# recall-hub

Shared knowledge server for [Recall](../README.md). Local Recall users publish
chosen memories with the `recall_publish` MCP tool; everyone with access can
find them with `recall_search scope=hub|all` or the hub's own MCP endpoint.

Go + [Goravel](https://www.goravel.dev) (Laravel-style: routes, controllers,
middleware, artisan commands, config). Storage and search live in the
framework-free package `app/hub`.

## Search backends

| `HUB_DB_DRIVER` | Index | Ranking |
|---|---|---|
| `sqlite` | FTS5 (`unicode61`, same as local Recall) | `bm25(fts, 4.0, 1.0)` |
| `postgres` + pg_search | ParadeDB `bm25` index | Tantivy BM25, title boost 4 |
| `postgres` without pg_search | weighted `tsvector` + GIN | Go BM25 (k1 1.2, b 0.75, title ×4) |

`HUB_PG_SEARCH=auto` uses pg_search when `CREATE EXTENSION pg_search` works,
otherwise falls back to tsvector. `/health` reports the active mode.

Text goes through the same TR/EN analysis as local Recall (`ışıkları` →
`isik`), so a query finds the same notes on both. Queries use FTS5 syntax on
every backend: `words` (all, relaxed to any if nothing matches), `"phrase"`,
`prefix*`, `AND` / `OR` / `NOT`, parentheses.

## Publishing is two-step and user-approved

1. `POST /api/v1/notes` (or MCP `hub_publish` / local `recall_publish`) without
   `confirm` returns the redacted preview and a confirm token. Nothing is stored.
2. The same request plus `confirm` stores it. The token is HMAC-signed, bound
   to the user and the exact content, and expires after 10 minutes.

Secrets are redacted on the client (Rust `privacy.rs`) and again on the hub
(`app/hub/redact.go`); both are tested against `testdata/privacy_vectors.json`.
`recall install claude` adds a PreToolUse hook that makes Claude Code ask the
user before the confirming `recall_publish` call. Republishing the same local
id creates a new version; `DELETE /api/v1/notes/{id}` withdraws a note.

## Access

Users get bearer tokens (`rhub_…`, only a SHA-256 hash is stored) with scopes
`read`, `publish`, `admin`. Spaces are `public` (every user can read) or `team`
(members only); roles are `reader`, `writer`, `owner`.

## Run

```sh
cp .env.example .env            # set APP_KEY (32 chars)
go build -o recall-hub .
./recall-hub artisan hub:migrate
./recall-hub artisan hub:space infra --visibility=team
./recall-hub artisan hub:user alice --member=public:writer --member=infra:owner
./recall-hub artisan hub:token alice --scopes=read,publish --name=macbook   # printed once
./recall-hub                     # http://127.0.0.1:8445
```

Client side (local Recall):

```sh
export RECALL_HUB_URL=https://hub.example:8445
export RECALL_HUB_TOKEN_FILE=~/.config/recall/hub.token
```

Direct MCP: `POST /mcp` (Streamable HTTP, stateless) with
`Authorization: Bearer rhub_…`; tools `hub_search`, `hub_get`, `hub_recent`,
`hub_spaces`, `hub_publish`, `hub_unpublish`.

REST: `GET /health`, and under `/api/v1` with the bearer token: `GET /me`,
`GET /spaces`, `GET /search?q=&space=&project=&kind=&author=&limit=`,
`GET /recent`, `POST /notes`, `GET /notes/{id}`, `DELETE /notes/{id}`.

## Test

```sh
go test ./...                                   # sqlite
HUB_TEST_PG_DSN=postgres://…/scratch go test ./...   # + postgres pg_search and tsvector (wipes tables)
```

## CI

The workflow lives in `deploy/github-workflow-hub.yml`. The token used for the
first push lacked the `workflow` scope, so it has not been moved yet; enable it with
`git mv hub/deploy/github-workflow-hub.yml .github/workflows/hub.yml`.
