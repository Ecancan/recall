package hub

import "errors"

var (
	ErrNotFound     = errors.New("not found")
	ErrForbidden    = errors.New("forbidden")
	ErrUnauthorized = errors.New("unauthorized")
	ErrInvalid      = errors.New("invalid input")
)

// Scopes a token can carry.
const (
	ScopeRead    = "read"
	ScopePublish = "publish"
	ScopeAdmin   = "admin"
)

// Space roles. Readers can search; writers can publish; owners can also
// unpublish other people's notes in the space.
const (
	RoleReader = "reader"
	RoleWriter = "writer"
	RoleOwner  = "owner"
)

// Space visibility: public spaces are readable by every authenticated user,
// team spaces only by members.
const (
	VisPublic = "public"
	VisTeam   = "team"
)

type User struct {
	ID    int64  `json:"id"`
	Name  string `json:"name"`
	Admin bool   `json:"admin"`
}

type Space struct {
	ID         int64  `json:"id"`
	Name       string `json:"name"`
	Visibility string `json:"visibility"`
	Role       string `json:"role,omitempty"` // caller's role, empty if not a member
}

// Principal is an authenticated token holder.
type Principal struct {
	User    User
	TokenID int64
	Scopes  map[string]bool
}

func (p *Principal) Can(scope string) bool {
	return p != nil && (p.Scopes[scope] || p.Scopes[ScopeAdmin])
}

type Note struct {
	ID           string   `json:"id"`
	Space        string   `json:"space"`
	SpaceID      int64    `json:"-"`
	Author       string   `json:"author"`
	AuthorID     int64    `json:"-"`
	OriginClient string   `json:"origin_client,omitempty"`
	OriginID     string   `json:"origin_id,omitempty"`
	Title        string   `json:"title"`
	Body         string   `json:"body,omitempty"`
	Kind         string   `json:"kind"`
	Project      string   `json:"project,omitempty"`
	Tags         []string `json:"tags,omitempty"`
	Lang         string   `json:"lang"`
	Hash         string   `json:"hash"`
	Version      int      `json:"version"`
	Status       string   `json:"status"`
	Redactions   int      `json:"redactions"`
	Created      float64  `json:"created"`
	Updated      float64  `json:"updated"`
}

type Hit struct {
	ID      string  `json:"id"`
	Title   string  `json:"title"`
	Head    string  `json:"head,omitempty"`
	Snippet string  `json:"snippet"`
	Kind    string  `json:"kind"`
	Project string  `json:"project,omitempty"`
	Space   string  `json:"space"`
	Author  string  `json:"author"`
	Version int     `json:"version"`
	Updated float64 `json:"updated"`
	Score   float64 `json:"score"`
}

type SearchOpts struct {
	SpaceIDs []int64 // already filtered to what the caller may read
	Project  string
	Kinds    []string
	Author   string
	Limit    int
}
