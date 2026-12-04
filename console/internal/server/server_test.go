package server

import (
	"bytes"
	"crypto/ed25519"
	"encoding/base64"
	"encoding/json"
	"flag"
	"net/http"
	"net/http/httptest"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/arlenops/CodeNow/console/internal/signing"
	"github.com/arlenops/CodeNow/console/internal/site"
	"github.com/arlenops/CodeNow/console/internal/store"
)

var update = flag.Bool("update", false, "rewrite testdata/signed_site.json")

const password = "correct horse battery"

func newTestServer(t *testing.T) (*httptest.Server, *signing.Signer) {
	t.Helper()
	dir := t.TempDir()
	signer, err := signing.LoadOrCreate(filepath.Join(dir, "signing.key"))
	if err != nil {
		t.Fatal(err)
	}
	st, err := store.Open(filepath.Join(dir, "sites.json"))
	if err != nil {
		t.Fatal(err)
	}
	srv := New(Options{AdminPassword: password, PublicURL: "https://console.example.com"}, st, signer)
	ts := httptest.NewServer(srv.Handler())
	t.Cleanup(ts.Close)
	return ts, signer
}

func sampleConfig() site.Config {
	return site.Config{
		Name:       "Demo Relay",
		Panel:      site.PanelNewAPI,
		SiteURL:    "https://relay.example.com",
		APIBaseURL: "https://relay.example.com/v1",
		Groups: []site.GroupPolicy{
			{ID: "codex", DisplayName: "Codex", DefaultModel: "gpt-5.5", CodexReady: true},
		},
		Topup: site.TopupPolicy{Methods: []string{"alipay"}, Amounts: []uint32{10, 50}, RedeemEnabled: true},
	}
}

func do(t *testing.T, c *http.Client, method, url string, body any) *http.Response {
	t.Helper()
	var buf bytes.Buffer
	if body != nil {
		if err := json.NewEncoder(&buf).Encode(body); err != nil {
			t.Fatal(err)
		}
	}
	req, _ := http.NewRequest(method, url, &buf)
	req.Header.Set("Content-Type", "application/json")
	resp, err := c.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	return resp
}

func loggedInClient(t *testing.T, ts *httptest.Server) *http.Client {
	t.Helper()
	c := ts.Client()
	resp := do(t, c, "POST", ts.URL+"/api/admin/login", map[string]string{"password": password})
	if resp.StatusCode != http.StatusOK {
		t.Fatalf("login: %d", resp.StatusCode)
	}
	var cookie *http.Cookie
	for _, ck := range resp.Cookies() {
		if ck.Name == sessionCookie {
			cookie = ck
		}
	}
	if cookie == nil {
		t.Fatal("no session cookie")
	}
	c.Transport = &cookieTransport{base: c.Transport, cookie: cookie}
	return c
}

type cookieTransport struct {
	base   http.RoundTripper
	cookie *http.Cookie
}

func (ct *cookieTransport) RoundTrip(r *http.Request) (*http.Response, error) {
	r = r.Clone(r.Context())
	r.AddCookie(ct.cookie)
	return ct.base.RoundTrip(r)
}

func TestAdminRequiresLogin(t *testing.T) {
	ts, _ := newTestServer(t)
	resp := do(t, ts.Client(), "GET", ts.URL+"/api/admin/sites", nil)
	if resp.StatusCode != http.StatusUnauthorized {
		t.Fatalf("got %d", resp.StatusCode)
	}
	resp = do(t, ts.Client(), "POST", ts.URL+"/api/admin/login", map[string]string{"password": "nope"})
	if resp.StatusCode != http.StatusUnauthorized {
		t.Fatalf("wrong password accepted: %d", resp.StatusCode)
	}
}

