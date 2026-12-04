// Package server is the console's HTTP API and admin UI.
//
//	Public (called by the client):
//	  GET  /api/public/sites/{id}/config   signed site config
//	  GET  /api/public/pubkey              signing public key (for build pipelines)
//
//	Admin (session cookie after POST /api/admin/login):
//	  GET    /api/admin/sites
//	  GET    /api/admin/sites/{id}
//	  PUT    /api/admin/sites/{id}
//	  DELETE /api/admin/sites/{id}
//	  POST   /api/admin/sites/{id}/probe      reachability + New API group list
//	  GET    /api/admin/sites/{id}/build-env  env vars to build this site's client
package server

import (
	"context"
	"crypto/hmac"
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"embed"
	"encoding/base64"
	"encoding/json"
	"errors"
	"io"
	"io/fs"
	"log"
	"net/http"
	"strconv"
	"strings"
	"time"

	"github.com/arlenops/CodeNow/console/internal/signing"
	"github.com/arlenops/CodeNow/console/internal/site"
	"github.com/arlenops/CodeNow/console/internal/store"
)

//go:embed web
var webFS embed.FS

const (
	sessionCookie = "codenow_console"
	sessionTTL    = 12 * time.Hour
)

type Options struct {
	AdminPassword string
	// Public base URL of this console, written into client builds.
	PublicURL string
	// Used by the probe endpoint; tests inject their own.
	HTTPClient *http.Client
}

type Server struct {
	opts          Options
	store         *store.Store
	signer        *signing.Signer
	sessionSecret []byte
}

func New(opts Options, st *store.Store, signer *signing.Signer) *Server {
	secret := make([]byte, 32)
	if _, err := rand.Read(secret); err != nil {
		panic(err)
	}
	if opts.HTTPClient == nil {
		opts.HTTPClient = &http.Client{Timeout: 10 * time.Second}
	}
	return &Server{opts: opts, store: st, signer: signer, sessionSecret: secret}
}

func (s *Server) Handler() http.Handler {
	mux := http.NewServeMux()

	mux.HandleFunc("GET /api/public/sites/{id}/config", s.publicConfig)
	mux.HandleFunc("GET /api/public/pubkey", s.publicKey)

	mux.HandleFunc("POST /api/admin/login", s.login)
	mux.HandleFunc("POST /api/admin/logout", s.logout)
	mux.Handle("GET /api/admin/me", s.admin(func(w http.ResponseWriter, r *http.Request) {
		writeJSON(w, http.StatusOK, map[string]any{"ok": true, "key_id": s.signer.KeyID()})
	}))
	mux.Handle("GET /api/admin/sites", s.admin(s.listSites))
	mux.Handle("GET /api/admin/sites/{id}", s.admin(s.getSite))
	mux.Handle("PUT /api/admin/sites/{id}", s.admin(s.putSite))
	mux.Handle("DELETE /api/admin/sites/{id}", s.admin(s.deleteSite))
	mux.Handle("POST /api/admin/sites/{id}/probe", s.admin(s.probeSite))
	mux.Handle("GET /api/admin/sites/{id}/build-env", s.admin(s.buildEnv))

	web, _ := fs.Sub(webFS, "web")
	mux.Handle("GET /", http.FileServerFS(web))

	return securityHeaders(mux)
}

// ---------------------------------------------------------------- public

func (s *Server) publicConfig(w http.ResponseWriter, r *http.Request) {
	rec, err := s.store.Get(r.PathValue("id"))
	if err != nil {
		writeError(w, http.StatusNotFound, "site not found")
		return
	}
	payload, err := json.Marshal(rec.Config)
	if err != nil {
		writeError(w, http.StatusInternalServerError, err.Error())
		return
	}
	w.Header().Set("Cache-Control", "no-cache")
	writeJSON(w, http.StatusOK, s.signer.Sign(payload))
}

func (s *Server) publicKey(w http.ResponseWriter, _ *http.Request) {
	writeJSON(w, http.StatusOK, map[string]string{
		"public_key": s.signer.PublicKey(),
		"key_id":     s.signer.KeyID(),
	})
}

// ---------------------------------------------------------------- admin auth

func (s *Server) login(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Password string `json:"password"`
	}
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 4096)).Decode(&body); err != nil {
		writeError(w, http.StatusBadRequest, "invalid body")
		return
	}
	if subtle.ConstantTimeCompare([]byte(body.Password), []byte(s.opts.AdminPassword)) != 1 {
		time.Sleep(500 * time.Millisecond) // slow down guessing
		writeError(w, http.StatusUnauthorized, "wrong password")
		return
	}
	http.SetCookie(w, &http.Cookie{
		Name:     sessionCookie,
		Value:    s.issueSession(time.Now().Add(sessionTTL)),
		Path:     "/",
		HttpOnly: true,
		Secure:   r.TLS != nil || strings.HasPrefix(s.opts.PublicURL, "https://"),
		SameSite: http.SameSiteStrictMode,
		MaxAge:   int(sessionTTL.Seconds()),
	})
	writeJSON(w, http.StatusOK, map[string]bool{"ok": true})
}

func (s *Server) logout(w http.ResponseWriter, _ *http.Request) {
	http.SetCookie(w, &http.Cookie{Name: sessionCookie, Value: "", Path: "/", MaxAge: -1})
	writeJSON(w, http.StatusOK, map[string]bool{"ok": true})
}

