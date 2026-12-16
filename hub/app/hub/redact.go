package hub

import (
	"regexp"
	"strings"
)

// Port of recall/src/privacy.rs redact(). The hub re-redacts everything it
// receives and never trusts the client to have done it. Both implementations
// are checked against testdata/privacy_vectors.json.

const secretKeys = `(?:password|passwd|pwd|parola|şifre|sifre|secret|token|api[_-]?key|apikey|access[_-]?key|private[_-]?key)`

type redactRule struct {
	re  *regexp.Regexp
	rep string
	// keyValue rules emulate Rust's (?![\[<]) lookahead (RE2 has none):
	// placeholders like token=[keep] or key=<value> are left alone.
	keyValue bool
}

var redactRules = []redactRule{
	{re: regexp.MustCompile(`(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?(?:-----END [A-Z ]*PRIVATE KEY-----|\z)`), rep: "[REDACTED:key]"},
	{re: regexp.MustCompile(`\b(?:sk|pk|rk)-[A-Za-z0-9_\-]{16,}`), rep: "[REDACTED:key]"},
	{re: regexp.MustCompile(`\bgh[pousr]_[A-Za-z0-9]{20,}`), rep: "[REDACTED:token]"},
	{re: regexp.MustCompile(`\bgithub_pat_[A-Za-z0-9_]{20,}`), rep: "[REDACTED:token]"},
	{re: regexp.MustCompile(`\bAKIA[0-9A-Z]{16}\b`), rep: "[REDACTED:aws]"},
	{re: regexp.MustCompile(`\bxox[baprs]-[A-Za-z0-9\-]{10,}`), rep: "[REDACTED:token]"},
	{re: regexp.MustCompile(`\bAIza[0-9A-Za-z_\-]{30,}`), rep: "[REDACTED:key]"},
	{re: regexp.MustCompile(`\beyJ[A-Za-z0-9_\-]{8,}\.eyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}`), rep: "[REDACTED:jwt]"},
	{re: regexp.MustCompile(`(?i)\bBearer\s+[A-Za-z0-9._~+/\-]{20,}=*`), rep: "Bearer [REDACTED]"},
	{re: regexp.MustCompile(`(?i)(://[^/\s:@]+:)[^@\s/]+(@)`), rep: "${1}[REDACTED]${2}"},
	// Go's \b is ASCII-only, so "şifre" needs an explicit Unicode boundary.
	{re: regexp.MustCompile(`(?i)(^|[^\p{L}\p{N}_])(` + secretKeys + `)(\s*[:=]\s*)(\S{4,})`), keyValue: true},
}

// Redact returns the cleaned text and how many secrets were replaced.
func Redact(text string) (string, int) {
	n := 0
	for _, r := range redactRules {
		if !r.keyValue {
			if k := len(r.re.FindAllStringIndex(text, -1)); k > 0 {
				text = r.re.ReplaceAllString(text, r.rep)
				n += k
			}
			continue
		}
		text = r.re.ReplaceAllStringFunc(text, func(m string) string {
			g := r.re.FindStringSubmatch(m)
			if strings.HasPrefix(g[4], "[") || strings.HasPrefix(g[4], "<") {
				return m
			}
			n++
			return g[1] + g[2] + g[3] + "[REDACTED]"
		})
	}
	return text, n
}
