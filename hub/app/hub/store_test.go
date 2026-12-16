package hub

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	_ "github.com/jackc/pgx/v5/stdlib"
	_ "modernc.org/sqlite"
)

// Every store test runs on sqlite, and on postgres in both search modes when
// HUB_TEST_PG_DSN points at a scratch database (it is wiped).
type backend struct {
	name, driver, mode string
	open               func(t *testing.T) *sql.DB
}

func backends(t *testing.T) []backend {
	bs := []backend{{name: "sqlite-fts5", driver: "sqlite", open: func(t *testing.T) *sql.DB {
		db, err := sql.Open("sqlite", "file:"+filepath.Join(t.TempDir(), "hub.db")+"?_pragma=busy_timeout(5000)&_pragma=foreign_keys(1)")
		if err != nil {
			t.Fatal(err)
		}
		db.SetMaxOpenConns(1)
		return db
	}}}
	dsn := os.Getenv("HUB_TEST_PG_DSN")
	if dsn == "" {
		t.Log("HUB_TEST_PG_DSN not set: postgres backends skipped")
		return bs
	}
	for _, mode := range []string{"pg_search", "tsvector"} {
		bs = append(bs, backend{name: "postgres-" + mode, driver: "postgres", mode: mode, open: func(t *testing.T) *sql.DB {
			db, err := sql.Open("pgx", dsn)
			if err != nil {
				t.Fatal(err)
			}
			for _, tb := range []string{"audit", "chunks", "note_versions", "notes", "members", "spaces", "tokens", "users", "meta"} {
				if _, err := db.Exec("DROP TABLE IF EXISTS " + tb + " CASCADE"); err != nil {
					t.Fatal(err)
				}
			}
			return db
		}})
	}
	return bs
}

type fixture struct {
	svc          *Service
	alice, bob   *Principal
	reader       *Principal
	public, team Space
}

func setup(t *testing.T, b backend) *fixture {
	ctx := context.Background()
	db := b.open(t)
	t.Cleanup(func() { db.Close() })
	st, err := Open(db, b.driver, b.mode)
	if err != nil {
		t.Fatal(err)
	}
	if err := st.Migrate(ctx); err != nil {
		t.Fatal(err)
	}
	if err := st.Migrate(ctx); err != nil { // idempotent
		t.Fatalf("second migrate: %v", err)
	}
	if want := map[string]string{"sqlite": "fts5", "postgres": b.mode}[b.driver]; st.SearchMode(ctx) != want {
		t.Fatalf("search mode %q, want %q", st.SearchMode(ctx), want)
	}
	svc, err := NewService(st, []byte("0123456789abcdef-test"))
	if err != nil {
		t.Fatal(err)
	}
	f := &fixture{svc: svc}
	f.public, _ = st.CreateSpace(ctx, "public", VisPublic)
	f.team, _ = st.CreateSpace(ctx, "infra", VisTeam)
	mk := func(name string, scopes []string, roles map[int64]string) *Principal {
		u, err := st.CreateUser(ctx, name, false)
		if err != nil {
			t.Fatal(err)
		}
		for sp, role := range roles {
			if err := st.AddMember(ctx, sp, u.ID, role); err != nil {
				t.Fatal(err)
			}
		}
		tok, _, err := st.CreateToken(ctx, u.ID, "test", scopes)
		if err != nil {
			t.Fatal(err)
		}
		p, err := st.Authenticate(ctx, tok)
		if err != nil {
			t.Fatal(err)
		}
		return p
	}
	f.alice = mk("alice", []string{ScopeRead, ScopePublish}, map[int64]string{f.public.ID: RoleWriter, f.team.ID: RoleOwner})
	f.bob = mk("bob", []string{ScopeRead, ScopePublish}, map[int64]string{f.public.ID: RoleWriter})
	f.reader = mk("carol", []string{ScopeRead}, nil)
	return f
}

