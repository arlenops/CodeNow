// Package server is the console's HTTP API and admin UI.
//
//	Public (called by the client):
//	  GET  /api/public/sites/{id}/config   signed site config
//	  GET  /api/public/pubkey              signing public key (for build pipelines)
//
//	Admin (session cookie after POST /api/admin/login {username, password}):
//	  GET    /api/admin/me
//	  POST   /api/admin/password             change own password {current, new}
//	  GET    /api/admin/admins               owner only
//	  PUT    /api/admin/admins/{name}        owner only; create / update {password?, role?}
//	  DELETE /api/admin/admins/{name}        owner only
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

	"github.com/arlenops/CodeNow/console/internal/admins"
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
	// Public base URL of this console, written into client builds.
	PublicURL string
	// Used by the probe endpoint; tests inject their own.
	HTTPClient *http.Client
	// Behind a reverse proxy: take the client IP from the last X-Forwarded-For entry.
	TrustProxy bool
}

type Server struct {
	opts          Options
	admins        *admins.Store
	store         *store.Store
	signer        *signing.Signer
	sessionSecret []byte
	logins        *loginLimiter
}

func New(opts Options, adm *admins.Store, st *store.Store, signer *signing.Signer) *Server {
	secret := make([]byte, 32)
	if _, err := rand.Read(secret); err != nil {
		panic(err)
	}
	if opts.HTTPClient == nil {
		opts.HTTPClient = &http.Client{Timeout: 10 * time.Second}
	}
	return &Server{
		opts: opts, admins: adm, store: st, signer: signer, sessionSecret: secret,
		logins: newLoginLimiter(loginFailLimit, loginFailWindow),
	}
}

func (s *Server) Handler() http.Handler {
	mux := http.NewServeMux()

	mux.HandleFunc("GET /api/public/sites/{id}/config", s.publicConfig)
	mux.HandleFunc("GET /api/public/pubkey", s.publicKey)

	mux.HandleFunc("POST /api/admin/login", s.login)
	mux.HandleFunc("POST /api/admin/logout", s.logout)
	mux.Handle("GET /api/admin/me", s.admin(s.me))
	mux.Handle("POST /api/admin/password", s.admin(s.changePassword))
	mux.Handle("GET /api/admin/admins", s.owner(s.listAdmins))
	mux.Handle("PUT /api/admin/admins/{name}", s.owner(s.putAdmin))
	mux.Handle("DELETE /api/admin/admins/{name}", s.owner(s.deleteAdmin))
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
		Username string `json:"username"`
		Password string `json:"password"`
	}
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 4096)).Decode(&body); err != nil {
		writeError(w, http.StatusBadRequest, "invalid body")
		return
	}
	if body.Username == "" {
		body.Username = DefaultAdmin // single-password logins from older UIs
	}
	username := strings.ToLower(strings.TrimSpace(body.Username))
	keys := []string{"user:" + username, "ip:" + clientIP(r, s.opts.TrustProxy)}
	if wait, blocked := s.logins.blocked(keys...); blocked {
		w.Header().Set("Retry-After", strconv.Itoa(int(wait.Seconds())+1))
		writeError(w, http.StatusTooManyRequests, "too many failed logins, try again later")
		return
	}
	who, ok := s.admins.Verify(username, body.Password)
	if !ok {
		s.logins.fail(keys...)
		time.Sleep(500 * time.Millisecond) // slow down guessing
		writeError(w, http.StatusUnauthorized, "wrong username or password")
		return
	}
	s.logins.succeed(username)
	http.SetCookie(w, &http.Cookie{
		Name:     sessionCookie,
		Value:    s.issueSession(who.Username, time.Now().Add(sessionTTL)),
		Path:     "/",
		HttpOnly: true,
		Secure:   r.TLS != nil || strings.HasPrefix(s.opts.PublicURL, "https://"),
		SameSite: http.SameSiteStrictMode,
		MaxAge:   int(sessionTTL.Seconds()),
	})
	writeJSON(w, http.StatusOK, map[string]bool{"ok": true})
}

// Failed logins allowed per username and per client IP in each window.
const (
	loginFailLimit  = 10
	loginFailWindow = 15 * time.Minute
)

// DefaultAdmin is the account created from CODENOW_ADMIN_PASSWORD on first start.
const DefaultAdmin = "admin"

func (s *Server) logout(w http.ResponseWriter, _ *http.Request) {
	http.SetCookie(w, &http.Cookie{Name: sessionCookie, Value: "", Path: "/", MaxAge: -1})
	writeJSON(w, http.StatusOK, map[string]bool{"ok": true})
}

