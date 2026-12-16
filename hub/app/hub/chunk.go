package hub

import (
	"regexp"
	"strings"
	"unicode"
)

// ChunkWords matches local Recall's CHUNK_WORDS.
const ChunkWords = 90

type Chunk struct {
	N    int
	Head string
	Text string
}

var (
	paraRe    = regexp.MustCompile(`\n\s*\n`)
	headingRe = regexp.MustCompile(`^#{1,6}\s+(.*)`)
	titleRe   = regexp.MustCompile(`(?m)^#\s+(.+)$`)
	mdNoise   = regexp.MustCompile("\\*\\*|__|`")
	tableSep  = regexp.MustCompile(`(?m)^\s*\|?\s*:?-{2,}.*$\n?`)
)

// cleanMD drops the markdown noise that would pollute snippets and terms.
func cleanMD(s string) string {
	s = tableSep.ReplaceAllString(s, "")
	s = mdNoise.ReplaceAllString(s, "")
	var b strings.Builder
	for _, line := range strings.Split(s, "\n") {
		t := strings.TrimSpace(line)
		if strings.HasPrefix(t, "|") && strings.HasSuffix(t, "|") && len(t) > 1 {
			cells := strings.Split(strings.Trim(t, "|"), "|")
			for i := range cells {
				cells[i] = strings.TrimSpace(cells[i])
			}
			line = strings.Join(cells, "; ")
		}
		b.WriteString(line)
		b.WriteByte('\n')
	}
	return strings.TrimRight(b.String(), "\n")
}

// splitSentences splits after .!? + whitespace, and at newlines.
func splitSentences(s string) []string {
	var out []string
	start := 0
	rs := []rune(s)
	pos := 0 // byte offset of rs[i]
	for i := 0; i < len(rs); i++ {
		c := rs[i]
		if (c == '\n') || (i > 0 && strings.ContainsRune(".!?", rs[i-1]) && unicode.IsSpace(c)) {
			out = append(out, s[start:pos])
			j, p := i, pos
			if c == '\n' {
				j, p = i+1, pos+1
			} else {
				for j < len(rs) && unicode.IsSpace(rs[j]) {
					p += len(string(rs[j]))
					j++
				}
			}
			start = p
			pos = p
			i = j - 1
			continue
		}
		pos += len(string(c))
	}
	return append(out, s[start:])
}

// SplitChunks is a port of split_chunks: paragraph-aware, ~ChunkWords words,
// each chunk tagged with the nearest markdown heading.
func SplitChunks(text string) []Chunk {
	var out []Chunk
	head := ""
	var buf []string
	count := 0
	flush := func() {
		if len(buf) > 0 {
			if t := strings.TrimSpace(strings.Join(buf, "\n")); t != "" {
				out = append(out, Chunk{N: len(out), Head: head, Text: t})
			}
		}
		buf, count = nil, 0
	}
	for _, para := range paraRe.Split(cleanMD(text), -1) {
		para = strings.TrimSpace(para)
		if para == "" {
			continue
		}
		if m := headingRe.FindStringSubmatchIndex(para); m != nil {
			flush()
			head = strings.TrimSpace(para[m[2]:m[3]])
			if nl := strings.IndexByte(head, '\n'); nl >= 0 { // heading line only
				head = strings.TrimSpace(head[:nl])
			}
			para = strings.TrimSpace(para[len(strings.SplitN(para, "\n", 2)[0]):])
			if para == "" {
				continue
			}
		}
		n := len(strings.Fields(para))
		if float64(n) > ChunkWords*1.6 {
			flush()
			var cur []string
			c := 0
			for _, s := range splitSentences(para) {
				k := len(strings.Fields(s))
				if c+k > ChunkWords && len(cur) > 0 {
					buf = cur
					flush()
					cur, c = nil, 0
				}
				cur = append(cur, s)
				c += k
			}
			buf = cur
			flush()
			continue
		}
		if count+n > ChunkWords && len(buf) > 0 {
			flush()
		}
		buf = append(buf, para)
		count += n
	}
	flush()
	return out
}

// TitleOf picks a title: first "# heading", else the first 8 words.
func TitleOf(text string) string {
	if m := titleRe.FindStringSubmatch(text); m != nil {
		return strings.TrimSpace(m[1])
	}
	f := strings.Fields(text)
	if len(f) > 8 {
		f = f[:8]
	}
	return strings.Join(f, " ")
}