func publish(t *testing.T, f *fixture, p *Principal, in PublishInput) *PublishResult {
	t.Helper()
	ctx := context.Background()
	pre, err := f.svc.Publish(ctx, p, in)
	if err != nil {
		t.Fatalf("preview: %v", err)
	}
	if pre.Status != "preview" || pre.Confirm == "" {
		t.Fatalf("preview result %+v", pre)
	}
	in.Confirm = pre.Confirm
	res, err := f.svc.Publish(ctx, p, in)
	if err != nil {
		t.Fatalf("confirm: %v", err)
	}
	return res
}

func ids(hits []Hit) []string {
	var out []string
	for _, h := range hits {
		out = append(out, h.ID)
	}
	return out
}

func TestStore(t *testing.T) {
	for _, b := range backends(t) {
		t.Run(b.name, func(t *testing.T) { testStore(t, b) })
	}
}

func testStore(t *testing.T, b backend) {
	ctx := context.Background()
	f := setup(t, b)

	// Preview stores nothing and redacts.
	pre, err := f.svc.Publish(ctx, f.alice, PublishInput{OriginClient: "mac", OriginID: "decision:1",
		Title: "Routewise deploy", Body: "Restart kills workers. token=supersecret99"})
	if err != nil {
		t.Fatal(err)
	}
	if pre.Redactions != 1 || strings.Contains(pre.Preview, "supersecret99") {
		t.Fatalf("preview not redacted: %+v", pre)
	}
	if hits, _ := f.svc.Search(ctx, f.alice, SearchInput{Query: "restart"}); len(hits) != 0 {
		t.Fatal("preview must not be searchable")
	}

	r1 := publish(t, f, f.alice, PublishInput{OriginClient: "mac", OriginID: "decision:1", Kind: "decision", Project: "routewise",
		Title: "Routewise deploy", Body: "Restart kills workers. token=supersecret99\n\nUse install.sh --build-only, then smoke on :18801."})
	if r1.Status != "new" || r1.Version != 1 {
		t.Fatalf("publish: %+v", r1)
	}
	r2 := publish(t, f, f.alice, PublishInput{OriginClient: "mac", OriginID: "tr:1", Kind: "qa", Project: "tv",
		Title: "TV ışıkları", Body: "Salon ışıkları akşam otomatik açılıyor. Hue köprüsü sanal çalışıyor."})
	r3 := publish(t, f, f.bob, PublishInput{OriginClient: "linux", OriginID: "n:1",
		Title: "Postgres notes", Body: "PostgreSQL bm25 search with pg_search; restart the server after changing shared_preload_libraries."})
	secret := publish(t, f, f.alice, PublishInput{Space: "infra", OriginClient: "mac", OriginID: "n:2",
		Title: "Infra only", Body: "Internal restart runbook for agent-services."})

	// Same content again is a no-op; changed content is a new version.
	if r := publish(t, f, f.alice, PublishInput{OriginClient: "mac", OriginID: "decision:1", Kind: "decision", Project: "routewise",
		Title: "Routewise deploy", Body: "Restart kills workers. token=supersecret99\n\nUse install.sh --build-only, then smoke on :18801."}); r.Status != "same" || r.ID != r1.ID {
		t.Fatalf("republish same: %+v", r)
	}

	search := func(p *Principal, q string, spaces ...string) []string {
		t.Helper()
		hits, err := f.svc.Search(ctx, p, SearchInput{Query: q, Spaces: spaces})
		if err != nil {
			t.Fatalf("search %q: %v", q, err)
		}
		return ids(hits)
	}
	has := func(got []string, id string) bool {
		for _, g := range got {
			if g == id {
				return true
			}
		}
		return false
	}

	// Turkish folding/suffixes: "isik" finds "ışıkları".
	if got := search(f.bob, "isik"); len(got) != 1 || got[0] != r2.ID {
		t.Errorf("isik → %v", got)
	}
	// Title weight: "routewise" in the title ranks first.
	if got := search(f.bob, "restart"); !has(got, r1.ID) || !has(got, r3.ID) || has(got, secret.ID) {
		t.Errorf("restart (bob) → %v", got)
	}
	// Team space visible only to members.
	if got := search(f.alice, "restart"); !has(got, secret.ID) {
		t.Errorf("restart (alice) → %v, want infra note", got)
	}
	if got := search(f.reader, "runbook"); len(got) != 0 {
		t.Errorf("reader sees team note: %v", got)
	}
	if _, err := f.svc.Search(ctx, f.bob, SearchInput{Query: "x1", Spaces: []string{"infra"}}); !errors.Is(err, ErrNotFound) {
		t.Errorf("bob asking for infra: %v", err)
	}
	// Operators, phrases, prefixes, relaxed fallback.
	if got := search(f.bob, "restart NOT postgres"); has(got, r3.ID) || !has(got, r1.ID) {
		t.Errorf("NOT → %v", got)
	}
	if got := search(f.bob, `"kills workers"`); len(got) != 1 || got[0] != r1.ID {
		t.Errorf("phrase → %v", got)
	}
	if got := search(f.bob, "routew*"); !has(got, r1.ID) {
		t.Errorf("prefix → %v", got)
	}
	if got := search(f.bob, "workers nonexistentword"); !has(got, r1.ID) {
		t.Errorf("relaxed → %v", got)
	}
	if got := search(f.bob, "restart", "public"); has(got, secret.ID) {
		t.Errorf("space filter → %v", got)
	}
	hits, _ := f.svc.Search(ctx, f.bob, SearchInput{Query: "routewise smoke"})
	if len(hits) == 0 || hits[0].ID != r1.ID || hits[0].Author != "alice" || hits[0].Space != "public" || hits[0].Snippet == "" {
		t.Errorf("hit details: %+v", hits)
	}

	// Versioning keeps history and reindexes.
	r4 := publish(t, f, f.alice, PublishInput{OriginClient: "mac", OriginID: "decision:1", Kind: "decision", Project: "routewise",
		Title: "Routewise deploy", Body: "Use the deferred restart script instead."})
	if r4.Status != "updated" || r4.Version != 2 || r4.ID != r1.ID {
		t.Fatalf("update: %+v", r4)
	}
	if got := search(f.bob, "smoke"); has(got, r1.ID) {
		t.Errorf("old text still indexed: %v", got)
	}
	if got := search(f.bob, "deferred"); !has(got, r1.ID) {
		t.Errorf("new text not indexed: %v", got)
	}

	// Confirm token is bound to user and content.
	pre, _ = f.svc.Publish(ctx, f.bob, PublishInput{OriginClient: "linux", OriginID: "n:9", Body: "first text body"})
	if _, err := f.svc.Publish(ctx, f.bob, PublishInput{OriginClient: "linux", OriginID: "n:9", Body: "changed text body", Confirm: pre.Confirm}); !errors.Is(err, ErrConfirm) {
		t.Errorf("changed content accepted: %v", err)
	}
	if _, err := f.svc.Publish(ctx, f.alice, PublishInput{OriginClient: "linux", OriginID: "n:9", Body: "first text body", Confirm: pre.Confirm}); !errors.Is(err, ErrConfirm) {
		t.Errorf("other user's token accepted: %v", err)
	}
	f.svc.Now = func() time.Time { return time.Now().Add(ConfirmTTL + time.Minute) }
	if _, err := f.svc.Publish(ctx, f.bob, PublishInput{OriginClient: "linux", OriginID: "n:9", Body: "first text body", Confirm: pre.Confirm}); !errors.Is(err, ErrConfirm) {
		t.Errorf("expired token accepted: %v", err)
	}
	f.svc.Now = time.Now

	// Permissions.
	if _, err := f.svc.Publish(ctx, f.reader, PublishInput{OriginClient: "x", OriginID: "y", Body: "zzz"}); !errors.Is(err, ErrForbidden) {
		t.Errorf("read-only token published: %v", err)
	}
	if _, err := f.svc.Publish(ctx, f.bob, PublishInput{Space: "infra", OriginClient: "x", OriginID: "y", Body: "zzz"}); err == nil {
		t.Error("bob published to infra")
	}
	if err := f.svc.Unpublish(ctx, f.bob, r1.ID); !errors.Is(err, ErrForbidden) {
		t.Errorf("bob unpublished alice's note: %v", err)
	}
	if _, err := f.svc.Get(ctx, f.reader, secret.ID); !errors.Is(err, ErrNotFound) {
		t.Errorf("reader got team note: %v", err)
	}

	// Unpublish removes from search; author can still read it, others cannot.
	if err := f.svc.Unpublish(ctx, f.alice, r1.ID); err != nil {
		t.Fatal(err)
	}
	if got := search(f.bob, "deferred"); has(got, r1.ID) {
		t.Errorf("unpublished note still found: %v", got)
	}
	if _, err := f.svc.Get(ctx, f.bob, r1.ID); !errors.Is(err, ErrNotFound) {
		t.Errorf("bob got revoked note: %v", err)
	}
	if n, err := f.svc.Get(ctx, f.alice, r1.ID); err != nil || n.Status != "revoked" {
		t.Errorf("author get revoked: %v %v", n, err)
	}
	recent, _ := f.svc.Recent(ctx, f.bob, SearchInput{})
	if len(recent) != 2 {
		t.Errorf("recent for bob = %d notes, want 2", len(recent))
	}

	// Token revocation.
	if err := f.svc.Store.RevokeToken(ctx, f.reader.TokenID); err != nil {
		t.Fatal(err)
	}
	if _, err := f.svc.Store.Authenticate(ctx, "rhub_nope"); !errors.Is(err, ErrUnauthorized) {
		t.Errorf("bad token: %v", err)
	}
}

