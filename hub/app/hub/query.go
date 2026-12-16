package hub

import (
	"errors"
	"fmt"
	"strings"
	"unicode"
)

// Queries use FTS5 syntax on every driver:
//
//	isik hata            all words (falls back to any word if nothing matches)
//	"exact phrase"       phrase
//	routew*              prefix
//	a OR b, a AND b      boolean
//	a NOT b              exclusion
//	(a OR b) NOT c       grouping
//
// Words are expanded to their TR/EN/generic index terms, the same as local
// Recall, so "ışıklar" finds notes indexed as "isik".

type Node interface{ isNode() }

// Term matches any of its variants (already normalized index terms).
type Term struct {
	Variants []string
	Prefix   bool
}

// Phrase matches any of its alternatives; each alternative is a term sequence.
type Phrase struct{ Alts [][]string }

type And struct {
	Pos []Node
	Neg []Node
}

type Or struct{ Any []Node }

func (Term) isNode()   {}
func (Phrase) isNode() {}
func (And) isNode()    {}
func (Or) isNode()     {}

// Query is a parsed search query.
type Query struct {
	Root Node
	// Plain is true when the user typed bare words only; the search may then
	// relax AND to OR if the strict form finds nothing.
	Plain bool
	// Relaxed is the OR form of a plain multi-word query (nil otherwise).
	Relaxed Node
}

var ErrEmptyQuery = errors.New("query has no searchable words")

type qtok struct {
	kind string // word, phrase, op, lp, rp
	val  string
}

func lex(s string) ([]qtok, error) {
	var out []qtok
	rs := []rune(s)
	for i := 0; i < len(rs); {
		c := rs[i]
		switch {
		case unicode.IsSpace(c):
			i++
		case c == '(':
			out = append(out, qtok{kind: "lp"})
			i++
		case c == ')':
			out = append(out, qtok{kind: "rp"})
			i++
		case c == '"':
			j := i + 1
			for j < len(rs) && rs[j] != '"' {
				j++
			}
			if j >= len(rs) {
				return nil, errors.New("unterminated quote")
			}
			out = append(out, qtok{kind: "phrase", val: string(rs[i+1 : j])})
			i = j + 1
		default:
			j := i
			for j < len(rs) && !unicode.IsSpace(rs[j]) && rs[j] != '(' && rs[j] != ')' && rs[j] != '"' {
				j++
			}
			w := string(rs[i:j])
			if w == "AND" || w == "OR" || w == "NOT" {
				out = append(out, qtok{kind: "op", val: w})
			} else {
				out = append(out, qtok{kind: "word", val: w})
			}
			i = j
		}
	}
	return out, nil
}

type parser struct {
	toks []qtok
	pos  int
}

func (p *parser) peek() *qtok {
	if p.pos < len(p.toks) {
		return &p.toks[p.pos]
	}
	return nil
}

// or := and ("OR" and)*
func (p *parser) parseOr() (Node, error) {
	var any []Node
	for {
		n, err := p.parseAnd()
		if err != nil {
			return nil, err
		}
		if n != nil {
			any = append(any, n)
		}
		if t := p.peek(); t != nil && t.kind == "op" && t.val == "OR" {
			p.pos++
			continue
		}
		break
	}
	switch len(any) {
	case 0:
		return nil, nil
	case 1:
		return any[0], nil
	}
	return Or{Any: any}, nil
}

// and := unary (["AND"] unary | "NOT" unary)*
func (p *parser) parseAnd() (Node, error) {
	var a And
	neg := false
	for {
		t := p.peek()
		if t == nil || t.kind == "rp" || (t.kind == "op" && t.val == "OR") {
			break
		}
		if t.kind == "op" {
			p.pos++
			if t.val == "NOT" {
				neg = true
			}
			continue
		}
		n, err := p.parseUnary()
		if err != nil {
			return nil, err
		}
		if n != nil {
			if neg {
				a.Neg = append(a.Neg, n)
			} else {
				a.Pos = append(a.Pos, n)
			}
		}
		neg = false
	}
	if len(a.Pos) == 0 && len(a.Neg) > 0 {
		return nil, errors.New("NOT needs a positive term before it")
	}
	if len(a.Pos) == 1 && len(a.Neg) == 0 {
		return a.Pos[0], nil
	}
	if len(a.Pos) == 0 {
		return nil, nil
	}
	return a, nil
}

func (p *parser) parseUnary() (Node, error) {
	t := p.peek()
	p.pos++
	switch t.kind {
	case "lp":
		n, err := p.parseOr()
		if err != nil {
			return nil, err
		}
		if r := p.peek(); r == nil || r.kind != "rp" {
			return nil, errors.New("missing )")
		}
		p.pos++
		return n, nil
	case "phrase":
		return phraseNode(t.val), nil
	case "word":
		return wordNode(t.val), nil
	}
	return nil, fmt.Errorf("unexpected %q", t.val)
}

// wordNode handles one bare token; punctuation inside it ("foo-bar") splits
// into several words that must all match, like FTS5's tokenizer would.
func wordNode(w string) Node {
	prefix := strings.HasSuffix(w, "*")
	parts := wordRe.FindAllString(strings.TrimSuffix(w, "*"), -1)
	var terms []Node
	for i, part := range parts {
		if prefix && i == len(parts)-1 {
			terms = append(terms, Term{Variants: PrefixVariants(part), Prefix: true})
		} else if v := Variants(part); v != nil {
			terms = append(terms, Term{Variants: v})
		}
	}
	switch len(terms) {
	case 0:
		return nil
	case 1:
		return terms[0]
	}
	return And{Pos: terms}
}

