// Package site holds the operator's per-site configuration.
//
// The JSON shape must stay identical to SiteConfig in
// crates/codenow-core/src/site.rs: the client verifies and decodes these exact bytes.
package site

import (
	"errors"
	"fmt"
	"net/url"
	"regexp"
)

type PanelKind string

const (
	PanelNewAPI  PanelKind = "new_api"
	PanelSub2API PanelKind = "sub2_api"
)

type Config struct {
	SiteID     string        `json:"site_id"`
	Name       string        `json:"name"`
	Panel      PanelKind     `json:"panel"`
	SiteURL    string        `json:"site_url"`
	APIBaseURL string        `json:"api_base_url"`
	Brand      Brand         `json:"brand"`
	Login      LoginPolicy   `json:"login"`
	Groups     []GroupPolicy `json:"groups"`
	Topup      TopupPolicy   `json:"topup"`
	Notice     *string       `json:"notice"`
	Codex      CodexPolicy   `json:"codex"`
	Version    uint64        `json:"version"`
}

type Brand struct {
	AppName      *string `json:"app_name"`
	LogoURL      *string `json:"logo_url"`
	PrimaryColor *string `json:"primary_color"`
	SupportURL   *string `json:"support_url"`
}

type LoginPolicy struct {
	// "password", "browser" or "both".
	Mode        string  `json:"mode"`
	BridgeURL   *string `json:"bridge_url"`
	RegisterURL *string `json:"register_url"`
}

type GroupPolicy struct {
	// Group name on New API, numeric group id on Sub2API.
	ID           string  `json:"id"`
	DisplayName  string  `json:"display_name"`
	Description  *string `json:"description"`
	DefaultModel string  `json:"default_model"`
	CodexReady   bool    `json:"codex_ready"`
}

type TopupPolicy struct {
	Methods       []string `json:"methods"`
	Amounts       []uint32 `json:"amounts"`
	RedeemEnabled bool     `json:"redeem_enabled"`
}

type CodexPolicy struct {
	ProviderID string `json:"provider_id"`
	// "bearer_token" (default) or "auth_json".
	KeyPlacement string `json:"key_placement"`
	WireAPI      string `json:"wire_api"`
}

var (
	idPattern       = regexp.MustCompile(`^[a-z0-9][a-z0-9-]{1,39}$`)
	providerPattern = regexp.MustCompile(`^[A-Za-z0-9_-]+$`)
)

// Normalize fills defaults so the stored config is complete.
func (c *Config) Normalize() {
	if c.Login.Mode == "" {
		c.Login.Mode = "password"
	}
	if c.Codex.ProviderID == "" {
		c.Codex.ProviderID = "codenow"
	}
	if c.Codex.KeyPlacement == "" {
		c.Codex.KeyPlacement = "bearer_token"
	}
	if c.Codex.WireAPI == "" {
		c.Codex.WireAPI = "responses"
	}
	if c.Groups == nil {
		c.Groups = []GroupPolicy{}
	}
	if c.Topup.Methods == nil {
		c.Topup.Methods = []string{}
	}
	if c.Topup.Amounts == nil {
		c.Topup.Amounts = []uint32{}
	}
}

// Validate mirrors SiteConfig::validate on the client, plus console-only rules.
func (c *Config) Validate() error {
	var errs []error
	if !idPattern.MatchString(c.SiteID) {
		errs = append(errs, errors.New("site_id: 2-40 chars, lowercase letters, digits and '-'"))
	}
	if c.Name == "" {
		errs = append(errs, errors.New("name is required"))
	}
	if c.Panel != PanelNewAPI && c.Panel != PanelSub2API {
		errs = append(errs, fmt.Errorf("panel must be %q or %q", PanelNewAPI, PanelSub2API))
	}
	for field, value := range map[string]string{"site_url": c.SiteURL, "api_base_url": c.APIBaseURL} {
		if err := checkURL(value); err != nil {
			errs = append(errs, fmt.Errorf("%s: %w", field, err))
		}
	}
	switch c.Login.Mode {
	case "password", "browser", "both":
	default:
		errs = append(errs, errors.New("login.mode must be password, browser or both"))
	}
	if c.Login.Mode != "password" && (c.Login.BridgeURL == nil || *c.Login.BridgeURL == "") {
		errs = append(errs, errors.New("login.bridge_url is required for browser login"))
	}
	if !providerPattern.MatchString(c.Codex.ProviderID) {
		errs = append(errs, errors.New("codex.provider_id: letters, digits, '_' and '-' only"))
	}
	if c.Codex.KeyPlacement != "bearer_token" && c.Codex.KeyPlacement != "auth_json" {
		errs = append(errs, errors.New("codex.key_placement must be bearer_token or auth_json"))
	}
	seen := map[string]bool{}
	for i, g := range c.Groups {
		if g.ID == "" || g.DisplayName == "" || g.DefaultModel == "" {
			errs = append(errs, fmt.Errorf("groups[%d]: id, display_name and default_model are required", i))
		}
		if seen[g.ID] {
			errs = append(errs, fmt.Errorf("groups[%d]: duplicate id %q", i, g.ID))
		}
		seen[g.ID] = true
	}
	return errors.Join(errs...)
}

func checkURL(raw string) error {
	u, err := url.Parse(raw)
	if err != nil || u.Host == "" {
		return errors.New("not a valid URL")
	}
	local := u.Hostname() == "localhost" || u.Hostname() == "127.0.0.1"
	if u.Scheme != "https" && !local {
		return errors.New("must use https")
	}
	return nil
}
