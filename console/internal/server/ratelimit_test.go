package server

import (
	"net/http/httptest"
	"testing"
	"time"
)

func TestLoginLimiter(t *testing.T) {
	now := time.Unix(1_000_000, 0)
	l := newLoginLimiter(3, time.Minute)
	l.now = func() time.Time { return now }

	keys := []string{"user:admin", "ip:1.2.3.4"}
	for i := 0; i < 3; i++ {
		if _, blocked := l.blocked(keys...); blocked {
			t.Fatalf("blocked after %d failures", i)
		}
		l.fail(keys...)
	}
	wait, blocked := l.blocked(keys...)
	if !blocked || wait != time.Minute {
		t.Fatalf("want blocked for 1m, got %v %v", wait, blocked)
	}
	// Another IP guessing the same username is blocked too.
	if _, blocked := l.blocked("user:admin", "ip:5.6.7.8"); !blocked {
		t.Fatal("username limit not shared across IPs")
	}
	// The window ends.
	now = now.Add(time.Minute)
	if _, blocked := l.blocked(keys...); blocked {
		t.Fatal("still blocked after the window")
	}
	// A success clears the username count.
	l.fail(keys...)
	l.succeed("admin")
	if w := l.fails["user:admin"]; w != nil {
		t.Fatalf("username count not cleared: %+v", w)
	}
}

func TestClientIP(t *testing.T) {
	r := httptest.NewRequest("POST", "/", nil)
	r.RemoteAddr = "10.0.0.1:5555"
	r.Header.Set("X-Forwarded-For", "6.6.6.6, 203.0.113.9")
	if got := clientIP(r, false); got != "10.0.0.1" {
		t.Fatalf("untrusted: %s", got)
	}
	if got := clientIP(r, true); got != "203.0.113.9" {
		t.Fatalf("trusted: %s", got)
	}
}
