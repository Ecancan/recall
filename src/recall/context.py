"""Token-budgeted context builder: delivers only the sentences that answer, nothing else."""
import re
import time

from .store import est_tokens
from .text import groups, norm

SENT_RE = re.compile(r"(?<=[.!?])\s+|\n+")


def _terms(query):
    return {v for g in groups(query) for v in g}


def snippet(text, terms, max_tokens=60):
    """Best-matching sentences of a chunk (original order), clipped to max_tokens."""
    sents = [s.strip(" -*\t") for s in SENT_RE.split(text) if s.strip(" -*\t")]
    if not sents:
        return ""
    scored = []
    for i, s in enumerate(sents):
        words = {norm(w, "tr") for w in re.findall(r"\w+", s.lower())} | {norm(w, "en") for w in re.findall(r"\w+", s.lower())}
        scored.append((len(words & terms), -i, i, s))
    scored.sort(reverse=True)
    picked, used = [], 0
    for hit, _, i, s in scored:
        t = est_tokens(s)
        if used + t > max_tokens and picked:
            continue
        if hit == 0 and picked:
            break
        picked.append((i, s))
        used += t
        if used >= max_tokens:
            break
    out = " ".join(s for _, s in sorted(picked))
    limit = int(max_tokens * 3.6)
    if len(out) > limit:
        out = out[:limit].rsplit(" ", 1)[0] + "…"
    return out


def build(store, query, budget=350, limit=5, project=None, min_coverage=0.5, tool="", header=True):
    """-> (context_text, hits). Empty string when nothing relevant: zero tokens spent."""
    t0 = time.time()
    hits = store.search(query, limit=limit, project=project, min_coverage=min_coverage, tool=tool)
    if not hits:
        return "", []
    terms = _terms(query)
    lines, used, shown = [], est_tokens("Recall:") if header else 0, []
    for h in hits:
        label = h["title"] + (f" › {h['head']}" if h["head"] and h["head"] != h["title"] else "")
        prefix = f"- {label}: "
        room = min(70, budget - used - est_tokens(prefix))
        if room < 12:
            break
        body = snippet(h["text"], terms, room)
        if not body:
            continue
        line = prefix + body
        used += est_tokens(line)
        lines.append(line)
        shown.append(h)
    if not lines:
        return "", []
    text = ("Recall:\n" if header else "") + "\n".join(lines)
    store.log_context(tool, query, shown, est_tokens(text), t0)
    store._touch([h["id"] for h in shown])
    return text, shown
