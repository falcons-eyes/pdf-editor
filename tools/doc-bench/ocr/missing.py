"""Where the text layer itself is wrong, found once from both engines' clean reads and then fixed (missing.json).

  python -I tools/doc-bench/ocr/missing.py      after run.py --cond clean for paddle and vision on both sides

- drawn text the layer lacks (letters drawn as shapes, filled form fields): both engines read much the same there;
- a piece whose layer says something else than what is drawn (broken encoding): both engines read exactly the same three
  letters or more, sharing under 30 % of its letters with the layer;
- a page where both read over a fifth of its letters as other letters, while reading much the same.
Text both engines miss is no reason to drop anything: it stays an error of both.
Judging the truth by two engines favours them slightly: only where they agree, and the counts are printed.
"""
import json, os, sys
from collections import Counter, defaultdict
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import OUT, load_truth, sample
from score import dist, page_score

if os.path.exists(f"{OUT}/missing.json"): sys.exit("missing.json exists: the truth is fixed")
def bag(a, b): x, y = Counter(a), Counter(b); return 2 * sum((x & y).values()) / max(1, sum(x.values()) + sum(y.values()))
def near(p, q, d): return p[0] - d < q[2] and q[0] < p[2] + d and p[1] - d < q[3] and q[1] < p[3] + d
out, N = {}, defaultdict(Counter)
for side in ("dev", "held"):
    V = [{v["id"]: v for v in map(json.loads, open(f"{OUT}/pred/{e}-clean-{side}.jsonl"))} for e in ("paddle", "vision")]
    for p in sample(side):
        i = p["id"]; T = load_truth(i); flat = lambda t: "".join(t.split()); a, b = V[0][i], V[1][i]; m = {}; N[side]["pages"] += 1
        if "text" not in a or "text" not in b: continue
        x, y = flat(a["text"]), flat(b["text"])
        sub = [(lambda c: c["sub"] / max(1, c["n"]))(page_score(T, v)[0]) for v in (a, b)]
        if min(sub) > 0.2 and bag(x, y) > 0.8: out[i] = {"drop": True}; N[side]["pages whose layer is wrong"] += 1; continue
        ink = []; got = []
        for v in (a, b):
            d = []; g = defaultdict(str); page_score(T, v, detail=d); W = defaultdict(list)
            for c, cx, cy, n in d: W[n].append((c, cx, cy))
            ink.append([("".join(q[0] for q in w), min(q[1] for q in w) - 20, min(q[2] for q in w) - 20, max(q[1] for q in w) + 20, max(q[2] for q in w) + 20) for w in W.values()])
            for c, q in zip(v["text"], v["boxes"]):
                if q is None or not c.strip(): continue
                cx, cy = sum(q[::2]) / 4, sum(q[1::2]) / 4
                for k, s in enumerate(T["segs"]):
                    if abs(cy - s["b"] + 0.32 * s["h"]) < 0.5 * s["h"] and s["x0"][0] - 0.3 * s["h"] < cx < s["x1"][-1] + 0.3 * s["h"]: g[k] += c; break
            got.append(g)
        box = []
        for u in ink[0]:
            for w in ink[1]:
                if near(u[1:], w[1:], 0) and dist(u[0], w[0]) <= 0.5 * max(len(u[0]), len(w[0])):
                    box.append([min(u[1], w[1]), min(u[2], w[2]), max(u[3], w[3]), max(u[4], w[4])]); N[side]["boxes the layer lacks"] += 1; N[side]["letters in them"] += len(w[0])
        segs = [k for k, s in enumerate(T["segs"]) if len(got[0][k]) >= 3 and got[0][k] == got[1][k] and bag(got[0][k], s["t"].replace(" ", "")) < 0.3]
        N[side]["pieces whose layer is wrong"] += len(segs)
        if box or segs: out[i] = {"ignore": box, "segs": segs}
json.dump(out, open(f"{OUT}/missing.json", "w")); print({k: dict(v) for k, v in N.items()})
