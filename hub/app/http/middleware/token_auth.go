package middleware

import (
	"strings"

	"github.com/goravel/framework/contracts/http"

	"github.com/Ecancan/recall/hub/app/hub"
	"github.com/Ecancan/recall/hub/app/services"
)

type principalKey struct{}

// TokenAuth requires "Authorization: Bearer rhub_..." and stores the principal.
type TokenAuth struct{}

func (TokenAuth) Signature() string { return "hub.token_auth" }

func (TokenAuth) Handle(ctx http.Context) {
	svc, err := services.Hub()
	if err != nil {
		ctx.Request().AbortWithStatusJson(http.StatusServiceUnavailable, http.Json{"error": "hub unavailable"})
		return
	}
	tok, ok := strings.CutPrefix(ctx.Request().Header("Authorization"), "Bearer ")
	p, err := svc.Store.Authenticate(ctx, strings.TrimSpace(tok))
	if !ok || err != nil {
		ctx.Response().Header("WWW-Authenticate", `Bearer realm="recall-hub"`)
		ctx.Request().AbortWithStatusJson(http.StatusUnauthorized, http.Json{"error": "missing or invalid bearer token"})
		return
	}
	ctx.WithValue(principalKey{}, p)
	ctx.Request().Next()
}

// Principal returns the authenticated caller set by TokenAuth.
func Principal(ctx http.Context) *hub.Principal {
	p, _ := ctx.Value(principalKey{}).(*hub.Principal)
	return p
}
