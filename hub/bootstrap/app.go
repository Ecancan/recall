package bootstrap

import (
	contractsfoundation "github.com/goravel/framework/contracts/foundation"
	"github.com/goravel/framework/foundation"

	"github.com/Ecancan/recall/hub/config"
	"github.com/Ecancan/recall/hub/routes"
)

func Boot() contractsfoundation.Application {
	return foundation.Setup().
		WithRouting(routes.Web).
		WithCommands(Commands).
		WithProviders(Providers).
		WithConfig(config.Boot).
		Create()
}
