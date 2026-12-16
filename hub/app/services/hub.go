// Package services wires the framework-free hub core to Goravel config.
package services

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"strings"
	"sync"

	_ "github.com/jackc/pgx/v5/stdlib"
	_ "modernc.org/sqlite"

	"github.com/Ecancan/recall/hub/app/facades"
	"github.com/Ecancan/recall/hub/app/hub"
)

var (
	once    sync.Once
	service *hub.Service
	openErr error
)

// Hub returns the process-wide hub service, opening the database on first use.
func Hub() (*hub.Service, error) {
	once.Do(func() { service, openErr = open() })
	return service, openErr
}

func open() (*hub.Service, error) {
	cfg := facades.Config()
	driver := cfg.GetString("hub.driver")
	dsn := cfg.GetString("hub.dsn")
	var db *sql.DB
	var err error
	switch driver {
	case "sqlite":
		if !strings.HasPrefix(dsn, "file:") {
			dsn = "file:" + dsn
		}
		sep := "?"
		if strings.Contains(dsn, "?") {
			sep = "&"
		}
		dsn += sep + "_pragma=busy_timeout(5000)&_pragma=foreign_keys(1)&_pragma=journal_mode(WAL)"
		db, err = sql.Open("sqlite", dsn)
		if err == nil {
			db.SetMaxOpenConns(1) // one writer; keeps FTS5 and WAL simple
		}
	case "postgres":
		db, err = sql.Open("pgx", dsn)
		if err == nil {
			db.SetMaxOpenConns(10)
		}
	default:
		return nil, fmt.Errorf("HUB_DB_DRIVER must be sqlite or postgres, got %q", driver)
	}
	if err != nil {
		return nil, err
	}
	if err := db.Ping(); err != nil {
		return nil, fmt.Errorf("open %s database: %w", driver, err)
	}
	st, err := hub.Open(db, driver, cfg.GetString("hub.pg_search"))
	if err != nil {
		return nil, err
	}
	if cfg.GetBool("hub.auto_migrate") {
		if err := Migrate(context.Background(), st); err != nil {
			return nil, err
		}
	}
	return hub.NewService(st, []byte(cfg.GetString("hub.secret")))
}

// Migrate applies the schema and makes sure the default "public" space exists.
func Migrate(ctx context.Context, st *hub.Store) error {
	if err := st.Migrate(ctx); err != nil {
		return err
	}
	if _, err := st.SpaceByName(ctx, "public"); errors.Is(err, hub.ErrNotFound) {
		_, err = st.CreateSpace(ctx, "public", hub.VisPublic)
		return err
	} else {
		return err
	}
}
