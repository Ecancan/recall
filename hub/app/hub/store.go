package hub

import (
	"context"
	"crypto/rand"
	"crypto/sha256"
	"database/sql"
	"encoding/hex"
	"errors"
	"fmt"
	"sort"
	"strings"
	"time"
)

// Store is the SQL storage shared by both drivers; full-text search is the
// only part that differs and lives behind the dialect interface.
type Store struct {
	db *sql.DB
	d  dialect
}

// IndexedChunk is a chunk plus the index terms both drivers search on.
type IndexedChunk struct {
	Chunk
	TitleTerms string
	BodyTerms  string
}

type scored struct {
	chunkID int64
	score   float64 // higher is better
}

type dialect interface {
	name() string
	schema() []string
	// setup runs after schema (extensions, search indexes) and reports the
	// search mode it ended up with.
	setup(ctx context.Context, s *Store) (string, error)
	rebind(q string) string
	insertID(ctx context.Context, tx *sql.Tx, q string, args ...any) (int64, error)
	indexChunk(ctx context.Context, tx *sql.Tx, id int64, c IndexedChunk) error
	unindexNote(ctx context.Context, tx *sql.Tx, noteID string) error
	search(ctx context.Context, s *Store, root Node, where string, args []any, limit int) ([]scored, error)
}

// Open wraps an existing *sql.DB. driver is "sqlite" or "postgres"; pgMode is
// "auto", "pg_search" or "tsvector" (postgres only).
func Open(db *sql.DB, driver, pgMode string) (*Store, error) {
	switch driver {
	case "sqlite":
		return &Store{db: db, d: sqliteDialect{}}, nil
	case "postgres", "pgx":
		if pgMode == "" {
			pgMode = "auto"
		}
		if pgMode != "auto" && pgMode != "pg_search" && pgMode != "tsvector" {
			return nil, fmt.Errorf("unknown postgres search mode %q", pgMode)
		}
		return &Store{db: db, d: &pgDialect{want: pgMode}}, nil
	}
	return nil, fmt.Errorf("unsupported driver %q (want sqlite or postgres)", driver)
}

func (s *Store) DB() *sql.DB    { return s.db }
func (s *Store) Driver() string { return s.d.name() }

// SearchMode reports how full-text search runs: fts5, pg_search or tsvector.
func (s *Store) SearchMode(ctx context.Context) string {
	v, _ := s.Meta(ctx, "search_mode")
	return v
}

func now() float64 { return float64(time.Now().UnixMilli()) / 1000 }

func (s *Store) exec(ctx context.Context, q string, args ...any) (sql.Result, error) {
	return s.db.ExecContext(ctx, s.d.rebind(q), args...)
}

func (s *Store) query(ctx context.Context, q string, args ...any) (*sql.Rows, error) {
	return s.db.QueryContext(ctx, s.d.rebind(q), args...)
}

func (s *Store) row(ctx context.Context, q string, args ...any) *sql.Row {
	return s.db.QueryRowContext(ctx, s.d.rebind(q), args...)
}

// Migrate creates or upgrades the schema. Safe to run repeatedly.
func (s *Store) Migrate(ctx context.Context) error {
	for _, q := range s.d.schema() {
		if _, err := s.db.ExecContext(ctx, q); err != nil {
			return fmt.Errorf("migrate: %w\n%s", err, q)
		}
	}
	mode, err := s.d.setup(ctx, s)
	if err != nil {
		return err
	}
	if err := s.SetMeta(ctx, "search_mode", mode); err != nil {
		return err
	}
	return s.SetMeta(ctx, "schema_version", "1")
}

func (s *Store) Meta(ctx context.Context, k string) (string, error) {
	var v string
	err := s.row(ctx, "SELECT v FROM meta WHERE k=?", k).Scan(&v)
	if errors.Is(err, sql.ErrNoRows) {
		return "", nil
	}
	return v, err
}

func (s *Store) SetMeta(ctx context.Context, k, v string) error {
	_, err := s.exec(ctx, "INSERT INTO meta(k,v) VALUES(?,?) ON CONFLICT(k) DO UPDATE SET v=excluded.v", k, v)
	return err
}

// ---- users, tokens, spaces ----