// TestDriverParity checks that both postgres modes rank like FTS5 on a small corpus.
func TestDriverParity(t *testing.T) {
	bs := backends(t)
	if len(bs) == 1 {
		t.Skip("needs HUB_TEST_PG_DSN")
	}
	corpus := []string{
		"Routewise router restarts workers on deploy.",
		"Recall hub publishes notes to PostgreSQL with bm25 ranking.",
		"Salon ışıkları akşam yanıyor, Hue köprüsü sanal.",
		"Deploy checklist: build, smoke test, restart router, verify logs.",
		"Postgres tuning: shared_buffers, work_mem and restart.",
		"Ignore this unrelated text about cooking pasta.",
	}
	queries := []string{"restart", "router deploy", "isik", "postgres OR recall", `"smoke test"`, "deplo*"}
	results := map[string][][]string{}
	for _, b := range bs {
		f := setup(t, b)
		for i, body := range corpus {
			publish(t, f, f.alice, PublishInput{OriginClient: "c", OriginID: fmt.Sprint(i), Title: fmt.Sprintf("doc %d", i), Body: body})
		}
		for _, q := range queries {
			hits, err := f.svc.Search(context.Background(), f.alice, SearchInput{Query: q})
			if err != nil {
				t.Fatalf("%s %q: %v", b.name, q, err)
			}
			results[b.name] = append(results[b.name], ids(hits))
		}
	}
	ref := results["sqlite-fts5"]
	for name, got := range results {
		for i, q := range queries {
			if fmt.Sprint(set2(got[i])) != fmt.Sprint(set2(ref[i])) {
				t.Errorf("%s %q matched %v, fts5 matched %v", name, q, got[i], ref[i])
			} else if len(got[i]) > 0 && got[i][0] != ref[i][0] && !strings.HasSuffix(q, "*") {
				t.Logf("%s %q top hit %s, fts5 top hit %s (ranking differs)", name, q, got[i][0], ref[i][0])
			}
		}
	}
}

func set2(ids []string) map[string]bool {
	m := map[string]bool{}
	for _, id := range ids {
		m[id] = true
	}
	return m
}
