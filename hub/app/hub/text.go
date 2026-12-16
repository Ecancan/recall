// Package hub is the framework-independent core of recall-hub: text analysis,
// query parsing, redaction, storage drivers and the publish/search service.
// The Goravel layer (controllers, middleware, MCP, artisan) only calls into it.
package hub

import (
	"regexp"
	"sort"
	"strings"
	"unicode"
	"unicode/utf8"

	"golang.org/x/text/unicode/norm"
)

// Port of recall/src/text.rs. Index terms must match what local Recall would
// produce so the same query words find the same notes on both sides.
//
// One deliberate difference: words split on '_' (Rust \w keeps it). Every
// backend here (FTS5 unicode61, Postgres 'simple' parser, Tantivy) splits on
// it anyway, so splitting up front keeps the three drivers consistent.
var wordRe = regexp.MustCompile(`[\p{L}\p{M}\p{Nd}]+`)

const trChars = "çğıöşüÇĞİÖŞÜ"

var (
	trHint = set("ve ile bir bu şu da de ki mi için ama nasıl gibi daha çok olarak var yok icin nasil degil bunu neden")
	enHint = set("the and that for with this but not is are was how what of to in it you have")
	stopTR = set("ve ile bir bu şu su o da de ki mi mu mı mü için icin ama gibi daha çok cok olan olarak ne her ya veya ben sen biz siz onlar bana benim nasıl nasil neden hangi")
	stopEN = set("the a an and or that for with this but not is are was were be to of in on at it as by i me my you we do does did what which how please about")
	trSuf  = sortedByLen(strings.Fields(`lerinden larından lerinde larında lerini larını larının lerinin
leri ları ler lar ının inin unun ünün nın nin nun nün dan den tan ten da de ta te ımız imiz
sı si su sü ya ye yla yle la le ması mesi ın in un ün ı i u ü a e`))
	enSuf = []string{"ingly", "ations", "ation", "ings", "ing", "edly", "ies", "ed", "es", "ly", "s"}
)

func set(s string) map[string]bool {
	m := map[string]bool{}
	for _, w := range strings.Fields(s) {
		m[w] = true
	}
	return m
}

// Stable sort, longest first (matches Python sorted(key=len, reverse=True)).
func sortedByLen(in []string) []string {
	sort.SliceStable(in, func(i, j int) bool { return utf8.RuneCountInString(in[i]) > utf8.RuneCountInString(in[j]) })
	return in
}

func isStop(w string) bool { return stopTR[w] || stopEN[w] }

func lower(s string) string { return strings.ToLower(s) }

// trLower lowercases with Turkish dotted/dotless I rules.
func trLower(s string) string {
	return strings.ToLower(strings.NewReplacer("İ", "i", "I", "ı").Replace(s))
}

var foldMap = map[rune]rune{'ç': 'c', 'ğ': 'g', 'ı': 'i', 'ö': 'o', 'ş': 's', 'ü': 'u', 'â': 'a', 'î': 'i', 'û': 'u'}

// Fold removes Turkish letters and combining marks: "ışık" -> "isik".
func Fold(s string) string {
	var b strings.Builder
	for _, r := range s {
		if m, ok := foldMap[r]; ok {
			r = m
		}
		b.WriteRune(r)
	}
	var out strings.Builder
	for _, r := range norm.NFKD.String(b.String()) {
		if !unicode.Is(unicode.Mn, r) {
			out.WriteRune(r)
		}
	}
	return out.String()
}

// Detect returns "tr", "en" or "xx" (other) for a text sample.
func Detect(text string) string {
	sample := text
	if utf8.RuneCountInString(sample) > 400 {
		sample = string([]rune(sample)[:400])
	}
	if strings.ContainsAny(sample, trChars) {
		return "tr"
	}
	words := wordRe.FindAllString(sample, -1)
	tr, en, ascii := 0, 0, true
	for _, w := range words {
		w = lower(w)
		if trHint[w] {
			tr++
		}
		if enHint[w] {
			en++
		}
		for _, r := range w {
			if r > unicode.MaxASCII {
				ascii = false
			}
		}
	}
	switch {
	case tr > en:
		return "tr"
	case en > tr:
		return "en"
	case len(words) > 0 && !ascii:
		return "xx"
	}
	return "en"
}

func stripSuffix(w string, sufs []string) string {
	wl := utf8.RuneCountInString(w)
	for _, s := range sufs {
		sl := utf8.RuneCountInString(s)
		min := 3
		if sl == 1 {
			min = 4
		}
		if wl >= sl+min && strings.HasSuffix(w, s) {
			return w[:len(w)-len(s)]
		}
	}
	return w
}

// Norm maps one word to its index term for a language.
func Norm(word, lang string) string {
	switch lang {
	case "tr":
		return Fold(stripSuffix(trLower(word), trSuf))
	case "en":
		return Fold(stripSuffix(lower(word), enSuf))
	}
	return norm.NFC.String(lower(word))
}

// Tokenize turns text into index terms (stopwords and 1-letter words dropped).
func Tokenize(text, lang string) []string {
	if lang == "" || lang == "auto" {
		lang = Detect(text)
	}
	low := lower(text)
	var stop map[string]bool
	switch lang {
	case "tr":
		low, stop = trLower(text), stopTR
	case "en":
		stop = stopEN
	}
	var out []string
	for _, w := range wordRe.FindAllString(low, -1) {
		if utf8.RuneCountInString(w) < 2 || stop[w] {
			continue
		}
		if t := Norm(w, lang); t != "" {
			out = append(out, t)
		}
	}
	return out
}

// Variants returns the TR/EN/generic index terms one query word may match.
// nil means the word is a stopword or too short.
func Variants(w string) []string {
	if utf8.RuneCountInString(w) < 2 || isStop(lower(w)) || isStop(trLower(w)) {
		return nil
	}
	return dedupe([]string{Norm(w, "tr"), Norm(w, "en"), Norm(w, "xx")})
}

// PrefixVariants is used for `word*`: suffix stripping would change the prefix,
// so only lowercase + fold.
func PrefixVariants(w string) []string {
	return dedupe([]string{Fold(trLower(w)), Fold(lower(w)), norm.NFC.String(lower(w))})
}

func dedupe(in []string) []string {
	seen := map[string]bool{}
	var out []string
	for _, s := range in {
		if s != "" && !seen[s] {
			seen[s] = true
			out = append(out, s)
		}
	}
	return out
}
