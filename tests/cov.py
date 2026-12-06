"""Stdlib line coverage for src/recall (no pip needed).  Run: python3 tests/cov.py
Runs every test in-process, traces executed lines (threads too), reports missed lines per file."""
import os
import sys
import threading
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "src" / "recall"
sys.path.insert(0, str(ROOT / "src"))
sys.path.insert(0, str(ROOT / "tests"))
hit = {}


def tracer(frame, event, arg):
    f = frame.f_code.co_filename
    if not f.startswith(str(SRC)):
        return None
    def local(fr, ev, a):
        if ev == "line":
            hit.setdefault(f, set()).add(fr.f_lineno)
        return local
    hit.setdefault(f, set()).add(frame.f_lineno)
    return local


def executable(path):
    lines = set()
    def walk(co):
        for _, _, ln in co.co_lines():
            if ln:
                lines.add(ln)
        for c in co.co_consts:
            if hasattr(c, "co_lines"):
                walk(c)
    walk(compile(path.read_text(), str(path), "exec"))
    src = path.read_text().splitlines()
    # docstring-only and "pragma: no cover" lines are not real statements
    return {n for n in lines if n <= len(src) and "pragma: no cover" not in src[n - 1]}


def main():
    threading.settrace(tracer)
    sys.settrace(tracer)
    import importlib
    for m in [m for m in list(sys.modules) if m == "recall" or m.startswith("recall.")]:
        del sys.modules[m]
    failed = 0
    for name in sorted(p.stem for p in (ROOT / "tests").glob("test_*.py")):
        mod = importlib.import_module(name)
        for fn in mod.PASSED:
            try:
                fn()
            except Exception as e:  # noqa: BLE001
                failed += 1
                print("FAIL", name, fn.__name__, repr(e))
    sys.settrace(None)
    threading.settrace(None)
    total = miss_total = 0
    print(f"\n{'file':14} {'stmts':>5} {'miss':>5} {'cover':>6}  missing")
    for path in sorted(SRC.glob("*.py")):
        ex = executable(path)
        got = hit.get(str(path), set())
        miss = sorted(ex - got)
        total += len(ex)
        miss_total += len(miss)
        pct = 100 * (len(ex) - len(miss)) / max(1, len(ex))
        print(f"{path.name:14} {len(ex):5} {len(miss):5} {pct:5.1f}%  {_ranges(miss)}")
    pct = 100 * (total - miss_total) / max(1, total)
    print(f"{'TOTAL':14} {total:5} {miss_total:5} {pct:5.1f}%")
    sys.exit(1 if failed or miss_total else 0)


def _ranges(nums):
    out, start, prev = [], None, None
    for n in nums:
        if start is None:
            start = prev = n
        elif n == prev + 1:
            prev = n
        else:
            out.append(f"{start}-{prev}" if prev != start else str(start)); start = prev = n
    if start is not None:
        out.append(f"{start}-{prev}" if prev != start else str(start))
    return ",".join(out)


if __name__ == "__main__":
    main()