func (s *Store) CreateUser(ctx context.Context, name string, admin bool) (User, error) {
	name = strings.TrimSpace(name)
	if name == "" {
		return User{}, fmt.Errorf("%w: empty user name", ErrInvalid)
	}
	tx, err := s.db.BeginTx(ctx, nil)
	if err != nil {
		return User{}, err
	}
	defer tx.Rollback()
	id, err := s.d.insertID(ctx, tx, "INSERT INTO users(name,admin,created) VALUES(?,?,?)", name, b2i(admin), now())
	if err != nil {
		return User{}, err
	}
	return User{ID: id, Name: name, Admin: admin}, tx.Commit()
}

func (s *Store) UserByName(ctx context.Context, name string) (User, error) {
	var u User
	var admin int
	err := s.row(ctx, "SELECT id,name,admin FROM users WHERE name=?", name).Scan(&u.ID, &u.Name, &admin)
	if errors.Is(err, sql.ErrNoRows) {
		return u, ErrNotFound
	}
	u.Admin = admin == 1
	return u, err
}

func hashToken(plain string) string {
	h := sha256.Sum256([]byte(plain))
	return hex.EncodeToString(h[:])
}

// CreateToken returns the plaintext token; only its hash is stored.
func (s *Store) CreateToken(ctx context.Context, userID int64, name string, scopes []string) (string, int64, error) {
	for _, sc := range scopes {
		if sc != ScopeRead && sc != ScopePublish && sc != ScopeAdmin {
			return "", 0, fmt.Errorf("%w: unknown scope %q", ErrInvalid, sc)
		}
	}
	raw := make([]byte, 24)
	if _, err := rand.Read(raw); err != nil {
		return "", 0, err
	}
	plain := "rhub_" + hex.EncodeToString(raw)
	tx, err := s.db.BeginTx(ctx, nil)
	if err != nil {
		return "", 0, err
	}
	defer tx.Rollback()
	id, err := s.d.insertID(ctx, tx, "INSERT INTO tokens(user_id,name,hash,scopes,created) VALUES(?,?,?,?,?)",
		userID, name, hashToken(plain), strings.Join(scopes, ","), now())
	if err != nil {
		return "", 0, err
	}
	return plain, id, tx.Commit()
}

func (s *Store) RevokeToken(ctx context.Context, id int64) error {
	r, err := s.exec(ctx, "UPDATE tokens SET revoked=? WHERE id=? AND revoked IS NULL", now(), id)
	if err != nil {
		return err
	}
	if n, _ := r.RowsAffected(); n == 0 {
		return ErrNotFound
	}
	return nil
}

func (s *Store) Authenticate(ctx context.Context, plain string) (*Principal, error) {
	if !strings.HasPrefix(plain, "rhub_") {
		return nil, ErrUnauthorized
	}
	p := &Principal{Scopes: map[string]bool{}}
	var scopes string
	var admin int
	err := s.row(ctx, `SELECT t.id, t.scopes, u.id, u.name, u.admin FROM tokens t JOIN users u ON u.id=t.user_id
		WHERE t.hash=? AND t.revoked IS NULL`, hashToken(plain)).Scan(&p.TokenID, &scopes, &p.User.ID, &p.User.Name, &admin)
	if errors.Is(err, sql.ErrNoRows) {
		return nil, ErrUnauthorized
	}
	if err != nil {
		return nil, err
	}
	p.User.Admin = admin == 1
	for _, sc := range strings.Split(scopes, ",") {
		if sc != "" {
			p.Scopes[sc] = true
		}
	}
	// Best effort; a failed timestamp must not fail the request.
	_, _ = s.exec(ctx, "UPDATE tokens SET last_used=? WHERE id=?", now(), p.TokenID)
	return p, nil
}

func (s *Store) CreateSpace(ctx context.Context, name, visibility string) (Space, error) {
	name = strings.TrimSpace(name)
	if name == "" || strings.ContainsAny(name, " /") {
		return Space{}, fmt.Errorf("%w: space name must be non-empty without spaces or '/'", ErrInvalid)
	}
	if visibility != VisPublic && visibility != VisTeam {
		return Space{}, fmt.Errorf("%w: visibility must be public or team", ErrInvalid)
	}
	tx, err := s.db.BeginTx(ctx, nil)
	if err != nil {
		return Space{}, err
	}
	defer tx.Rollback()
	id, err := s.d.insertID(ctx, tx, "INSERT INTO spaces(name,visibility,created) VALUES(?,?,?)", name, visibility, now())
	if err != nil {
		return Space{}, err
	}
	return Space{ID: id, Name: name, Visibility: visibility}, tx.Commit()
}

