package hub

import (
	"context"
	"crypto/hmac"
	"crypto/sha1"
	"crypto/sha256"
	"encoding/base64"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"time"
	"unicode/utf8"
)

// Limits for one published note.
const (
	MaxBodyBytes  = 64 << 10
	MaxTitleRunes = 120
	ConfirmTTL    = 10 * time.Minute
)

// Service holds the publish/search rules; HTTP, MCP and artisan all call it.
type Service struct {
	Store  *Store
	Secret []byte // signs confirm tokens; must be stable across restarts
	Now    func() time.Time
}

func NewService(st *Store, secret []byte) (*Service, error) {
	if len(secret) < 16 {
		return nil, errors.New("hub secret must be at least 16 bytes (set HUB_SECRET or APP_KEY)")
	}
	return &Service{Store: st, Secret: secret, Now: time.Now}, nil
}

type PublishInput struct {
	Space        string   `json:"space,omitempty" jsonschema:"target space, default public"`
	OriginClient string   `json:"origin_client" jsonschema:"stable id of the publishing client, e.g. recall@macbook"`
	OriginID     string   `json:"origin_id" jsonschema:"id of the note on the client (local Recall doc id); same id = new version"`
	Title        string   `json:"title,omitempty"`
	Body         string   `json:"body" jsonschema:"note text (markdown); secrets are redacted before storing"`
	Kind         string   `json:"kind,omitempty" jsonschema:"decision, change, qa, note, ..."`
	Project      string   `json:"project,omitempty"`
	Tags         []string `json:"tags,omitempty"`
	// Confirm is the token from a previous dry run. Without it Publish only
	// returns a preview; nothing is stored.
	Confirm string `json:"confirm,omitempty" jsonschema:"token from the preview step; only send after the user approved the preview"`
}

type PublishResult struct {
	ID         string   `json:"id"`
	Status     string   `json:"status"` // preview | new | updated | same
	Version    int      `json:"version,omitempty"`
	Space      string   `json:"space"`
	Title      string   `json:"title"`
	Preview    string   `json:"preview,omitempty"`
	Redactions int      `json:"redactions"`
	Chunks     int      `json:"chunks"`
	Confirm    string   `json:"confirm,omitempty"`
	ExpiresAt  int64    `json:"expires_at,omitempty"`
	Tags       []string `json:"tags,omitempty"`
}

// prepared is a normalized, redacted publish request.
type prepared struct {
	space      Space
	note       Note
	chunks     []IndexedChunk
	redactions int
}

func (s *Service) prepare(ctx context.Context, p *Principal, in PublishInput) (*prepared, error) {
	if !p.Can(ScopePublish) {
		return nil, fmt.Errorf("%w: token lacks the publish scope", ErrForbidden)
	}
	if in.Space == "" {
		in.Space = "public"
	}
	sp, err := s.writableSpace(ctx, p, in.Space)
	if err != nil {
		return nil, err
	}
	in.OriginClient = strings.TrimSpace(in.OriginClient)
	in.OriginID = strings.TrimSpace(in.OriginID)
	if in.OriginClient == "" || in.OriginID == "" {
		return nil, fmt.Errorf("%w: origin_client and origin_id are required", ErrInvalid)
	}
	if len(in.Body) > MaxBodyBytes {
		return nil, fmt.Errorf("%w: body is %d bytes, limit %d", ErrInvalid, len(in.Body), MaxBodyBytes)
	}
	body, n1 := Redact(strings.TrimSpace(in.Body))
	if body == "" {
		return nil, fmt.Errorf("%w: body is empty", ErrInvalid)
	}
	title := strings.TrimSpace(in.Title)
	if title == "" {
		title = TitleOf(body)
	}
	title, n2 := Redact(title)
	if utf8.RuneCountInString(title) > MaxTitleRunes {
		title = string([]rune(title)[:MaxTitleRunes])
	}
	kind := strings.TrimSpace(in.Kind)
	if kind == "" {
		kind = "note"
	}
	var tags []string
	for _, t := range in.Tags {
		if t = strings.TrimSpace(strings.ReplaceAll(t, ",", " ")); t != "" {
			tags = append(tags, t)
		}
	}
	project, n3 := Redact(strings.TrimSpace(in.Project))
	lang := Detect(body)
	h := sha1.Sum([]byte(body))
	n := Note{
		ID: noteID(sp.ID, p.User.ID, in.OriginClient, in.OriginID), Space: sp.Name, SpaceID: sp.ID,
		Author: p.User.Name, AuthorID: p.User.ID, OriginClient: in.OriginClient, OriginID: in.OriginID,
		Title: title, Body: body, Kind: kind, Project: project, Tags: tags, Lang: lang,
		Hash: hex.EncodeToString(h[:]), Redactions: n1 + n2 + n3,
	}
	projForTerms := project
	if projForTerms == "" {
		projForTerms = "None" // local Recall tokenizes a missing project the same way
	}
	tterms := strings.Join(Tokenize(title+" "+projForTerms+" "+strings.Join(tags, ","), lang), " ")
	var chunks []IndexedChunk
	for _, c := range SplitChunks(body) {
		chunks = append(chunks, IndexedChunk{Chunk: c, TitleTerms: tterms,
			BodyTerms: strings.Join(Tokenize(c.Head+" "+c.Text, lang), " ")})
	}
	if len(chunks) == 0 {
		return nil, fmt.Errorf("%w: body has no indexable text", ErrInvalid)
	}
	return &prepared{space: sp, note: n, chunks: chunks, redactions: n.Redactions}, nil
}