func phraseNode(s string) Node {
	var alts [][]string
	seen := map[string]bool{}
	for _, lang := range []string{"tr", "en", "xx"} {
		toks := Tokenize(s, lang)
		key := strings.Join(toks, " ")
		if len(toks) == 0 || seen[key] {
			continue
		}
		seen[key] = true
		alts = append(alts, toks)
	}
	if len(alts) == 0 {
		return nil
	}
	if len(alts[0]) == 1 && len(alts) >= 1 { // one-word phrase is just a term
		var v []string
		for _, a := range alts {
			v = append(v, a...)
		}
		return Term{Variants: dedupe(v)}
	}
	return Phrase{Alts: alts}
}

// ParseQuery parses FTS5-style syntax into a backend-neutral tree.
func ParseQuery(s string) (*Query, error) {
	toks, err := lex(s)
	if err != nil {
		return nil, err
	}
	p := &parser{toks: toks}
	root, err := p.parseOr()
	if err != nil {
		return nil, err
	}
	if p.pos < len(p.toks) {
		return nil, errors.New("unbalanced )")
	}
	if root == nil {
		return nil, ErrEmptyQuery
	}
	q := &Query{Root: root, Plain: true}
	for _, t := range toks {
		if t.kind != "word" || strings.HasSuffix(t.val, "*") {
			q.Plain = false
		}
	}
	if a, ok := root.(And); ok && q.Plain && len(a.Neg) == 0 && len(a.Pos) > 1 {
		q.Relaxed = Or{Any: a.Pos}
	}
	return q, nil
}

// Terms lists every positive index term (for BM25 statistics and snippets).
func Terms(n Node) []string {
	var out []string
	var walk func(Node)
	walk = func(n Node) {
		switch x := n.(type) {
		case Term:
			if !x.Prefix {
				out = append(out, x.Variants...)
			}
		case Phrase:
			for _, a := range x.Alts {
				out = append(out, a...)
			}
		case And:
			for _, c := range x.Pos {
				walk(c)
			}
		case Or:
			for _, c := range x.Any {
				walk(c)
			}
		}
	}
	walk(n)
	return dedupe(out)
}

// ---- FTS5 rendering (sqlite driver) ----

func fts5Quote(t string) string { return `"` + strings.ReplaceAll(t, `"`, `""`) + `"` }

// RenderFTS5 renders a MATCH expression over the pre-tokenized title/body columns.
func RenderFTS5(n Node) string {
	switch x := n.(type) {
	case Term:
		parts := make([]string, len(x.Variants))
		for i, v := range x.Variants {
			parts[i] = fts5Quote(v)
			if x.Prefix {
				parts[i] += "*"
			}
		}
		return "(" + strings.Join(parts, " OR ") + ")"
	case Phrase:
		parts := make([]string, len(x.Alts))
		for i, a := range x.Alts {
			parts[i] = fts5Quote(strings.Join(a, " "))
		}
		return "(" + strings.Join(parts, " OR ") + ")"
	case And:
		pos := make([]string, len(x.Pos))
		for i, c := range x.Pos {
			pos[i] = RenderFTS5(c)
		}
		s := "(" + strings.Join(pos, " AND ") + ")"
		for _, c := range x.Neg {
			s = "(" + s + " NOT " + RenderFTS5(c) + ")"
		}
		return s
	case Or:
		parts := make([]string, len(x.Any))
		for i, c := range x.Any {
			parts[i] = RenderFTS5(c)
		}
		return "(" + strings.Join(parts, " OR ") + ")"
	}
	return ""
}

// ---- tsquery rendering (postgres fallback driver) ----

// tsLexeme quotes a term as a literal tsquery lexeme. Terms contain only
// letters/marks/digits, but quote anyway so nothing is parsed as an operator.
func tsLexeme(t string) string { return "'" + strings.ReplaceAll(t, "'", "''") + "'" }

// RenderTSQuery renders text for a `::tsquery` cast (lexemes are not re-parsed,
// they must equal what to_tsvector('simple', terms) stored).
func RenderTSQuery(n Node) string {
	switch x := n.(type) {
	case Term:
		parts := make([]string, len(x.Variants))
		for i, v := range x.Variants {
			parts[i] = tsLexeme(v)
			if x.Prefix {
				parts[i] += ":*"
			}
		}
		return "(" + strings.Join(parts, " | ") + ")"
	case Phrase:
		parts := make([]string, len(x.Alts))
		for i, a := range x.Alts {
			ls := make([]string, len(a))
			for j, t := range a {
				ls[j] = tsLexeme(t)
			}
			parts[i] = "(" + strings.Join(ls, " <-> ") + ")"
		}
		return "(" + strings.Join(parts, " | ") + ")"
	case And:
		parts := make([]string, 0, len(x.Pos)+len(x.Neg))
		for _, c := range x.Pos {
			parts = append(parts, RenderTSQuery(c))
		}
		for _, c := range x.Neg {
			parts = append(parts, "!"+RenderTSQuery(c))
		}
		return "(" + strings.Join(parts, " & ") + ")"
	case Or:
		parts := make([]string, len(x.Any))
		for i, c := range x.Any {
			parts[i] = RenderTSQuery(c)
		}
		return "(" + strings.Join(parts, " | ") + ")"
	}
	return ""
}
