package main

import (
	"github.com/Ecancan/recall/hub/bootstrap"
)

func main() {
	app := bootstrap.Boot()

	app.Start()
}
