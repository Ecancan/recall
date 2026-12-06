document.addEventListener("DOMContentLoaded", () => {
  if (!document.getElementById("demo")) return;

  const n = {
    full: `# Meeting Notes - Product Sync

## Date: 2024-01-15
## Participants: Alice (PM), Bob (Eng), Charlie (Design)

### Agenda
1. Review Q4 OKR progress
2. Discuss new feature requirements
3. Technical debt assessment
4. Timeline adjustments

### Key Decisions
- Move launch date to March 10th to accommodate additional testing
- Prioritize user feedback integration over new analytics dashboard
- Allocate 15% sprint capacity for technical debt reduction

### Action Items
- [ ] Alice: Finalize user research plan by Friday
- [ ] Bob: Update architecture diagrams with new endpoints
- [ ] Charlie: Create high-fidelity prototypes for user testing

### Technical Details
The new authentication layer needs to support OAuth2.0 and SAML 2.0.
Performance benchmarks show average response time should be under 200ms
for 95th percentile. Database migration scheduled for next sprint requires
downtime window of 2 hours.

### Next Steps
Schedule follow-up meeting in two weeks to review prototype feedback
and adjust roadmap accordingly.`,
    compact: `Product Sync meeting:
• Launch moved to Mar 10
• Prioritize user feedback over analytics
• 15% sprint for tech debt

Actions:
• Alice: user research by Fri
• Bob: architecture diagrams
• Charlie: prototypes

Tech: OAuth2+SAML auth, <200ms response`
  };

  const s = document.getElementById("full-text"),
    a = document.getElementById("compact-text");
  if (s && a) {
    s.textContent = n.full;
    a.textContent = n.compact;
  }
  const y = n.full.length,
    u = n.compact.length,
    x = Math.round((1 - u / y) * 100),
    m = document.getElementById("char-count"),
    h = document.getElementById("reduction-percent");
  if (m) m.textContent = u.toString();
  if (h) h.textContent = `${x}%`;

  const g = document.getElementById("btn-full"),
    E = document.getElementById("btn-compact"),
    w = document.getElementById("full-content"),
    M = document.getElementById("compact-content");
  function p(t: string) {
    if (g) g.classList.toggle("active", t === "full");
    if (E) E.classList.toggle("active", t === "compact");
    if (w) w.classList.toggle("active", t === "full");
    if (M) M.classList.toggle("active", t === "compact");
    if (t === "full") {
      if (m) m.textContent = y.toString();
      if (h) h.textContent = "0%";
    } else {
      if (m) m.textContent = u.toString();
      if (h) h.textContent = `${x}%`;
    }
    const e = document.getElementById("search-input") as HTMLInputElement;
    if (e && e.value.trim()) L(e.value.trim(), t);
  }
  g?.addEventListener("click", () => p("full"));
  E?.addEventListener("click", () => p("compact"));

  const i = document.getElementById("search-input") as HTMLInputElement,
    l = document.getElementById("search-results"),
    C = document.getElementById("results-list"),
    A = document.getElementById("results-count"),
    r = document.getElementById("no-match"),
    v = document.getElementById("clear-search");

  function B(t: string, e: string) {
    const c = new RegExp(`(${e})`, "gi");
    return t.replace(c, '<mark class="result-match">$1</mark>');
  }
  function L(t: string, e: "full" | "compact" = "compact") {
    const c = e === "full" ? n.full : n.compact,
      T = new RegExp(t, "gi"),
      d = [...c.matchAll(T)];
    if (d.length > 0) {
      if (l) l.hidden = false;
      if (r) r.hidden = true;
      if (A) A.textContent = `${d.length} match${d.length !== 1 ? "es" : ""}`;
      if (C) C.innerHTML = "";
      d.forEach((o) => {
        const S = Math.max(0, o.index - 20),
          P = Math.min(c.length, o.index! + o[0].length + 20),
          D = c.substring(S, P),
          $ = B(D, t),
          f = document.createElement("div");
        f.className = "result-item";
        f.innerHTML = `...${$}...`;
        C?.appendChild(f);
      });
      const b = e === "full" ? s : a,
        k = B(c, t);
      if (b) b.innerHTML = k;
      setTimeout(() => {
        b?.querySelectorAll("mark").forEach((o) => {
          o.classList.add("highlight");
        });
      }, 100);
    } else {
      if (l) l.hidden = true;
      if (r) r.hidden = false;
      if (s) s.textContent = n.full;
      if (a) a.textContent = n.compact;
    }
  }
  function I() {
    if (i) i.value = "";
    if (l) l.hidden = true;
    if (r) r.hidden = true;
    if (s) s.textContent = n.full;
    if (a) a.textContent = n.compact;
  }
  i?.addEventListener("input", (t) => {
    const e = (t.target as HTMLInputElement).value.trim();
    if (e) {
      const c = g?.classList.contains("active") ? "full" : "compact";
      L(e, c);
    } else I();
  });
  v?.addEventListener("click", I);
  p("compact");
});