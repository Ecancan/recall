package config

import (
	"github.com/Ecancan/recall/hub/app/facades"
)

func init() {
	config := facades.Config()
	config.Add("hub", map[string]any{
		// sqlite (FTS5, single host) or postgres (pg_search BM25 / tsvector).
		"driver": config.Env("HUB_DB_DRIVER", "sqlite"),
		// sqlite: file path. postgres: postgres://user:pass@host:port/db?sslmode=disable
		"dsn": config.Env("HUB_DB_DSN", "storage/hub.db"),
		// postgres only: auto (pg_search if installable, else tsvector), pg_search, tsvector.
		"pg_search": config.Env("HUB_PG_SEARCH", "auto"),
		// Signs publish confirm tokens. Falls back to APP_KEY.
		"secret": config.Env("HUB_SECRET", config.Env("APP_KEY", "")),
		// Run schema migrations when the server starts.
		"auto_migrate": config.Env("HUB_AUTO_MIGRATE", true),
	})
}
