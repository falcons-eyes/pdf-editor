"""Two runs of the signing places on the same pages, paired.   python -I sign_compare.py --side dev|held --a <tag> --b <tag> [--json name]
Same matching as sign_score.py; gained and lost places with their document families, differences with 95 % intervals."""
import sys, collections
sys.path.insert(0, __file__.rsplit("/", 1)[0])
_a = sys.argv[:]
from common import *
from sign_score import page, split
import random
arg = lambda k, d="": _a[_a.index(k) + 1] if k in _a else d
side = arg("--side"); D = f"{OUT}/sign/{side}"; sp = split(); T = json.load(open(f"{D}/truth.json")); res = {}
def ci(rows, f, n=2000):
    r = random.Random(5); g = collections.defaultdict(list)
    for x in rows: g[x["g"]].append(x)
    G = list(g.values()); X = sorted(f([x for c in r.choices(G, k=len(G)) for x in c]) for _ in range(n)); return [round(X[int(n * .025)], 3), round(X[int(n * .975)], 3)]
for c in arg("--cond", "text,scan-vision,scan-paddle,ocr-vision,ocr-paddle").split(","):
    V = []; F = [json.load(open(f"{D}/found-{c}{'@' + t if t else ''}.json")) for t in (arg("--a"), arg("--b"))]; by = []; read = None; err = []
    for f in F:
        b = collections.defaultdict(list); s = {(d["doc"], p) for d in f["docs"] for p in d["pages"]}; read = s if read is None else read & s
        for d in f["docs"]:
            for x in d["spots"]: b[d["doc"], x["page"]].append(x)
        by.append(b)
    for r in T:
        k = (r["doc"], r["page"])
        if k not in read or r["blank"] != c.startswith("scan"): continue
        P = r["places"]; (A, _, _, fa), (B, _, _, fb) = [page(P, b[k]) for b in by]; Y = [i for i, p in enumerate(P) if not p["maybe"]]
        V.append({"g": sp[r["doc"]]["group"], "n": len(Y), "e": sum(not P[i]["signed"] for i in Y), "a": len(A), "b": len(B), "ea": sum(not P[i]["signed"] for i in A), "eb": sum(not P[i]["signed"] for i in B), "up": len(set(B) - set(A)), "down": len(set(A) - set(B)), "fa": len(fa), "fb": len(fb)})
        for i in Y:
            if i not in B: err.append({"c": c, "k": r["k"], "doc": r["doc"], "page": r["page"], "miss": P[i], "lost": i in A})
        for j in fb: err.append({"c": c, "k": r["k"], "doc": r["doc"], "page": r["page"], "false": by[1][k][j]})
    s = lambda k: sum(v[k] for v in V); n = max(1, s("n")); fam = lambda k: len({v["g"] for v in V if v[k]})
    o = {"pages": len(V), "places": s("n"), "found": [s("a"), s("b")], "recall": [round(s("a") / n, 3), round(s("b") / n, 3)], "recall_diff_ci": ci(V, lambda v: (sum(x["b"] - x["a"] for x in v)) / max(1, sum(x["n"] for x in v))), "empty": [s("ea"), s("eb"), s("e")], "gained": [s("up"), fam("up")], "lost": [s("down"), fam("down")], "false": [s("fa"), s("fb")], "false_per_page_diff_ci": ci(V, lambda v: sum(x["fb"] - x["fa"] for x in v) / max(1, len(v)))}
    res[c] = o; print(side, c, o)
    if side == "dev": save_jsonl(f"{D}/errors-{c}@{arg('--b')}.jsonl", err)
if "--json" in _a: json.dump(res, open(f"{RESULTS}/{arg('--json')}.json", "w"), indent=1)
