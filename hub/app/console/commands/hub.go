// Package commands holds the artisan commands that administer the hub:
//
//	./artisan hub:migrate
//	./artisan hub:space infra --visibility=team
//	./artisan hub:user alice --member=public:writer --member=infra:owner
//	./artisan hub:member infra bob --role=reader
//	./artisan hub:token alice --scopes=read,publish --name=macbook
//	./artisan hub:token-revoke 3
package commands

import (
	"context"
	"fmt"
	"strconv"
	"strings"

	"github.com/goravel/framework/contracts/console"
	"github.com/goravel/framework/contracts/console/command"

	"github.com/Ecancan/recall/hub/app/hub"
	"github.com/Ecancan/recall/hub/app/services"
)

func store() (*hub.Store, error) {
	s, err := services.Hub()
	if err != nil {
		return nil, err
	}
	return s.Store, nil
}

func arg(ctx console.Context, i int, what string) (string, error) {
	v := strings.TrimSpace(ctx.Argument(i))
	if v == "" {
		return "", fmt.Errorf("missing argument: %s", what)
	}
	return v, nil
}

// ---- hub:migrate ----

type Migrate struct{}

func (*Migrate) Signature() string   { return "hub:migrate" }
func (*Migrate) Description() string { return "Create or upgrade the hub schema and search index" }
func (*Migrate) Extend() command.Extend {
	return command.Extend{Category: "hub"}
}
func (*Migrate) Handle(ctx console.Context) error {
	st, err := store()
	if err != nil {
		return err
	}
	if err := services.Migrate(context.Background(), st); err != nil {
		return err
	}
	ctx.Info(fmt.Sprintf("migrated: driver=%s search=%s", st.Driver(), st.SearchMode(context.Background())))
	return nil
}

// ---- hub:space ----

type Space struct{}

func (*Space) Signature() string { return "hub:space" }
func (*Space) Description() string {
	return "Create a space: hub:space <name> [--visibility=public|team]"
}
func (*Space) Extend() command.Extend {
	return command.Extend{Category: "hub", ArgsUsage: "<name>", Flags: []command.Flag{
		&command.StringFlag{Name: "visibility", Value: hub.VisTeam, Usage: "public (every user can read) or team (members only)"},
	}}
}
func (*Space) Handle(ctx console.Context) error {
	st, err := store()
	if err != nil {
		return err
	}
	name, err := arg(ctx, 0, "space name")
	if err != nil {
		return err
	}
	sp, err := st.CreateSpace(context.Background(), name, ctx.Option("visibility"))
	if err != nil {
		return err
	}
	ctx.Info(fmt.Sprintf("space %s (%s) id=%d", sp.Name, sp.Visibility, sp.ID))
	return nil
}

// ---- hub:user ----

type User struct{}

func (*User) Signature() string { return "hub:user" }
func (*User) Description() string {
	return "Create a user: hub:user <name> [--admin] [--member=space:role ...]"
}
func (*User) Extend() command.Extend {
	return command.Extend{Category: "hub", ArgsUsage: "<name>", Flags: []command.Flag{
		&command.BoolFlag{Name: "admin", Usage: "can read and manage every space"},
		&command.StringSliceFlag{Name: "member", Usage: "space:role (reader|writer|owner); default public:writer"},
	}}
}
func (*User) Handle(ctx console.Context) error {
	st, err := store()
	if err != nil {
		return err
	}
	name, err := arg(ctx, 0, "user name")
	if err != nil {
		return err
	}
	bg := context.Background()
	u, err := st.CreateUser(bg, name, ctx.OptionBool("admin"))
	if err != nil {
		return err
	}
	members := ctx.OptionSlice("member")
	if len(members) == 0 {
		members = []string{"public:" + hub.RoleWriter}
	}
	for _, m := range members {
		if err := addMember(bg, st, m, u); err != nil {
			return err
		}
	}
	ctx.Info(fmt.Sprintf("user %s id=%d admin=%v member=%s", u.Name, u.ID, u.Admin, strings.Join(members, ",")))
	return nil
}