func (s *Store) AddMember(ctx context.Context, spaceID, userID int64, role string) error {
	if role != RoleReader && role != RoleWriter && role != RoleOwner {
		return fmt.Errorf("%w: role must be reader, writer or owner", ErrInvalid)
	}
	_, err := s.exec(ctx, `INSERT INTO members(space_id,user_id,role) VALUES(?,?,?)
		ON CONFLICT(space_id,user_id) DO UPDATE SET role=excluded.role`, spaceID, userID, role)
	return err
}

// Spaces lists the spaces a user can read, with the user's role in each.
func (s *Store) Spaces(ctx context.Context, u User) ([]Space, error) {
	rows, err := s.query(ctx, `SELECT sp.id, sp.name, sp.visibility, COALESCE(m.role,'') FROM spaces sp
		LEFT JOIN members m ON m.space_id=sp.id AND m.user_id=?
		WHERE sp.visibility='public' OR m.user_id IS NOT NULL OR ?=1 ORDER BY sp.name`, u.ID, b2i(u.Admin))
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []Space
	for rows.Next() {
		var sp Space
		if err := rows.Scan(&sp.ID, &sp.Name, &sp.Visibility, &sp.Role); err != nil {
			return nil, err
		}
		if u.Admin && sp.Role == "" {
			sp.Role = RoleOwner
		}
		out = append(out, sp)
	}
	return out, rows.Err()
}

func (s *Store) SpaceByName(ctx context.Context, name string) (Space, error) {
	var sp Space
	err := s.row(ctx, "SELECT id,name,visibility FROM spaces WHERE name=?", name).Scan(&sp.ID, &sp.Name, &sp.Visibility)
	if errors.Is(err, sql.ErrNoRows) {
		return sp, ErrNotFound
	}
	return sp, err
}

// ---- notes ----

const noteCols = `n.id, sp.name, n.space_id, u.name, n.author_id, n.origin_client, n.origin_id, n.title, n.body,
	n.kind, n.project, n.tags, n.lang, n.hash, n.version, n.status, n.redactions, n.created, n.updated`

const noteFrom = ` FROM notes n JOIN spaces sp ON sp.id=n.space_id JOIN users u ON u.id=n.author_id`

func scanNote(sc interface{ Scan(...any) error }) (*Note, error) {
	var n Note
	var tags string
	err := sc.Scan(&n.ID, &n.Space, &n.SpaceID, &n.Author, &n.AuthorID, &n.OriginClient, &n.OriginID, &n.Title, &n.Body,
		&n.Kind, &n.Project, &tags, &n.Lang, &n.Hash, &n.Version, &n.Status, &n.Redactions, &n.Created, &n.Updated)
	if err != nil {
		return nil, err
	}
	if tags != "" {
		n.Tags = strings.Split(tags, ",")
	}
	return &n, nil
}

func (s *Store) GetNote(ctx context.Context, id string) (*Note, error) {
	n, err := scanNote(s.row(ctx, "SELECT "+noteCols+noteFrom+" WHERE n.id=?", id))
	if errors.Is(err, sql.ErrNoRows) {
		return nil, ErrNotFound
	}
	return n, err
}

