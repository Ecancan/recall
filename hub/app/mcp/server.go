// Package mcp exposes the hub as an MCP server (Streamable HTTP, stateless,
// bearer-token auth with the same rhub_ tokens as the REST API).
package mcp

import (
	"context"
	"net/http"
	"time"

	"github.com/modelcontextprotocol/go-sdk/auth"
	sdk "github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/Ecancan/recall/hub/app/hub"
	"github.com/Ecancan/recall/hub/app/services"
)

const Version = "0.1.0"

type principalKey struct{}

func verify(ctx context.Context, token string, _ *http.Request) (*auth.TokenInfo, error) {
	s, err := services.Hub()
	if err != nil {
		return nil, err
	}
	p, err := s.Store.Authenticate(ctx, token)
	if err != nil {
		return nil, auth.ErrInvalidToken
	}
	var scopes []string
	for k := range p.Scopes {
		scopes = append(scopes, k)
	}
	// Hub tokens don't expire, but go-sdk requires an expiry. Every request is
	// verified again (revocation applies immediately), so a short window is fine.
	return &auth.TokenInfo{Scopes: scopes, UserID: p.User.Name, Expiration: time.Now().Add(time.Hour),
		Extra: map[string]any{"principal": p}}, nil
}

func caller(req *sdk.CallToolRequest) (*hub.Service, *hub.Principal, error) {
	s, err := services.Hub()
	if err != nil {
		return nil, nil, err
	}
	if req.Extra == nil || req.Extra.TokenInfo == nil {
		return nil, nil, hub.ErrUnauthorized
	}
	p, _ := req.Extra.TokenInfo.Extra["principal"].(*hub.Principal)
	if p == nil {
		return nil, nil, hub.ErrUnauthorized
	}
	return s, p, nil
}

type SearchArgs struct {
	Query   string   `json:"query" jsonschema:"FTS5-style query: words (all must match, relaxed to any if nothing matches), \"phrase\", prefix*, AND/OR/NOT, parentheses"`
	Spaces  []string `json:"spaces,omitempty" jsonschema:"limit to these spaces (default: every space you can read)"`
	Project string   `json:"project,omitempty"`
	Kinds   []string `json:"kinds,omitempty" jsonschema:"e.g. decision, change, qa, note"`
	Author  string   `json:"author,omitempty"`
	Limit   int      `json:"limit,omitempty" jsonschema:"max hits, default 10, max 50"`
}

type IDArgs struct {
	ID string `json:"id" jsonschema:"hub note id (hub:...)"`
}

type RecentArgs struct {
	Spaces  []string `json:"spaces,omitempty"`
	Project string   `json:"project,omitempty"`
	Limit   int      `json:"limit,omitempty"`
}

type HitsOut struct {
	Hits []hub.Hit `json:"hits"`
}

type NotesOut struct {
	Notes []hub.Note `json:"notes"`
}

type SpacesOut struct {
	Spaces []hub.Space `json:"spaces"`
}

type StatusOut struct {
	ID     string `json:"id"`
	Status string `json:"status"`
}

// NewServer builds the MCP server with the hub tools.
func NewServer() *sdk.Server {
	s := sdk.NewServer(&sdk.Implementation{Name: "recall-hub", Version: Version}, &sdk.ServerOptions{
		Instructions: "Shared Recall knowledge hub. hub_search finds notes other people published; " +
			"hub_publish shares a note in two steps: call it without confirm to get a redacted preview, " +
			"show the preview to the user, and only after the user agrees call it again with the confirm token.",
	})
	sdk.AddTool(s, &sdk.Tool{Name: "hub_search", Description: "Search notes shared on the Recall hub (BM25 ranked, TR/EN aware)."},
		func(ctx context.Context, req *sdk.CallToolRequest, a SearchArgs) (*sdk.CallToolResult, HitsOut, error) {
			svc, p, err := caller(req)
			if err != nil {
				return nil, HitsOut{}, err
			}
			hits, err := svc.Search(ctx, p, hub.SearchInput{Query: a.Query, Spaces: a.Spaces, Project: a.Project, Kinds: a.Kinds, Author: a.Author, Limit: a.Limit})
			if hits == nil {
				hits = []hub.Hit{}
			}
			return nil, HitsOut{Hits: hits}, err
		})
	sdk.AddTool(s, &sdk.Tool{Name: "hub_get", Description: "Fetch one shared note by id (full text)."},
		func(ctx context.Context, req *sdk.CallToolRequest, a IDArgs) (*sdk.CallToolResult, *hub.Note, error) {
			svc, p, err := caller(req)
			if err != nil {
				return nil, nil, err
			}
			n, err := svc.Get(ctx, p, a.ID)
			return nil, n, err
		})
	sdk.AddTool(s, &sdk.Tool{Name: "hub_recent", Description: "List the most recently shared notes, newest first."},
		func(ctx context.Context, req *sdk.CallToolRequest, a RecentArgs) (*sdk.CallToolResult, NotesOut, error) {
			svc, p, err := caller(req)
			if err != nil {
				return nil, NotesOut{}, err
			}
			notes, err := svc.Recent(ctx, p, hub.SearchInput{Spaces: a.Spaces, Project: a.Project, Limit: a.Limit})
			if notes == nil {
				notes = []hub.Note{}
			}
			return nil, NotesOut{Notes: notes}, err
		})
	sdk.AddTool(s, &sdk.Tool{Name: "hub_spaces", Description: "List the spaces you can read and your role in each."},
		func(ctx context.Context, req *sdk.CallToolRequest, _ struct{}) (*sdk.CallToolResult, SpacesOut, error) {
			svc, p, err := caller(req)
			if err != nil {
				return nil, SpacesOut{}, err
			}
			sp, err := svc.Spaces(ctx, p)
			return nil, SpacesOut{Spaces: sp}, err
		})
	sdk.AddTool(s, &sdk.Tool{Name: "hub_publish", Description: "Share a note on the hub. Step 1 (no confirm): returns the redacted " +
		"preview and a confirm token; nothing is stored. Step 2: only after the user approved the preview, call again with the same " +
		"fields plus confirm. Republishing the same origin_id creates a new version."},
		func(ctx context.Context, req *sdk.CallToolRequest, a hub.PublishInput) (*sdk.CallToolResult, *hub.PublishResult, error) {
			svc, p, err := caller(req)
			if err != nil {
				return nil, nil, err
			}
			res, err := svc.Publish(ctx, p, a)
			return nil, res, err
		})
	sdk.AddTool(s, &sdk.Tool{Name: "hub_unpublish", Description: "Withdraw a note you published (or any note in a space you own)."},
		func(ctx context.Context, req *sdk.CallToolRequest, a IDArgs) (*sdk.CallToolResult, StatusOut, error) {
			svc, p, err := caller(req)
			if err != nil {
				return nil, StatusOut{}, err
			}
			if err := svc.Unpublish(ctx, p, a.ID); err != nil {
				return nil, StatusOut{}, err
			}
			return nil, StatusOut{ID: a.ID, Status: "revoked"}, nil
		})
	return s
}

// Handler is the /mcp endpoint: bearer auth in front of a stateless
// Streamable HTTP transport (plain JSON responses, no long-lived SSE).
func Handler() http.Handler {
	server := NewServer()
	h := sdk.NewStreamableHTTPHandler(func(*http.Request) *sdk.Server { return server },
		&sdk.StreamableHTTPOptions{Stateless: true, JSONResponse: true})
	return auth.RequireBearerToken(verify, nil)(h)
}
