// CodeNow console: operators configure their relay site here; white-label clients
// fetch the signed site config from it.
//
// Environment:
//
//	CODENOW_ADMIN_PASSWORD  on first start: password of the initial owner account
//	CODENOW_ADMIN_USER      on first start: its username, default "admin"
//	CODENOW_PUBLIC_URL      public https URL of this console (baked into client builds)
//	CODENOW_ADDR            listen address, default :8080
//	CODENOW_DATA_DIR        data directory, default ./data (sites.json, admins.json, signing.key)
//	CODENOW_TRUST_PROXY     "1" behind a reverse proxy: rate-limit logins by X-Forwarded-For
package main

import (
	"errors"
	"log"
	"net/http"
	"os"
	"path/filepath"
	"strings"
	"time"

	"github.com/arlenops/CodeNow/console/internal/admins"
	"github.com/arlenops/CodeNow/console/internal/server"
	"github.com/arlenops/CodeNow/console/internal/signing"
	"github.com/arlenops/CodeNow/console/internal/store"
)

func main() {
	if err := run(); err != nil {
		log.Fatal(err)
	}
}

func run() error {
	dataDir := envOr("CODENOW_DATA_DIR", "./data")
	addr := envOr("CODENOW_ADDR", ":8080")
	publicURL := envOr("CODENOW_PUBLIC_URL", defaultPublicURL(addr))

	signer, err := signing.LoadOrCreate(filepath.Join(dataDir, "signing.key"))
	if err != nil {
		return err
	}
	st, err := store.Open(filepath.Join(dataDir, "sites.json"))
	if err != nil {
		return err
	}

	adm, err := admins.Open(filepath.Join(dataDir, "admins.json"))
	if err != nil {
		return err
	}
	if err := bootstrapOwner(adm); err != nil {
		return err
	}

	srv := server.New(server.Options{PublicURL: publicURL, TrustProxy: os.Getenv("CODENOW_TRUST_PROXY") == "1"}, adm, st, signer)
	log.Printf("CodeNow console on %s (public URL %s)", addr, publicURL)
	log.Printf("config signing key %s — back up %s; clients are built against it",
		signer.KeyID(), filepath.Join(dataDir, "signing.key"))

	httpServer := &http.Server{
		Addr:              addr,
		Handler:           srv.Handler(),
		ReadHeaderTimeout: 10 * time.Second,
	}
	return httpServer.ListenAndServe()
}

// bootstrapOwner creates the first owner from the environment when there is none.
// Later starts ignore CODENOW_ADMIN_PASSWORD; manage accounts in the admin UI.
func bootstrapOwner(adm *admins.Store) error {
	if adm.Count() > 0 {
		if os.Getenv("CODENOW_ADMIN_PASSWORD") != "" {
			log.Printf("admins.json exists; CODENOW_ADMIN_PASSWORD is ignored (change passwords in the admin UI)")
		}
		return nil
	}
	password := os.Getenv("CODENOW_ADMIN_PASSWORD")
	if len(password) < admins.MinPasswordLen {
		return errors.New("first start: set CODENOW_ADMIN_PASSWORD (at least 12 characters) to create the owner account")
	}
	name := envOr("CODENOW_ADMIN_USER", server.DefaultAdmin)
	if _, err := adm.Put(name, &password, admins.RoleOwner); err != nil {
		return err
	}
	log.Printf("created owner account %q", name)
	return nil
}

// defaultPublicURL turns a listen address (":8080" or "127.0.0.1:8080") into a URL.
func defaultPublicURL(addr string) string {
	if strings.HasPrefix(addr, ":") {
		return "http://localhost" + addr
	}
	return "http://" + addr
}

func envOr(key, fallback string) string {
	if v := os.Getenv(key); v != "" {
		return v
	}
	return fallback
}