// PutNote inserts or versions a note and reindexes its chunks atomically.
// Returns "new", "updated" or "same".
func (s *Store) PutNote(ctx context.Context, n *Note, chunks []IndexedChunk) (string, error) {
	tx, err := s.db.BeginTx(ctx, nil)
	if err != nil {
		return "", err
	}
	defer tx.Rollback()
	q := func(sqlText string, args ...any) error {
		_, err := tx.ExecContext(ctx, s.d.rebind(sqlText), args...)
		return err
	}
	var oldVersion int
	var oldHash, oldStatus, oldTitle, oldBody, oldMeta string
	err = tx.QueryRowContext(ctx, s.d.rebind(`SELECT version, hash, status, title, body, kind||'|'||project||'|'||tags
		FROM notes WHERE id=?`), n.ID).Scan(&oldVersion, &oldHash, &oldStatus, &oldTitle, &oldBody, &oldMeta)
	exists := err == nil
	if err != nil && !errors.Is(err, sql.ErrNoRows) {
		return "", err
	}
	tags := strings.Join(n.Tags, ",")
	t := now()
	status := "new"
	switch {
	case exists && oldStatus == "active" && oldHash == n.Hash && oldTitle == n.Title &&
		oldMeta == n.Kind+"|"+n.Project+"|"+tags:
		n.Version = oldVersion
		return "same", nil
	case exists:
		status = "updated"
		n.Version = oldVersion + 1
		if err := q(`INSERT INTO note_versions(note_id,version,title,body,hash,created) VALUES(?,?,?,?,?,?)
			ON CONFLICT(note_id,version) DO NOTHING`, n.ID, oldVersion, oldTitle, oldBody, oldHash, t); err != nil {
			return "", err
		}
		if err := s.d.unindexNote(ctx, tx, n.ID); err != nil {
			return "", err
		}
		if err := q("DELETE FROM chunks WHERE note_id=?", n.ID); err != nil {
			return "", err
		}
		if err := q(`UPDATE notes SET title=?, body=?, kind=?, project=?, tags=?, lang=?, hash=?, version=?, status='active',
			redactions=?, updated=? WHERE id=?`, n.Title, n.Body, n.Kind, n.Project, tags, n.Lang, n.Hash, n.Version,
			n.Redactions, t, n.ID); err != nil {
			return "", err
		}
	default:
		n.Version = 1
		if err := q(`INSERT INTO notes(id,space_id,author_id,origin_client,origin_id,title,body,kind,project,tags,lang,hash,
			version,status,redactions,created,updated) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,'active',?,?,?)`,
			n.ID, n.SpaceID, n.AuthorID, n.OriginClient, n.OriginID, n.Title, n.Body, n.Kind, n.Project, tags, n.Lang,
			n.Hash, n.Version, n.Redactions, t, t); err != nil {
			return "", err
		}
	}
	for _, c := range chunks {
		id, err := s.d.insertID(ctx, tx, `INSERT INTO chunks(note_id,n,head,text,title_terms,body_terms,title_len,body_len)
			VALUES(?,?,?,?,?,?,?,?)`, n.ID, c.N, c.Head, c.Text, c.TitleTerms, c.BodyTerms,
			len(strings.Fields(c.TitleTerms)), len(strings.Fields(c.BodyTerms)))
		if err != nil {
			return "", err
		}
		if err := s.d.indexChunk(ctx, tx, id, c); err != nil {
			return "", err
		}
	}
	if err := auditTx(ctx, s, tx, n.AuthorID, "publish:"+status, n.ID, fmt.Sprintf("v%d", n.Version)); err != nil {
		return "", err
	}
	n.Status, n.Updated = "active", t
	return status, tx.Commit()
}

// Unpublish marks a note revoked and removes it from the index. The row and
// its versions stay for the audit trail.
func (s *Store) Unpublish(ctx context.Context, id string, actor int64) error {
	tx, err := s.db.BeginTx(ctx, nil)
	if err != nil {
		return err
	}
	defer tx.Rollback()
	r, err := tx.ExecContext(ctx, s.d.rebind("UPDATE notes SET status='revoked', updated=? WHERE id=? AND status='active'"), now(), id)
	if err != nil {
		return err
	}
	if k, _ := r.RowsAffected(); k == 0 {
		return ErrNotFound
	}
	if err := s.d.unindexNote(ctx, tx, id); err != nil {
		return err
	}
	if _, err := tx.ExecContext(ctx, s.d.rebind("DELETE FROM chunks WHERE note_id=?"), id); err != nil {
		return err
	}
	if err := auditTx(ctx, s, tx, actor, "unpublish", id, ""); err != nil {
		return err
	}
	return tx.Commit()
}

func auditTx(ctx context.Context, s *Store, tx *sql.Tx, actor int64, action, noteID, detail string) error {
	_, err := tx.ExecContext(ctx, s.d.rebind("INSERT INTO audit(ts,actor_id,action,note_id,detail) VALUES(?,?,?,?,?)"),
		now(), actor, action, noteID, detail)
	return err
}

// filter builds the shared WHERE clause (aliases: n = notes, u = users).
func filter(o SearchOpts) (string, []any) {
	var w []string
	var args []any
	w = append(w, "n.status='active'")
	if len(o.SpaceIDs) == 0 {
		w = append(w, "1=0")
	} else {
		w = append(w, "n.space_id IN ("+placeholders(len(o.SpaceIDs))+")")
		for _, id := range o.SpaceIDs {
			args = append(args, id)
		}
	}
	if o.Project != "" {
		w = append(w, "n.project=?")
		args = append(args, o.Project)
	}
	if len(o.Kinds) > 0 {
		w = append(w, "n.kind IN ("+placeholders(len(o.Kinds))+")")
		for _, k := range o.Kinds {
			args = append(args, k)
		}
	}
	if o.Author != "" {
		w = append(w, "n.author_id=(SELECT id FROM users WHERE name=?)")
		args = append(args, o.Author)
	}
	return strings.Join(w, " AND "), args
}

