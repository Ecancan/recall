package hub

import (
	"context"
	"database/sql"
	"strings"
)

// sqliteDialect stores chunks in an FTS5 table with the same tokenizer and
// bm25 column weights (title 4, body 1) as local Recall.
type sqliteDialect struct{}

func (sqliteDialect) name() string { return "sqlite" }

func commonSchema(autoID, real string) []string {
	r := strings.NewReplacer("AUTOID", autoID, "REAL", real)
	stmts := []string{
		`CREATE TABLE IF NOT EXISTS meta(k TEXT PRIMARY KEY, v TEXT)`,
		`CREATE TABLE IF NOT EXISTS users(id AUTOID, name TEXT NOT NULL UNIQUE, admin INTEGER NOT NULL DEFAULT 0, created REAL)`,
		`CREATE TABLE IF NOT EXISTS tokens(id AUTOID, user_id BIGINT NOT NULL REFERENCES users(id), name TEXT NOT NULL DEFAULT '',
			hash TEXT NOT NULL UNIQUE, scopes TEXT NOT NULL, created REAL, last_used REAL, revoked REAL)`,
		`CREATE TABLE IF NOT EXISTS spaces(id AUTOID, name TEXT NOT NULL UNIQUE, visibility TEXT NOT NULL, created REAL)`,
		`CREATE TABLE IF NOT EXISTS members(space_id BIGINT NOT NULL REFERENCES spaces(id), user_id BIGINT NOT NULL REFERENCES users(id),
			role TEXT NOT NULL, PRIMARY KEY(space_id, user_id))`,
		`CREATE TABLE IF NOT EXISTS notes(id TEXT PRIMARY KEY, space_id BIGINT NOT NULL REFERENCES spaces(id),
			author_id BIGINT NOT NULL REFERENCES users(id), origin_client TEXT NOT NULL, origin_id TEXT NOT NULL,
			title TEXT NOT NULL, body TEXT NOT NULL, kind TEXT NOT NULL, project TEXT NOT NULL DEFAULT '', tags TEXT NOT NULL DEFAULT '',
			lang TEXT NOT NULL, hash TEXT NOT NULL, version INTEGER NOT NULL, status TEXT NOT NULL, redactions INTEGER NOT NULL DEFAULT 0,
			created REAL NOT NULL, updated REAL NOT NULL, UNIQUE(space_id, author_id, origin_client, origin_id))`,
		`CREATE INDEX IF NOT EXISTS notes_space ON notes(space_id, status, updated)`,
		`CREATE TABLE IF NOT EXISTS note_versions(note_id TEXT NOT NULL, version INTEGER NOT NULL, title TEXT, body TEXT, hash TEXT,
			created REAL, PRIMARY KEY(note_id, version))`,
		`CREATE TABLE IF NOT EXISTS chunks(id AUTOID, note_id TEXT NOT NULL, n INTEGER NOT NULL, head TEXT NOT NULL DEFAULT '',
			text TEXT NOT NULL, title_terms TEXT NOT NULL DEFAULT '', body_terms TEXT NOT NULL DEFAULT '',
			title_len INTEGER NOT NULL DEFAULT 0, body_len INTEGER NOT NULL DEFAULT 0)`,
		`CREATE INDEX IF NOT EXISTS chunks_note ON chunks(note_id)`,
		`CREATE TABLE IF NOT EXISTS audit(id AUTOID, ts REAL NOT NULL, actor_id BIGINT, action TEXT NOT NULL, note_id TEXT, detail TEXT)`,
	}
	for i := range stmts {
		stmts[i] = r.Replace(stmts[i])
	}
	return stmts
}

func (sqliteDialect) schema() []string {
	return append(commonSchema("INTEGER PRIMARY KEY AUTOINCREMENT", "REAL"),
		`CREATE VIRTUAL TABLE IF NOT EXISTS fts USING fts5(title, body, tokenize='unicode61 remove_diacritics 0')`)
}

func (sqliteDialect) setup(ctx context.Context, s *Store) (string, error) {
	// WAL + busy timeout so the queue worker and HTTP handlers can share the file.
	for _, p := range []string{"PRAGMA journal_mode=WAL", "PRAGMA busy_timeout=5000", "PRAGMA foreign_keys=ON"} {
		if _, err := s.db.ExecContext(ctx, p); err != nil {
			return "", err
		}
	}
	return "fts5", nil
}

func (sqliteDialect) rebind(q string) string { return q }

func (sqliteDialect) insertID(ctx context.Context, tx *sql.Tx, q string, args ...any) (int64, error) {
	r, err := tx.ExecContext(ctx, q, args...)
	if err != nil {
		return 0, err
	}
	return r.LastInsertId()
}

func (sqliteDialect) indexChunk(ctx context.Context, tx *sql.Tx, id int64, c IndexedChunk) error {
	_, err := tx.ExecContext(ctx, "INSERT INTO fts(rowid,title,body) VALUES(?,?,?)", id, c.TitleTerms, c.BodyTerms)
	return err
}

func (sqliteDialect) unindexNote(ctx context.Context, tx *sql.Tx, noteID string) error {
	_, err := tx.ExecContext(ctx, "DELETE FROM fts WHERE rowid IN (SELECT id FROM chunks WHERE note_id=?)", noteID)
	return err
}

func (sqliteDialect) search(ctx context.Context, s *Store, root Node, where string, args []any, limit int) ([]scored, error) {
	q := `SELECT c.id, bm25(fts, 4.0, 1.0) FROM fts JOIN chunks c ON c.id=fts.rowid JOIN notes n ON n.id=c.note_id
		WHERE fts MATCH ? AND ` + where + ` ORDER BY 2 LIMIT ?`
	all := append([]any{RenderFTS5(root)}, args...)
	rows, err := s.db.QueryContext(ctx, q, append(all, limit)...)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []scored
	for rows.Next() {
		var c scored
		if err := rows.Scan(&c.chunkID, &c.score); err != nil {
			return nil, err
		}
		c.score = -c.score // FTS5 bm25 is "lower is better"
		out = append(out, c)
	}
	return out, rows.Err()
}