func (s *Server) issueSession(expires time.Time) string {
	exp := strconv.FormatInt(expires.Unix(), 10)
	mac := hmac.New(sha256.New, s.sessionSecret)
	mac.Write([]byte(exp))
	return exp + "." + base64.RawURLEncoding.EncodeToString(mac.Sum(nil))
}

func (s *Server) validSession(token string) bool {
	exp, sig, ok := strings.Cut(token, ".")
	if !ok {
		return false
	}
	unix, err := strconv.ParseInt(exp, 10, 64)
	if err != nil || time.Now().Unix() > unix {
		return false
	}
	mac := hmac.New(sha256.New, s.sessionSecret)
	mac.Write([]byte(exp))
	want := base64.RawURLEncoding.EncodeToString(mac.Sum(nil))
	return hmac.Equal([]byte(sig), []byte(want))
}

func (s *Server) admin(next http.HandlerFunc) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		c, err := r.Cookie(sessionCookie)
		if err != nil || !s.validSession(c.Value) {
			writeError(w, http.StatusUnauthorized, "login required")
			return
		}
		next(w, r)
	})
}

// ---------------------------------------------------------------- admin sites

func (s *Server) listSites(w http.ResponseWriter, _ *http.Request) {
	writeJSON(w, http.StatusOK, s.store.List())
}

func (s *Server) getSite(w http.ResponseWriter, r *http.Request) {
	rec, err := s.store.Get(r.PathValue("id"))
	if err != nil {
		writeError(w, http.StatusNotFound, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, rec)
}

func (s *Server) putSite(w http.ResponseWriter, r *http.Request) {
	var cfg site.Config
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 1<<20)).Decode(&cfg); err != nil {
		writeError(w, http.StatusBadRequest, "invalid JSON: "+err.Error())
		return
	}
	cfg.SiteID = r.PathValue("id")
	rec, err := s.store.Put(cfg)
	if err != nil {
		writeError(w, http.StatusUnprocessableEntity, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, rec)
}

func (s *Server) deleteSite(w http.ResponseWriter, r *http.Request) {
	if err := s.store.Delete(r.PathValue("id")); err != nil {
		writeError(w, http.StatusNotFound, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, map[string]bool{"ok": true})
}

type probeResult struct {
	Reachable bool `json:"reachable"`
	// New API only: public group list (name -> ratio/desc), to help fill in groups.
	Groups map[string]any `json:"groups,omitempty"`
	Note   string         `json:"note,omitempty"`
}

func (s *Server) probeSite(w http.ResponseWriter, r *http.Request) {
	rec, err := s.store.Get(r.PathValue("id"))
	if err != nil {
		writeError(w, http.StatusNotFound, err.Error())
		return
	}
	cfg := rec.Config
	base := strings.TrimRight(cfg.SiteURL, "/")
	ctx, cancel := context.WithTimeout(r.Context(), 10*time.Second)
	defer cancel()

	var res probeResult
	switch cfg.Panel {
	case site.PanelNewAPI:
		var status struct {
			Success bool `json:"success"`
		}
		res.Reachable = s.getJSON(ctx, base+"/api/status", &status) == nil && status.Success
		var groups struct {
			Success bool           `json:"success"`
			Data    map[string]any `json:"data"`
		}
		if err := s.getJSON(ctx, base+"/api/user/groups", &groups); err == nil && groups.Success {
			res.Groups = groups.Data
		}
	case site.PanelSub2API:
		var settings struct {
			Code any `json:"code"`
		}
		res.Reachable = s.getJSON(ctx, base+"/api/v1/settings/public", &settings) == nil
		res.Note = "Sub2API lists groups only to logged-in users; enter numeric group ids from its admin page."
	}
	writeJSON(w, http.StatusOK, res)
}

func (s *Server) getJSON(ctx context.Context, url string, out any) error {
	req, err := http.NewRequestWithContext(ctx, http.MethodGet, url, nil)
	if err != nil {
		return err
	}
	resp, err := s.opts.HTTPClient.Do(req)
	if err != nil {
		return err
	}
	defer resp.Body.Close()
	if resp.StatusCode != http.StatusOK {
		return errors.New(resp.Status)
	}
	return json.NewDecoder(io.LimitReader(resp.Body, 1<<20)).Decode(out)
}

func (s *Server) buildEnv(w http.ResponseWriter, r *http.Request) {
	rec, err := s.store.Get(r.PathValue("id"))
	if err != nil {
		writeError(w, http.StatusNotFound, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, map[string]string{
		"CODENOW_SITE_ID":       rec.Config.SiteID,
		"CODENOW_CONSOLE_URL":   strings.TrimRight(s.opts.PublicURL, "/"),
		"CODENOW_CONFIG_PUBKEY": s.signer.PublicKey(),
	})
}

// ---------------------------------------------------------------- helpers

func writeJSON(w http.ResponseWriter, status int, v any) {
	w.Header().Set("Content-Type", "application/json; charset=utf-8")
	w.WriteHeader(status)
	if err := json.NewEncoder(w).Encode(v); err != nil {
		log.Printf("write response: %v", err)
	}
}

func writeError(w http.ResponseWriter, status int, msg string) {
	writeJSON(w, status, map[string]string{"error": msg})
}

func securityHeaders(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		h := w.Header()
		h.Set("X-Content-Type-Options", "nosniff")
		h.Set("X-Frame-Options", "DENY")
		h.Set("Referrer-Policy", "no-referrer")
		h.Set("Content-Security-Policy", "default-src 'self'; img-src 'self' https: data:; style-src 'self' 'unsafe-inline'")
		next.ServeHTTP(w, r)
	})
}