func (s *Store) Recent(ctx context.Context, o SearchOpts) ([]Note, error) {
	where, args := filter(o)
	rows, err := s.query(ctx, "SELECT "+noteCols+noteFrom+" WHERE "+where+" ORDER BY n.updated DESC LIMIT ?",
		append(args, clampLimit(o.Limit))...)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []Note
	for rows.Next() {
		n, err := scanNote(rows)
		if err != nil {
			return nil, err
		}
		n.Body = ""
		out = append(out, *n)
	}
	return out, rows.Err()
}

// Search runs a parsed query and returns one hit per note, best first.
func (s *Store) Search(ctx context.Context, q *Query, o SearchOpts) ([]Hit, error) {
	o.Limit = clampLimit(o.Limit)
	hits, err := s.searchNode(ctx, q.Root, o)
	if err == nil && len(hits) == 0 && q.Relaxed != nil {
		hits, err = s.searchNode(ctx, q.Relaxed, o)
	}
	return hits, err
}

func (s *Store) searchNode(ctx context.Context, root Node, o SearchOpts) ([]Hit, error) {
	where, args := filter(o)
	cands, err := s.d.search(ctx, s, root, where, args, max(o.Limit*10, 40))
	if err != nil || len(cands) == 0 {
		return nil, err
	}
	ids := make([]any, len(cands))
	score := map[int64]float64{}
	for i, c := range cands {
		ids[i] = c.chunkID
		score[c.chunkID] = c.score
	}
	rows, err := s.query(ctx, `SELECT c.id, c.head, c.text, n.id, n.title, n.kind, n.project, sp.name, u.name, n.version, n.updated
		FROM chunks c JOIN notes n ON n.id=c.note_id JOIN spaces sp ON sp.id=n.space_id JOIN users u ON u.id=n.author_id
		WHERE c.id IN (`+placeholders(len(ids))+")", ids...)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	best := map[string]*Hit{}
	terms := Terms(root)
	for rows.Next() {
		var cid int64
		var h Hit
		var text string
		if err := rows.Scan(&cid, &h.Head, &text, &h.ID, &h.Title, &h.Kind, &h.Project, &h.Space, &h.Author, &h.Version, &h.Updated); err != nil {
			return nil, err
		}
		h.Score = score[cid]
		if b, ok := best[h.ID]; !ok || h.Score > b.Score {
			h.Snippet = snippet(text, terms)
			best[h.ID] = &h
		}
	}
	if err := rows.Err(); err != nil {
		return nil, err
	}
	out := make([]Hit, 0, len(best))
	for _, h := range best {
		out = append(out, *h)
	}
	sort.SliceStable(out, func(i, j int) bool {
		if out[i].Score != out[j].Score {
			return out[i].Score > out[j].Score
		}
		return out[i].Updated > out[j].Updated
	})
	if len(out) > o.Limit {
		out = out[:o.Limit]
	}
	return out, nil
}

// snippet returns ~240 characters around the first word whose index term
// matches the query.
func snippet(text string, terms []string) string {
	const width = 240
	rs := []rune(text)
	if len(rs) <= width {
		return text
	}
	want := map[string]bool{}
	for _, t := range terms {
		want[t] = true
	}
	start := 0
	for _, loc := range wordRe.FindAllStringIndex(text, -1) {
		w := text[loc[0]:loc[1]]
		if want[Norm(w, "tr")] || want[Norm(w, "en")] || want[Norm(w, "xx")] {
			start = len([]rune(text[:loc[0]])) - 60
			break
		}
	}
	start = max(0, min(start, len(rs)-width))
	out := strings.TrimSpace(string(rs[start : start+width]))
	if start > 0 {
		out = "…" + out
	}
	if start+width < len(rs) {
		out += "…"
	}
	return out
}

func clampLimit(n int) int {
	if n <= 0 {
		return 10
	}
	return min(n, 50)
}

func placeholders(n int) string {
	return strings.TrimSuffix(strings.Repeat("?,", n), ",")
}

func b2i(b bool) int {
	if b {
		return 1
	}
	return 0
}
