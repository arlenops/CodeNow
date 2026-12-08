package server

import (
	"net"
	"net/http"
	"strings"
	"sync"
	"time"
)

// loginLimiter counts failed logins per key (username and client IP) in a fixed
// window. Once a key reaches the limit, logins for it are refused until the window
// ends, even with the right password, so guessing cannot continue in parallel.
type loginLimiter struct {
	mu     sync.Mutex
	limit  int
	window time.Duration
	now    func() time.Time
	fails  map[string]*failWindow
}

type failWindow struct {
	count int
	start time.Time
}

func newLoginLimiter(limit int, window time.Duration) *loginLimiter {
	return &loginLimiter{limit: limit, window: window, now: time.Now, fails: map[string]*failWindow{}}
}

// blocked reports whether any key is over the limit, and for how long.
func (l *loginLimiter) blocked(keys ...string) (time.Duration, bool) {
	l.mu.Lock()
	defer l.mu.Unlock()
	now := l.now()
	for _, k := range keys {
		w, ok := l.fails[k]
		if !ok {
			continue
		}
		if now.Sub(w.start) >= l.window {
			delete(l.fails, k)
			continue
		}
		if w.count >= l.limit {
			return w.start.Add(l.window).Sub(now), true
		}
	}
	return 0, false
}

func (l *loginLimiter) fail(keys ...string) {
	l.mu.Lock()
	defer l.mu.Unlock()
	now := l.now()
	for _, k := range keys {
		w, ok := l.fails[k]
		if !ok || now.Sub(w.start) >= l.window {
			w = &failWindow{start: now}
			l.fails[k] = w
		}
		w.count++
	}
	// Keep memory bounded: drop expired windows once the map grows.
	if len(l.fails) > 10_000 {
		for k, w := range l.fails {
			if now.Sub(w.start) >= l.window {
				delete(l.fails, k)
			}
		}
	}
}

func (l *loginLimiter) succeed(username string) {
	l.mu.Lock()
	defer l.mu.Unlock()
	delete(l.fails, "user:"+username)
}

// clientIP is the TCP peer. X-Forwarded-For is only used when the console was told
// it runs behind a reverse proxy, since anyone can send that header.
func clientIP(r *http.Request, trustProxy bool) string {
	if trustProxy {
		if fwd := r.Header.Get("X-Forwarded-For"); fwd != "" {
			for i := len(fwd) - 1; i >= 0; i-- {
				if fwd[i] == ',' {
					fwd = fwd[i+1:]
					break
				}
			}
			if ip := net.ParseIP(strings.TrimSpace(fwd)); ip != nil {
				return ip.String()
			}
		}
	}
	host, _, err := net.SplitHostPort(r.RemoteAddr)
	if err != nil {
		return r.RemoteAddr
	}
	return host
}
