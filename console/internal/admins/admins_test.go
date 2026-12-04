package admins

import (
	"path/filepath"
	"testing"
)

func TestPutVerifyPersist(t *testing.T) {
	path := filepath.Join(t.TempDir(), "admins.json")
	s, err := Open(path)
	if err != nil {
		t.Fatal(err)
	}
	pw := "first-password"
	if _, err := s.Put("root", &pw, RoleOwner); err != nil {
		t.Fatal(err)
	}
	if _, ok := s.Verify("root", "wrong-password"); ok {
		t.Fatal("wrong password accepted")
	}
	if _, ok := s.Verify("nobody", pw); ok {
		t.Fatal("unknown user accepted")
	}

	// Reopen from disk.
	s2, err := Open(path)
	if err != nil {
		t.Fatal(err)
	}
	a, ok := s2.Verify("root", pw)
	if !ok || a.Role != RoleOwner {
		t.Fatalf("verify after reopen: %v %v", a, ok)
	}

	// Role-only update keeps the password.
	if _, err := s2.Put("ed", &pw, ""); err != nil {
		t.Fatal(err)
	}
	if _, err := s2.Put("ed", nil, RoleOwner); err != nil {
		t.Fatal(err)
	}
	if a, ok := s2.Verify("ed", pw); !ok || a.Role != RoleOwner {
		t.Fatalf("role update lost password or role: %v %v", a, ok)
	}
}

func TestValidation(t *testing.T) {
	s, _ := Open(filepath.Join(t.TempDir(), "admins.json"))
	short := "short"
	good := "long-enough-password"
	cases := []struct {
		name string
		pw   *string
		role Role
		want error
	}{
		{"Bad Name", &good, "", ErrBadName},
		{"carol", &short, "", ErrWeakPassword},
		{"carol", &good, "root", ErrBadRole},
		{"carol", nil, "", ErrPasswordOnNew},
	}
	for _, c := range cases {
		if _, err := s.Put(c.name, c.pw, c.role); err != c.want {
			t.Errorf("Put(%q): got %v, want %v", c.name, err, c.want)
		}
	}
	// New admins default to editor.
	a, err := s.Put("carol", &good, "")
	if err != nil || a.Role != RoleEditor {
		t.Fatalf("default role: %v %v", a, err)
	}
	if err := s.Delete("carol"); err != nil {
		t.Fatal(err)
	}
	if err := s.Delete("carol"); err != ErrNotFound {
		t.Fatalf("delete missing: %v", err)
	}
}

func TestLastOwnerGuard(t *testing.T) {
	s, _ := Open(filepath.Join(t.TempDir(), "admins.json"))
	pw := "long-enough-password"
	if _, err := s.Put("alpha", &pw, RoleOwner); err != nil {
		t.Fatal(err)
	}
	if err := s.Delete("alpha"); err != ErrLastOwner {
		t.Fatalf("delete last owner: %v", err)
	}
	if _, err := s.Put("alpha", nil, RoleEditor); err != ErrLastOwner {
		t.Fatalf("demote last owner: %v", err)
	}
	if _, err := s.Put("bravo", &pw, RoleOwner); err != nil {
		t.Fatal(err)
	}
	if err := s.Delete("alpha"); err != nil {
		t.Fatalf("delete with another owner: %v", err)
	}
}