// Session token: <expiry>.<base64url username>.<HMAC of both>.
func (s *Server) issueSession(username string, expires time.Time) string {
	payload := strconv.FormatInt(expires.Unix(), 10) + "." +
		base64.RawURLEncoding.EncodeToString([]byte(username))
	return payload + "." + s.sign(payload)
}

func (s *Server) sign(payload string) string {
	mac := hmac.New(sha256.New, s.sessionSecret)
	mac.Write([]byte(payload))
	return base64.RawURLEncoding.EncodeToString(mac.Sum(nil))
}

// sessionUser returns the admin a valid, unexpired token belongs to. Deleted admins
// are signed out on their next request.
func (s *Server) sessionUser(token string) (admins.Admin, bool) {
	i := strings.LastIndexByte(token, '.')
	if i < 0 {
		return admins.Admin{}, false
	}
	payload, sig := token[:i], token[i+1:]
	if !hmac.Equal([]byte(sig), []byte(s.sign(payload))) {
		return admins.Admin{}, false
	}
	exp, user, ok := strings.Cut(payload, ".")
	if !ok {
		return admins.Admin{}, false
	}
	unix, err := strconv.ParseInt(exp, 10, 64)
	if err != nil || time.Now().Unix() > unix {
		return admins.Admin{}, false
	}
	name, err := base64.RawURLEncoding.DecodeString(user)
	if err != nil {
		return admins.Admin{}, false
	}
	who, err := s.admins.Get(string(name))
	return who, err == nil
}

type ctxKey struct{}

func currentAdmin(r *http.Request) admins.Admin {
	who, _ := r.Context().Value(ctxKey{}).(admins.Admin)
	return who
}

func (s *Server) admin(next http.HandlerFunc) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		c, err := r.Cookie(sessionCookie)
		if err != nil {
			writeError(w, http.StatusUnauthorized, "login required")
			return
		}
		who, ok := s.sessionUser(c.Value)
		if !ok {
			writeError(w, http.StatusUnauthorized, "login required")
			return
		}
		next(w, r.WithContext(context.WithValue(r.Context(), ctxKey{}, who)))
	})
}

func (s *Server) owner(next http.HandlerFunc) http.Handler {
	return s.admin(func(w http.ResponseWriter, r *http.Request) {
		if currentAdmin(r).Role != admins.RoleOwner {
			writeError(w, http.StatusForbidden, "only owners can manage administrators")
			return
		}
		next(w, r)
	})
}

// ---------------------------------------------------------------- admin accounts

func (s *Server) me(w http.ResponseWriter, r *http.Request) {
	who := currentAdmin(r)
	writeJSON(w, http.StatusOK, map[string]any{
		"ok": true, "key_id": s.signer.KeyID(), "username": who.Username, "role": who.Role,
	})
}

func (s *Server) changePassword(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Current string `json:"current"`
		New     string `json:"new"`
	}
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 4096)).Decode(&body); err != nil {
		writeError(w, http.StatusBadRequest, "invalid body")
		return
	}
	who := currentAdmin(r)
	if _, ok := s.admins.Verify(who.Username, body.Current); !ok {
		time.Sleep(500 * time.Millisecond)
		writeError(w, http.StatusForbidden, "current password is wrong")
		return
	}
	if _, err := s.admins.Put(who.Username, &body.New, ""); err != nil {
		writeError(w, http.StatusUnprocessableEntity, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, map[string]bool{"ok": true})
}

func (s *Server) listAdmins(w http.ResponseWriter, _ *http.Request) {
	writeJSON(w, http.StatusOK, s.admins.List())
}

func (s *Server) putAdmin(w http.ResponseWriter, r *http.Request) {
	var body struct {
		Password *string     `json:"password"`
		Role     admins.Role `json:"role"`
	}
	if err := json.NewDecoder(http.MaxBytesReader(w, r.Body, 4096)).Decode(&body); err != nil {
		writeError(w, http.StatusBadRequest, "invalid body")
		return
	}
	if body.Password != nil && *body.Password == "" {
		body.Password = nil
	}
	a, err := s.admins.Put(r.PathValue("name"), body.Password, body.Role)
	if err != nil {
		writeError(w, http.StatusUnprocessableEntity, err.Error())
		return
	}
	writeJSON(w, http.StatusOK, a)
}

func (s *Server) deleteAdmin(w http.ResponseWriter, r *http.Request) {
	name := r.PathValue("name")
	if name == currentAdmin(r).Username {
		writeError(w, http.StatusUnprocessableEntity, "you cannot delete yourself")
		return
	}
	switch err := s.admins.Delete(name); {
	case errors.Is(err, admins.ErrNotFound):
		writeError(w, http.StatusNotFound, err.Error())
	case err != nil:
		writeError(w, http.StatusUnprocessableEntity, err.Error())
	default:
		writeJSON(w, http.StatusOK, map[string]bool{"ok": true})
	}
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
