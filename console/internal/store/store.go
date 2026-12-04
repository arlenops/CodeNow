// Package store keeps site configs in one JSON file.
//
// A console serves a handful of sites and changes rarely, so a file with an
// in-process lock is enough. Swap this package for a database if that changes.
package store

import (
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"sort"
	"sync"
	"time"

	"github.com/arlenops/CodeNow/console/internal/site"
)

var ErrNotFound = errors.New("site not found")

type Record struct {
	Config    site.Config `json:"config"`
	UpdatedAt time.Time   `json:"updated_at"`
}

type Store struct {
	path  string
	mu    sync.RWMutex
	sites map[string]Record
}

type fileFormat struct {
	Sites map[string]Record `json:"sites"`
}

func Open(path string) (*Store, error) {
	s := &Store{path: path, sites: map[string]Record{}}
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
	if f.Sites != nil {
		s.sites = f.Sites
	}
	return s, nil
}

func (s *Store) List() []Record {
	s.mu.RLock()
	defer s.mu.RUnlock()
	out := make([]Record, 0, len(s.sites))
	for _, r := range s.sites {
		out = append(out, r)
	}
	sort.Slice(out, func(i, j int) bool { return out[i].Config.SiteID < out[j].Config.SiteID })
	return out
}

func (s *Store) Get(id string) (Record, error) {
	s.mu.RLock()
	defer s.mu.RUnlock()
	r, ok := s.sites[id]
	if !ok {
		return Record{}, ErrNotFound
	}
	return r, nil
}

// Put validates, bumps the version and persists. The caller's Version is ignored.
func (s *Store) Put(cfg site.Config) (Record, error) {
	cfg.Normalize()
	if err := cfg.Validate(); err != nil {
		return Record{}, err
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	cfg.Version = s.sites[cfg.SiteID].Config.Version + 1
	rec := Record{Config: cfg, UpdatedAt: time.Now().UTC()}
	next := make(map[string]Record, len(s.sites)+1)
	for k, v := range s.sites {
		next[k] = v
	}
	next[cfg.SiteID] = rec
	if err := s.persist(next); err != nil {
		return Record{}, err
	}
	s.sites = next
	return rec, nil
}

func (s *Store) Delete(id string) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	if _, ok := s.sites[id]; !ok {
		return ErrNotFound
	}
	next := make(map[string]Record, len(s.sites))
	for k, v := range s.sites {
		if k != id {
			next[k] = v
		}
	}
	if err := s.persist(next); err != nil {
		return err
	}
	s.sites = next
	return nil
}

func (s *Store) persist(sites map[string]Record) error {
	data, err := json.MarshalIndent(fileFormat{Sites: sites}, "", "  ")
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