func addMember(ctx context.Context, st *hub.Store, spec string, u hub.User) error {
	name, role, ok := strings.Cut(spec, ":")
	if !ok {
		role = hub.RoleWriter
	}
	sp, err := st.SpaceByName(ctx, name)
	if err != nil {
		return fmt.Errorf("space %q: %w", name, err)
	}
	return st.AddMember(ctx, sp.ID, u.ID, role)
}

// ---- hub:member ----

type Member struct{}

func (*Member) Signature() string { return "hub:member" }
func (*Member) Description() string {
	return "Add or change membership: hub:member <space> <user> [--role=reader|writer|owner]"
}
func (*Member) Extend() command.Extend {
	return command.Extend{Category: "hub", ArgsUsage: "<space> <user>", Flags: []command.Flag{
		&command.StringFlag{Name: "role", Value: hub.RoleWriter},
	}}
}
func (*Member) Handle(ctx console.Context) error {
	st, err := store()
	if err != nil {
		return err
	}
	space, err := arg(ctx, 0, "space")
	if err != nil {
		return err
	}
	name, err := arg(ctx, 1, "user")
	if err != nil {
		return err
	}
	bg := context.Background()
	u, err := st.UserByName(bg, name)
	if err != nil {
		return fmt.Errorf("user %q: %w", name, err)
	}
	if err := addMember(bg, st, space+":"+ctx.Option("role"), u); err != nil {
		return err
	}
	ctx.Info(fmt.Sprintf("%s is %s of %s", u.Name, ctx.Option("role"), space))
	return nil
}

// ---- hub:token ----

type Token struct{}

func (*Token) Signature() string { return "hub:token" }
func (*Token) Description() string {
	return "Issue an API token: hub:token <user> [--scopes=read,publish] [--name=label]. Printed once."
}
func (*Token) Extend() command.Extend {
	return command.Extend{Category: "hub", ArgsUsage: "<user>", Flags: []command.Flag{
		&command.StringFlag{Name: "scopes", Value: "read,publish", Usage: "comma list of read, publish, admin"},
		&command.StringFlag{Name: "name", Value: "", Usage: "label, e.g. the machine name"},
	}}
}
func (*Token) Handle(ctx console.Context) error {
	st, err := store()
	if err != nil {
		return err
	}
	name, err := arg(ctx, 0, "user")
	if err != nil {
		return err
	}
	bg := context.Background()
	u, err := st.UserByName(bg, name)
	if err != nil {
		return fmt.Errorf("user %q: %w", name, err)
	}
	var scopes []string
	for _, s := range strings.Split(ctx.Option("scopes"), ",") {
		if s = strings.TrimSpace(s); s != "" {
			scopes = append(scopes, s)
		}
	}
	plain, id, err := st.CreateToken(bg, u.ID, ctx.Option("name"), scopes)
	if err != nil {
		return err
	}
	ctx.Info(fmt.Sprintf("token id=%d user=%s scopes=%s (store it now; it is not shown again)", id, u.Name, strings.Join(scopes, ",")))
	fmt.Println(plain) // plain stdout so scripts can capture it
	return nil
}

// ---- hub:token-revoke ----

type TokenRevoke struct{}

func (*TokenRevoke) Signature() string   { return "hub:token-revoke" }
func (*TokenRevoke) Description() string { return "Revoke a token: hub:token-revoke <id>" }
func (*TokenRevoke) Extend() command.Extend {
	return command.Extend{Category: "hub", ArgsUsage: "<id>"}
}
func (*TokenRevoke) Handle(ctx console.Context) error {
	st, err := store()
	if err != nil {
		return err
	}
	raw, err := arg(ctx, 0, "token id")
	if err != nil {
		return err
	}
	id, err := strconv.ParseInt(raw, 10, 64)
	if err != nil {
		return fmt.Errorf("token id must be a number: %w", err)
	}
	if err := st.RevokeToken(context.Background(), id); err != nil {
		return err
	}
	ctx.Info(fmt.Sprintf("token %d revoked", id))
	return nil
}

// All returns every hub command for bootstrap.
func All() []console.Command {
	return []console.Command{&Migrate{}, &Space{}, &User{}, &Member{}, &Token{}, &TokenRevoke{}}
}
