package hub

import (
	"encoding/json"
	"os"
	"reflect"
	"strings"
	"testing"
)

func TestPrivacyVectors(t *testing.T) {
	raw, err := os.ReadFile("../../testdata/privacy_vectors.json")
	if err != nil {
		t.Fatal(err)
	}
	var vs []struct {
		In, Out string
		N       int
	}
	if err := json.Unmarshal(raw, &vs); err != nil {
		t.Fatal(err)
	}
	for _, v := range vs {
		got, n := Redact(v.In)
		if got != v.Out || n != v.N {
			t.Errorf("Redact(%q)\n got %q (%d)\nwant %q (%d)", v.In, got, n, v.Out, v.N)
		}
	}
}

func TestTextMatchesLocalRecall(t *testing.T) {
	// Expectations taken from recall/src/text.rs tests and behavior.
	if got := Fold("ışık Çağrı"); got != "isik Cagri" {
		t.Errorf("Fold = %q", got)
	}
	if got := Norm("ışıkları", "tr"); got != "isik" {
		t.Errorf("Norm tr = %q", got)
	}
	if got := Norm("deployments", "en"); got != "deployment" {
		t.Errorf("Norm en = %q", got)
	}
	if got := Detect("bu bir deneme ve test"); got != "tr" {
		t.Errorf("Detect = %q", got)
	}
	if got := Tokenize("The router is restarting", "en"); !reflect.DeepEqual(got, []string{"router", "restart"}) {
		t.Errorf("Tokenize = %v", got)
	}
	if got := Variants("ve"); got != nil {
		t.Errorf("stopword variants = %v", got)
	}
}

func TestChunks(t *testing.T) {
	c := SplitChunks("# Title\n\nHello **world**.\n\n| a | b |\n|---|---|\n| 1 | 2 |")
	if len(c) != 1 || c[0].Head != "Title" || !strings.Contains(c[0].Text, "Hello world.") || !strings.Contains(c[0].Text, "a; b") {
		t.Fatalf("chunks = %#v", c)
	}
	long := strings.Repeat("Some words here. ", 120)
	if n := len(SplitChunks(long)); n < 3 {
		t.Errorf("long text gave %d chunks", n)
	}
}

func TestQueryRendering(t *testing.T) {
	cases := []struct{ q, fts, tsq string }{
		// TR suffix stripping adds a variant, exactly like local Recall.
		{"routewise", `("routewis" OR "routewise")`, `('routewis' | 'routewise')`},
		{"isik hata", `(("isik") AND ("hata"))`, `(('isik') & ('hata'))`},
		{"a1 OR b1", `(("a1") OR ("b1"))`, `(('a1') | ('b1'))`},
		{"deploy* NOT test", `((("deploy"*)) NOT ("test"))`, `(('deploy':*) & !('test'))`},
		{`"server restart"`, `("server restart")`, `(('server' <-> 'restart'))`},
	}
	for _, c := range cases {
		q, err := ParseQuery(c.q)
		if err != nil {
			t.Fatalf("%q: %v", c.q, err)
		}
		if got := RenderFTS5(q.Root); got != c.fts {
			t.Errorf("FTS5(%q) = %s, want %s", c.q, got, c.fts)
		}
		if got := RenderTSQuery(q.Root); got != c.tsq {
			t.Errorf("tsquery(%q) = %s, want %s", c.q, got, c.tsq)
		}
	}
	q, _ := ParseQuery("isik hata")
	if !q.Plain || q.Relaxed == nil {
		t.Error("plain multi-word query should have a relaxed OR form")
	}
	for _, bad := range []string{`"open`, "NOT x", "(a", "a)", "ve ile"} {
		if _, err := ParseQuery(bad); err == nil {
			t.Errorf("ParseQuery(%q) should fail", bad)
		}
	}
}