// noteID is stable per (space, author, origin) so republishing versions the
// same note instead of creating a copy.
func noteID(space, author int64, client, origin string) string {
	h := sha256.Sum256([]byte(fmt.Sprintf("%d\x00%d\x00%s\x00%s", space, author, client, origin)))
	return "hub:" + hex.EncodeToString(h[:8])
}

// Publish previews (no Confirm) or stores (valid Confirm) a note.
func (s *Service) Publish(ctx context.Context, p *Principal, in PublishInput) (*PublishResult, error) {
	pr, err := s.prepare(ctx, p, in)
	if err != nil {
		return nil, err
	}
	n := pr.note
	res := &PublishResult{ID: n.ID, Space: n.Space, Title: n.Title, Redactions: pr.redactions, Chunks: len(pr.chunks), Tags: n.Tags}
	digest := contentDigest(&n)
	if in.Confirm == "" {
		exp := s.Now().Add(ConfirmTTL).Unix()
		res.Status, res.Preview, res.ExpiresAt = "preview", n.Body, exp
		res.Confirm = s.signConfirm(confirmClaims{User: p.User.ID, Note: n.ID, Digest: digest, Exp: exp})
		return res, nil
	}
	if err := s.checkConfirm(in.Confirm, p.User.ID, n.ID, digest); err != nil {
		return nil, err
	}
	status, err := s.Store.PutNote(ctx, &n, pr.chunks)
	if err != nil {
		return nil, err
	}
	res.Status, res.Version = status, n.Version
	return res, nil
}

func contentDigest(n *Note) string {
	h := sha256.New()
	for _, part := range []string{n.Space, n.Title, n.Body, n.Kind, n.Project, strings.Join(n.Tags, ",")} {
		h.Write([]byte(part))
		h.Write([]byte{0})
	}
	return hex.EncodeToString(h.Sum(nil))
}

type confirmClaims struct {
	User   int64  `json:"u"`
	Note   string `json:"n"`
	Digest string `json:"d"`
	Exp    int64  `json:"e"`
}

func (s *Service) mac(b []byte) []byte {
	m := hmac.New(sha256.New, s.Secret)
	m.Write(b)
	return m.Sum(nil)
}

func (s *Service) signConfirm(c confirmClaims) string {
	b, _ := json.Marshal(c)
	enc := base64.RawURLEncoding
	return enc.EncodeToString(b) + "." + enc.EncodeToString(s.mac(b))
}

var ErrConfirm = errors.New("confirm token invalid, expired, or content changed since the preview; run the preview again")

func (s *Service) checkConfirm(tok string, user int64, note, digest string) error {
	enc := base64.RawURLEncoding
	body, sig, ok := strings.Cut(tok, ".")
	if !ok {
		return ErrConfirm
	}
	b, err1 := enc.DecodeString(body)
	mac, err2 := enc.DecodeString(sig)
	if err1 != nil || err2 != nil || !hmac.Equal(mac, s.mac(b)) {
		return ErrConfirm
	}
	var c confirmClaims
	if json.Unmarshal(b, &c) != nil || c.User != user || c.Note != note || c.Digest != digest || s.Now().Unix() > c.Exp {
		return ErrConfirm
	}
	return nil
}