func TestPublishAndVerify(t *testing.T) {
	ts, signer := newTestServer(t)
	c := loggedInClient(t, ts)

	for want := uint64(1); want <= 2; want++ {
		resp := do(t, c, "PUT", ts.URL+"/api/admin/sites/demo", sampleConfig())
		if resp.StatusCode != http.StatusOK {
			t.Fatalf("put: %d", resp.StatusCode)
		}
		var rec store.Record
		_ = json.NewDecoder(resp.Body).Decode(&rec)
		if rec.Config.Version != want || rec.Config.Codex.ProviderID != "codenow" {
			t.Fatalf("version %d provider %q", rec.Config.Version, rec.Config.Codex.ProviderID)
		}
	}

	resp := do(t, ts.Client(), "GET", ts.URL+"/api/public/sites/demo/config", nil)
	var signed signing.Signed
	if err := json.NewDecoder(resp.Body).Decode(&signed); err != nil {
		t.Fatal(err)
	}
	payload, _ := base64.StdEncoding.DecodeString(signed.Payload)
	sig, _ := base64.StdEncoding.DecodeString(signed.Signature)
	pub, _ := base64.StdEncoding.DecodeString(signer.PublicKey())
	if !ed25519.Verify(pub, payload, sig) {
		t.Fatal("signature does not verify")
	}
	var cfg site.Config
	_ = json.Unmarshal(payload, &cfg)
	if cfg.SiteID != "demo" || cfg.Version != 2 {
		t.Fatalf("unexpected config %+v", cfg)
	}

	resp = do(t, c, "GET", ts.URL+"/api/admin/sites/demo/build-env", nil)
	var env map[string]string
	_ = json.NewDecoder(resp.Body).Decode(&env)
	if env["CODENOW_CONFIG_PUBKEY"] != signer.PublicKey() || env["CODENOW_CONSOLE_URL"] != "https://console.example.com" {
		t.Fatalf("build env %+v", env)
	}
}

func TestRejectsInvalidSite(t *testing.T) {
	ts, _ := newTestServer(t)
	c := loggedInClient(t, ts)
	cfg := sampleConfig()
	cfg.SiteURL = "http://relay.example.com"
	resp := do(t, c, "PUT", ts.URL+"/api/admin/sites/demo", cfg)
	if resp.StatusCode != http.StatusUnprocessableEntity {
		t.Fatalf("got %d", resp.StatusCode)
	}
	var body map[string]string
	_ = json.NewDecoder(resp.Body).Decode(&body)
	if !strings.Contains(body["error"], "https") {
		t.Fatalf("error %q", body["error"])
	}
}

func TestProbeNewAPI(t *testing.T) {
	relay := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		switch r.URL.Path {
		case "/api/status":
			_, _ = w.Write([]byte(`{"success":true,"data":{}}`))
		case "/api/user/groups":
			_, _ = w.Write([]byte(`{"success":true,"data":{"codex":{"ratio":1,"desc":"Codex"}}}`))
		default:
			http.NotFound(w, r)
		}
	}))
	defer relay.Close()

	ts, _ := newTestServer(t)
	c := loggedInClient(t, ts)
	cfg := sampleConfig()
	cfg.SiteURL = strings.Replace(relay.URL, "127.0.0.1", "localhost", 1)
	cfg.APIBaseURL = cfg.SiteURL + "/v1"
	if resp := do(t, c, "PUT", ts.URL+"/api/admin/sites/demo", cfg); resp.StatusCode != http.StatusOK {
		t.Fatalf("put: %d", resp.StatusCode)
	}
	resp := do(t, c, "POST", ts.URL+"/api/admin/sites/demo/probe", nil)
	var res probeResult
	_ = json.NewDecoder(resp.Body).Decode(&res)
	if !res.Reachable || res.Groups["codex"] == nil {
		t.Fatalf("probe %+v", res)
	}
}

// TestSignedFixture keeps testdata/signed_site.json in sync. The Rust client test
// `site::tests::verifies_console_fixture` reads it, proving both sides agree on the format.
func TestSignedFixture(t *testing.T) {
	seed := bytes.Repeat([]byte{7}, ed25519.SeedSize)
	signer, err := signing.FromSeed(seed)
	if err != nil {
		t.Fatal(err)
	}
	cfg := sampleConfig()
	cfg.SiteID = "demo"
	cfg.Version = 1
	cfg.Normalize()
	if err := cfg.Validate(); err != nil {
		t.Fatal(err)
	}
	payload, _ := json.Marshal(cfg)
	fixture := map[string]any{"public_key": signer.PublicKey(), "signed": signer.Sign(payload)}
	got, _ := json.MarshalIndent(fixture, "", "  ")
	got = append(got, '\n')

	path := filepath.Join("..", "..", "testdata", "signed_site.json")
	if *update {
		if err := os.WriteFile(path, got, 0o644); err != nil {
			t.Fatal(err)
		}
	}
	want, err := os.ReadFile(path)
	if err != nil {
		t.Fatalf("%v (run: go test ./internal/server -run TestSignedFixture -update)", err)
	}
	if !bytes.Equal(got, want) {
		t.Fatal("testdata/signed_site.json is stale; rerun with -update")
	}
}
