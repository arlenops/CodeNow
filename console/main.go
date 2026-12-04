// CodeNow console: operators configure their relay site here; white-label clients
// fetch the signed site config from it.
//
// Environment:
//
//	CODENOW_ADMIN_PASSWORD  required; password for the admin UI
//	CODENOW_PUBLIC_URL      public https URL of this console (baked into client builds)
//	CODENOW_ADDR            listen address, default :8080
//	CODENOW_DATA_DIR        data directory, default ./data (sites.json, signing.key)
package main

import (
	"errors"
	"log"
	"net/http"
	"os"
	"path/filepath"
	"time"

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
	password := os.Getenv("CODENOW_ADMIN_PASSWORD")
	if len(password) < 12 {
		return errors.New("set CODENOW_ADMIN_PASSWORD (at least 12 characters)")
	}
	dataDir := envOr("CODENOW_DATA_DIR", "./data")
	addr := envOr("CODENOW_ADDR", ":8080")
	publicURL := envOr("CODENOW_PUBLIC_URL", "http://localhost"+addr)

	signer, err := signing.LoadOrCreate(filepath.Join(dataDir, "signing.key"))
	if err != nil {
		return err
	}
	st, err := store.Open(filepath.Join(dataDir, "sites.json"))
	if err != nil {
		return err
	}

	srv := server.New(server.Options{AdminPassword: password, PublicURL: publicURL}, st, signer)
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

func envOr(key, fallback string) string {
	if v := os.Getenv(key); v != "" {
		return v
	}
	return fallback
}
