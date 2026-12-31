#!/usr/bin/env python3
"""Weighted parity of the GTK desktop with the feature inventory.

inventory/<area>.md holds the features, their weight and what is out of scope.
parity/<area>*.tsv holds one line per feature: id, status, evidence, test.
Status: done = 1, partial = 0.5, missing = 0, written = 0. A feature with no line
is missing; "written" is code whose test has not passed yet.
`parity.py --promote <log>` turns written lines into done ones when every test they
name (separated by commas) passed in that log of `cargo test`, and done lines back into
written ones when one of their tests failed there.
"""
import re, sys
from pathlib import Path

here = Path(__file__).parent
SCORE = {"done": 1.0, "partial": 0.5, "missing": 0.0, "written": 0.0}
if "--promote" in sys.argv:
    log = Path(sys.argv[sys.argv.index("--promote") + 1]).read_text(errors="replace")
    result = {}
    for name, how in re.findall(r"^test (\S+) \.\.\. (ok|FAILED)", log, re.M):
        # Unit tests carry their module's path; two tests of one name both have to pass.
        for key in {name, name.split("::")[-1]}:
            result[key] = result.get(key, True) and how == "ok"
    for tsv in sorted((here / "parity").glob("*.tsv")):
        lines = tsv.read_text().splitlines()
        for i, line in enumerate(lines):
            f = line.split("\t")
            tests = [t.strip().split("::")[-1] for t in f[3].split(",")] if len(f) > 3 else []
            tests = [t for t in tests if t and t != "-"]
            if f[0] != "id" and f[1:2] == ["written"] and tests and all(result.get(t) for t in tests):
                f[1] = "done"
            elif f[0] != "id" and f[1:2] == ["done"] and not all(result.get(t, True) for t in tests):
                f[1] = "written"
            lines[i] = "\t".join(f)
        tsv.write_text("\n".join(lines) + "\n")
total = got = 0.0
broken = False
show = "--missing" in sys.argv
for inv in sorted((here / "inventory").glob("*.md")):
    feats = {}
    for line in inv.read_text().splitlines():
        m = re.match(r"\|\s*`?([a-z-]+-\d+[a-z]?)`?\s*\|", line)
        if not m:
            continue
        cells = [c.strip() for c in re.split(r"(?<!\\)\|", line)[1:-1]]
        verdict = cells[-1].lower()
        weight = re.search(r"[123]", cells[-2])
        if not weight or not verdict.startswith(("port", "skip", "in core")):
            print(f"!! {inv.name}: cannot read {m[1]}: {cells[-2:]}"); broken = True
            continue
        if m[1] in feats:
            print(f"!! {inv.name}: {m[1]} is there twice"); broken = True
        feats[m[1]] = (int(weight[0]), verdict.startswith(("skip", "in core")), cells[1])
    state = {}
    for tsv in sorted((here / "parity").glob(inv.stem + "*.tsv")):
        for line in tsv.read_text().splitlines():
            if line and not line.startswith(("#", "id\t")):
                f = line.split("\t")
                if f[0] not in feats or len(f) < 2 or f[1] not in SCORE or f[0] in state:
                    print(f"!! {tsv.name}: bad line: {line[:80]}"); broken = True
                    continue
                state[f[0]] = f[1]
    port = {k: v for k, v in feats.items() if not v[1]}
    w = sum(v[0] for v in port.values())
    g = sum(v[0] * SCORE[state.get(k, "missing")] for k, v in port.items())
    total += w; got += g
    n = lambda s: sum(state.get(k, "missing") == s for k in port)
    print(f"{inv.stem:12} {100*g/w if w else 0:5.1f}%  weight {w:4}  done {n('done'):3} partial {n('partial'):3} written {n('written'):3} missing {n('missing'):3}  skipped {len(feats)-len(port)}")
    if show:
        for k, v in port.items():
            if state.get(k, "missing") != "done":
                print(f"    {k} [{v[0]}] {state.get(k, 'missing')}: {v[2]}")
print(f"{'TOTAL':12} {100*got/total if total else 0:5.1f}%  weight {total:.0f}")
sys.exit(1 if broken else 0)
