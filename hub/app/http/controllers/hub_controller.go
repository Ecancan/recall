package controllers

import (
	"errors"
	"strconv"
	"strings"

	"github.com/goravel/framework/contracts/http"

	"github.com/Ecancan/recall/hub/app/facades"
	"github.com/Ecancan/recall/hub/app/http/middleware"
	"github.com/Ecancan/recall/hub/app/hub"
	"github.com/Ecancan/recall/hub/app/services"
)

// HubController serves the REST API under /api/v1.
type HubController struct{}

func NewHubController() *HubController { return &HubController{} }

// Fail maps core errors to HTTP status codes.
func Fail(ctx http.Context, err error) http.Response {
	code := http.StatusInternalServerError
	switch {
	case errors.Is(err, hub.ErrInvalid), errors.Is(err, hub.ErrEmptyQuery):
		code = http.StatusBadRequest
	case errors.Is(err, hub.ErrUnauthorized):
		code = http.StatusUnauthorized
	case errors.Is(err, hub.ErrForbidden):
		code = http.StatusForbidden
	case errors.Is(err, hub.ErrNotFound):
		code = http.StatusNotFound
	case errors.Is(err, hub.ErrConfirm):
		code = http.StatusConflict
	}
	msg := err.Error()
	if code == http.StatusInternalServerError {
		facades.Log().Error("recall-hub: " + msg)
		msg = "internal error"
	}
	return ctx.Response().Json(code, http.Json{"error": msg})
}

func svc(ctx http.Context) (*hub.Service, *hub.Principal, http.Response) {
	s, err := services.Hub()
	if err != nil {
		return nil, nil, Fail(ctx, err)
	}
	return s, middleware.Principal(ctx), nil
}

func list(s string) []string {
	var out []string
	for _, p := range strings.Split(s, ",") {
		if p = strings.TrimSpace(p); p != "" {
			out = append(out, p)
		}
	}
	return out
}

func searchInput(ctx http.Context) hub.SearchInput {
	limit, _ := strconv.Atoi(ctx.Request().Query("limit", "10"))
	return hub.SearchInput{
		Query:   ctx.Request().Query("q"),
		Spaces:  list(ctx.Request().Query("space")),
		Project: ctx.Request().Query("project"),
		Kinds:   list(ctx.Request().Query("kind")),
		Author:  ctx.Request().Query("author"),
		Limit:   limit,
	}
}

// Health GET /health (no auth).
func (r *HubController) Health(ctx http.Context) http.Response {
	s, err := services.Hub()
	if err != nil {
		return ctx.Response().Json(http.StatusServiceUnavailable, http.Json{"ok": false})
	}
	if err := s.Store.DB().PingContext(ctx); err != nil {
		return ctx.Response().Json(http.StatusServiceUnavailable, http.Json{"ok": false})
	}
	return ctx.Response().Success().Json(http.Json{"ok": true, "driver": s.Store.Driver(), "search_mode": s.Store.SearchMode(ctx)})
}

// Me GET /api/v1/me
func (r *HubController) Me(ctx http.Context) http.Response {
	s, p, fail := svc(ctx)
	if fail != nil {
		return fail
	}
	spaces, err := s.Spaces(ctx, p)
	if err != nil {
		return Fail(ctx, err)
	}
	var scopes []string
	for k := range p.Scopes {
		scopes = append(scopes, k)
	}
	return ctx.Response().Success().Json(http.Json{"user": p.User, "scopes": scopes, "spaces": spaces})
}

// Publish POST /api/v1/notes. Without "confirm" it returns a preview and a
// confirm token (200); with a valid token it stores the note (201).
func (r *HubController) Publish(ctx http.Context) http.Response {
	s, p, fail := svc(ctx)
	if fail != nil {
		return fail
	}
	var in hub.PublishInput
	if err := ctx.Request().Bind(&in); err != nil {
		return Fail(ctx, errors.Join(hub.ErrInvalid, err))
	}
	res, err := s.Publish(ctx, p, in)
	if err != nil {
		return Fail(ctx, err)
	}
	code := http.StatusOK
	if res.Status == "new" || res.Status == "updated" {
		code = http.StatusCreated
	}
	return ctx.Response().Json(code, res)
}

// Unpublish DELETE /api/v1/notes/{id}
func (r *HubController) Unpublish(ctx http.Context) http.Response {
	s, p, fail := svc(ctx)
	if fail != nil {
		return fail
	}
	if err := s.Unpublish(ctx, p, ctx.Request().Route("id")); err != nil {
		return Fail(ctx, err)
	}
	return ctx.Response().Success().Json(http.Json{"id": ctx.Request().Route("id"), "status": "revoked"})
}

// Show GET /api/v1/notes/{id}
func (r *HubController) Show(ctx http.Context) http.Response {
	s, p, fail := svc(ctx)
	if fail != nil {
		return fail
	}
	n, err := s.Get(ctx, p, ctx.Request().Route("id"))
	if err != nil {
		return Fail(ctx, err)
	}
	return ctx.Response().Success().Json(n)
}

// Search GET /api/v1/search?q=&space=a,b&project=&kind=&author=&limit=
func (r *HubController) Search(ctx http.Context) http.Response {
	s, p, fail := svc(ctx)
	if fail != nil {
		return fail
	}
	hits, err := s.Search(ctx, p, searchInput(ctx))
	if err != nil {
		return Fail(ctx, err)
	}
	if hits == nil {
		hits = []hub.Hit{}
	}
	return ctx.Response().Success().Json(http.Json{"hits": hits})
}

// Recent GET /api/v1/recent?space=&project=&kind=&author=&limit=
func (r *HubController) Recent(ctx http.Context) http.Response {
	s, p, fail := svc(ctx)
	if fail != nil {
		return fail
	}
	notes, err := s.Recent(ctx, p, searchInput(ctx))
	if err != nil {
		return Fail(ctx, err)
	}
	if notes == nil {
		notes = []hub.Note{}
	}
	return ctx.Response().Success().Json(http.Json{"notes": notes})
}

// Spaces GET /api/v1/spaces
func (r *HubController) Spaces(ctx http.Context) http.Response {
	s, p, fail := svc(ctx)
	if fail != nil {
		return fail
	}
	spaces, err := s.Spaces(ctx, p)
	if err != nil {
		return Fail(ctx, err)
	}
	return ctx.Response().Success().Json(http.Json{"spaces": spaces})
}
