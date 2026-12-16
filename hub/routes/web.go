package routes

import (
	contractshttp "github.com/goravel/framework/contracts/http"
	"github.com/goravel/framework/contracts/route"

	"github.com/Ecancan/recall/hub/app/facades"
	"github.com/Ecancan/recall/hub/app/http/controllers"
	"github.com/Ecancan/recall/hub/app/http/middleware"
	"github.com/Ecancan/recall/hub/app/mcp"
)

func Web() {
	c := controllers.NewHubController()
	facades.Route().Get("/health", c.Health)

	facades.Route().Prefix("/api/v1").Middleware(middleware.TokenAuth{}).Group(func(r route.Router) {
		r.Get("/me", c.Me)
		r.Get("/spaces", c.Spaces)
		r.Get("/search", c.Search)
		r.Get("/recent", c.Recent)
		r.Post("/notes", c.Publish)
		r.Get("/notes/{id}", c.Show)
		r.Delete("/notes/{id}", c.Unpublish)
	})

	// MCP does its own bearer auth (go-sdk) so it can answer with MCP-style errors.
	h := mcp.Handler()
	facades.Route().Any("/mcp", func(ctx contractshttp.Context) contractshttp.Response {
		h.ServeHTTP(ctx.Response().Writer(), ctx.Request().Origin())
		return nil
	})
}
