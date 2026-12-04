// Package admins keeps console administrator accounts in one JSON file.
//
// Passwords are stored as PBKDF2-HMAC-SHA256 hashes (standard library only, so the
// console stays a single dependency-free binary).
package admins

import (
	"crypto/pbkdf2"
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"regexp"
	"sort"
	"sync"
	"time"
)

type Role string

const (
	// RoleOwner can manage other administrators.
	RoleOwner Role = "owner"
	// RoleEditor can manage sites only.
	RoleEditor Role = "editor"
)

const (
	iterations     = 600_000 // OWASP 2023 recommendation for PBKDF2-HMAC-SHA256
	keyLen         = 32
	MinPasswordLen = 12
)

var (
	ErrNotFound      = errors.New("admin not found")
	ErrBadName       = errors.New("username: 2-32 chars, lowercase letters, digits, '.', '_' and '-'")
	ErrWeakPassword  = errors.New("password must be at least 12 characters")
	ErrBadRole       = errors.New("role must be owner or editor")
	ErrLastOwner     = errors.New("at least one owner must remain")
	ErrPasswordOnNew = errors.New("a password is required for a new admin")

	namePattern = regexp.MustCompile(`^[a-z0-9][a-z0-9._-]{1,31}$`)
)

type Admin struct {
	Username  string    `json:"username"`
	Role      Role      `json:"role"`
	CreatedAt time.Time `json:"created_at"`
	UpdatedAt time.Time `json:"updated_at"`
}

type record struct {
	Admin
	Salt       []byte `json:"salt"`
	Hash       []byte `json:"hash"`
	Iterations int    `json:"iterations"`
}

type Store struct {
	path   string
	mu     sync.RWMutex
	admins map[string]record
	// Hash compared against when the username does not exist, so a miss costs the
	// same as a wrong password.
	dummy record
}

type fileFormat struct {
	Admins map[string]record `json:"admins"`
}

func Open(path string) (*Store, error) {
	s := &Store{path: path, admins: map[string]record{}}
	s.dummy = newRecord(Admin{}, "dummy-password-for-timing")
	data, err := os.ReadFile(path)
	if errors.Is(err, os.ErrNotExist) {
		return s, nil
	}
	if err != nil {
		return nil, err
	}
	var f fileFormat
	if err := json.Unmarshal(data, &f); err != nil {
		return nil, err
	}
	if f.Admins != nil {
		s.admins = f.Admins
	}
	return s, nil
}

func newRecord(a Admin, password string) record {
	salt := make([]byte, 16)
	if _, err := rand.Read(salt); err != nil {
		panic(err)
	}
	return record{Admin: a, Salt: salt, Hash: derive(password, salt, iterations), Iterations: iterations}
}

func derive(password string, salt []byte, iter int) []byte {
	key, err := pbkdf2.Key(sha256.New, password, salt, iter, keyLen)
	if err != nil {
		panic(err) // only fails for invalid parameters, which are constants here
	}
	return key
}

func (s *Store) Count() int {
	s.mu.RLock()
	defer s.mu.RUnlock()
	return len(s.admins)
}

// Verify returns the admin when username and password match.
func (s *Store) Verify(username, password string) (Admin, bool) {
	s.mu.RLock()
	rec, ok := s.admins[username]
	s.mu.RUnlock()
	if !ok {
		rec = s.dummy
	}
	got := derive(password, rec.Salt, rec.Iterations)
	if subtle.ConstantTimeCompare(got, rec.Hash) != 1 || !ok {
		return Admin{}, false
	}
	return rec.Admin, true
}

func (s *Store) Get(username string) (Admin, error) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	rec, ok := s.admins[username]
	if !ok {
		return Admin{}, ErrNotFound
	}
	return rec.Admin, nil
}

func (s *Store) List() []Admin {
	s.mu.RLock()
	defer s.mu.RUnlock()
	out := make([]Admin, 0, len(s.admins))
	for _, r := range s.admins {
		out = append(out, r.Admin)
	}
	sort.Slice(out, func(i, j int) bool { return out[i].Username < out[j].Username })
	return out
}

// Put creates an admin or updates one. A nil password keeps the current one; an
// empty role keeps the current role (editor for new admins).
func (s *Store) Put(username string, password *string, role Role) (Admin, error) {
	if !namePattern.MatchString(username) {
		return Admin{}, ErrBadName
	}
	if password != nil && len(*password) < MinPasswordLen {
		return Admin{}, ErrWeakPassword
	}
	if role != "" && role != RoleOwner && role != RoleEditor {
		return Admin{}, ErrBadRole
	}

	s.mu.Lock()
	defer s.mu.Unlock()
	now := time.Now().UTC()
	rec, exists := s.admins[username]
	switch {
	case !exists && password == nil:
		return Admin{}, ErrPasswordOnNew
	case !exists:
		if role == "" {
			role = RoleEditor
		}
		rec = newRecord(Admin{Username: username, Role: role, CreatedAt: now}, *password)
	default:
		if password != nil {
			fresh := newRecord(rec.Admin, *password)
			rec.Salt, rec.Hash, rec.Iterations = fresh.Salt, fresh.Hash, fresh.Iterations
		}
		if role != "" {
			if rec.Role == RoleOwner && role != RoleOwner && s.ownersLocked() == 1 {
				return Admin{}, ErrLastOwner
			}
			rec.Role = role
		}
	}
	rec.UpdatedAt = now

	next := s.copyLocked()
	next[username] = rec
	if err := s.persist(next); err != nil {
		return Admin{}, err
	}
	s.admins = next
	return rec.Admin, nil
}

func (s *Store) Delete(username string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	rec, ok := s.admins[username]
	if !ok {
		return ErrNotFound
	}
	if rec.Role == RoleOwner && s.ownersLocked() == 1 {
		return ErrLastOwner
	}
	next := s.copyLocked()
	delete(next, username)
	if err := s.persist(next); err != nil {
		return err
	}
	s.admins = next
	return nil
}

func (s *Store) ownersLocked() int {
	n := 0
	for _, r := range s.admins {
		if r.Role == RoleOwner {
			n++
		}
	}
	return n
}

func (s *Store) copyLocked() map[string]record {
	next := make(map[string]record, len(s.admins)+1)
	for k, v := range s.admins {
		next[k] = v
	}
	return next
}

func (s *Store) persist(admins map[string]record) error {
	data, err := json.MarshalIndent(fileFormat{Admins: admins}, "", "  ")
	if err != nil {
		return err
	}
	if err := os.MkdirAll(filepath.Dir(s.path), 0o700); err != nil {
		return err
	}
	tmp := s.path + ".tmp"
	if err := os.WriteFile(tmp, data, 0o600); err != nil {
		return err
	}
	return os.Rename(tmp, s.path)
}