// Unpublish: the author, a space owner, or an admin can revoke a note.
func (s *Service) Unpublish(ctx context.Context, p *Principal, id string) error {
	if !p.Can(ScopePublish) {
		return fmt.Errorf("%w: token lacks the publish scope", ErrForbidden)
	}
	n, err := s.Store.GetNote(ctx, id)
	if err != nil {
		return err
	}
	if n.AuthorID != p.User.ID && !p.User.Admin {
		role, err := s.role(ctx, p, n.SpaceID)
		if err != nil {
			return err
		}
		if role != RoleOwner {
			return fmt.Errorf("%w: only the author or a space owner can unpublish", ErrForbidden)
		}
	}
	return s.Store.Unpublish(ctx, id, p.User.ID)
}

func (s *Service) role(ctx context.Context, p *Principal, spaceID int64) (string, error) {
	spaces, err := s.Store.Spaces(ctx, p.User)
	if err != nil {
		return "", err
	}
	for _, sp := range spaces {
		if sp.ID == spaceID {
			return sp.Role, nil
		}
	}
	return "", nil
}

func (s *Service) writableSpace(ctx context.Context, p *Principal, name string) (Space, error) {
	spaces, err := s.Store.Spaces(ctx, p.User)
	if err != nil {
		return Space{}, err
	}
	for _, sp := range spaces {
		if sp.Name == name {
			if sp.Role == RoleWriter || sp.Role == RoleOwner {
				return sp, nil
			}
			return Space{}, fmt.Errorf("%w: no write access to space %q", ErrForbidden, name)
		}
	}
	return Space{}, fmt.Errorf("%w: space %q", ErrNotFound, name)
}

// readable resolves requested space names to IDs the caller may read; empty
// request means every readable space.
func (s *Service) readable(ctx context.Context, p *Principal, names []string) ([]int64, error) {
	if !p.Can(ScopeRead) && !p.Can(ScopePublish) {
		return nil, fmt.Errorf("%w: token lacks the read scope", ErrForbidden)
	}
	spaces, err := s.Store.Spaces(ctx, p.User)
	if err != nil {
		return nil, err
	}
	want := map[string]bool{}
	for _, n := range names {
		if n = strings.TrimSpace(n); n != "" {
			want[n] = true
		}
	}
	var ids []int64
	for _, sp := range spaces {
		if len(want) == 0 || want[sp.Name] {
			ids = append(ids, sp.ID)
			delete(want, sp.Name)
		}
	}
	for n := range want {
		return nil, fmt.Errorf("%w: space %q", ErrNotFound, n)
	}
	return ids, nil
}

type SearchInput struct {
	Query   string   `json:"query"`
	Spaces  []string `json:"spaces"`
	Project string   `json:"project"`
	Kinds   []string `json:"kinds"`
	Author  string   `json:"author"`
	Limit   int      `json:"limit"`
}

func (s *Service) Search(ctx context.Context, p *Principal, in SearchInput) ([]Hit, error) {
	ids, err := s.readable(ctx, p, in.Spaces)
	if err != nil {
		return nil, err
	}
	q, err := ParseQuery(in.Query)
	if err != nil {
		return nil, fmt.Errorf("%w: %v", ErrInvalid, err)
	}
	return s.Store.Search(ctx, q, SearchOpts{SpaceIDs: ids, Project: in.Project, Kinds: in.Kinds, Author: in.Author, Limit: in.Limit})
}

func (s *Service) Recent(ctx context.Context, p *Principal, in SearchInput) ([]Note, error) {
	ids, err := s.readable(ctx, p, in.Spaces)
	if err != nil {
		return nil, err
	}
	return s.Store.Recent(ctx, SearchOpts{SpaceIDs: ids, Project: in.Project, Kinds: in.Kinds, Author: in.Author, Limit: in.Limit})
}

// Get returns an active note the caller can read. Revoked notes are visible
// only to their author.
func (s *Service) Get(ctx context.Context, p *Principal, id string) (*Note, error) {
	ids, err := s.readable(ctx, p, nil)
	if err != nil {
		return nil, err
	}
	n, err := s.Store.GetNote(ctx, id)
	if err != nil {
		return nil, err
	}
	ok := false
	for _, sid := range ids {
		ok = ok || sid == n.SpaceID
	}
	if !ok || (n.Status != "active" && n.AuthorID != p.User.ID) {
		return nil, ErrNotFound // don't reveal notes in spaces the caller can't read
	}
	return n, nil
}

func (s *Service) Spaces(ctx context.Context, p *Principal) ([]Space, error) {
	return s.Store.Spaces(ctx, p.User)
}
