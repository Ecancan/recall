package bootstrap

import (
	"github.com/goravel/framework/cache"
	"github.com/goravel/framework/contracts/foundation"
	"github.com/goravel/framework/http"
	"github.com/goravel/framework/log"
	"github.com/goravel/framework/route"
	"github.com/goravel/gin"
)

// The hub uses its own storage layer (app/hub), so no ORM/database providers.
func Providers() []foundation.ServiceProvider {
	return []foundation.ServiceProvider{
		&log.ServiceProvider{},
		&cache.ServiceProvider{},
		&http.ServiceProvider{},
		&route.ServiceProvider{},
		&gin.ServiceProvider{},
	}
}
