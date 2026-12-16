package bootstrap

import (
	"github.com/goravel/framework/contracts/console"

	"github.com/Ecancan/recall/hub/app/console/commands"
)

func Commands() []console.Command { return commands.All() }
