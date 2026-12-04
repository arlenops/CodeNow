// Package signing signs site configs with the console's Ed25519 key.
//
// The public key is baked into each client build (CODENOW_CONFIG_PUBKEY), so the
// private key must be kept and backed up: losing it means rebuilding every client.
package signing

import (
	"crypto/ed25519"
	"crypto/rand"
	"encoding/base64"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"strings"
)

type Signer struct {
	key ed25519.PrivateKey
}

// Signed is the wire format the client's SignedSiteConfig decodes.
type Signed struct {
	Payload   string `json:"payload"`
	Signature string `json:"signature"`
	KeyID     string `json:"key_id"`
}

// LoadOrCreate reads the base64 seed at path, generating one (0600) on first run.
func LoadOrCreate(path string) (*Signer, error) {
	data, err := os.ReadFile(path)
	if errors.Is(err, os.ErrNotExist) {
		seed := make([]byte, ed25519.SeedSize)
		if _, err := rand.Read(seed); err != nil {
			return nil, err
		}
		if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
			return nil, err
		}
		if err := os.WriteFile(path, []byte(base64.StdEncoding.EncodeToString(seed)+"\n"), 0o600); err != nil {
			return nil, err
		}
		return FromSeed(seed)
	}
	if err != nil {
		return nil, err
	}
	seed, err := base64.StdEncoding.DecodeString(strings.TrimSpace(string(data)))
	if err != nil {
		return nil, fmt.Errorf("signing key %s: %w", path, err)
	}
	return FromSeed(seed)
}

func FromSeed(seed []byte) (*Signer, error) {
	if len(seed) != ed25519.SeedSize {
		return nil, fmt.Errorf("signing seed must be %d bytes", ed25519.SeedSize)
	}
	return &Signer{key: ed25519.NewKeyFromSeed(seed)}, nil
}

// PublicKey is the raw 32-byte key, base64: the value for CODENOW_CONFIG_PUBKEY.
func (s *Signer) PublicKey() string {
	return base64.StdEncoding.EncodeToString(s.key.Public().(ed25519.PublicKey))
}

// KeyID is a short fingerprint shown in the console so operators can match builds to keys.
func (s *Signer) KeyID() string {
	return s.PublicKey()[:8]
}

func (s *Signer) Sign(payload []byte) Signed {
	return Signed{
		Payload:   base64.StdEncoding.EncodeToString(payload),
		Signature: base64.StdEncoding.EncodeToString(ed25519.Sign(s.key, payload)),
		KeyID:     s.KeyID(),
	}
}
