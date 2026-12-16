package hub

import (
	"math"
	"strings"
)

// BM25 scoring used by the postgres "tsvector" driver, where Postgres only
// supplies candidates (ts_rank is not BM25). Constants match FTS5's bm25().
const (
	bm25K1 = 1.2
	bm25B  = 0.75
)

// Corpus statistics for one field.
type FieldStats struct {
	N      int            // documents (chunks) in scope
	AvgLen float64        // average field length in terms
	DF     map[string]int // documents containing each term
}

// BM25 scores one field. terms are the query terms; doc is the field's
// space-separated index terms.
func BM25(terms []string, doc string, st FieldStats) float64 {
	if st.N == 0 {
		return 0
	}
	words := strings.Fields(doc)
	tf := map[string]int{}
	for _, w := range words {
		tf[w]++
	}
	avg := st.AvgLen
	if avg <= 0 {
		avg = 1
	}
	dl := float64(len(words))
	score := 0.0
	for _, t := range terms {
		f := float64(tf[t])
		if f == 0 {
			continue
		}
		df := float64(st.DF[t])
		// FTS5 form: idf can't go negative for very common terms.
		idf := math.Log((float64(st.N) - df + 0.5) / (df + 0.5))
		if idf < 1e-6 {
			idf = 1e-6
		}
		score += idf * (f * (bm25K1 + 1)) / (f + bm25K1*(1-bm25B+bm25B*dl/avg))
	}
	return score
}
