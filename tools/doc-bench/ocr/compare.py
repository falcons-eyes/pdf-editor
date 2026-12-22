"""Two scored readers on the same pages: the change per document, with a bootstrap 95 % interval over near-duplicate groups.

  python -I tools/doc-bench/ocr/compare.py --side dev --cond clean BASE LABEL [LABEL ...]     (labels scored by run.py)
"""
import argparse, json, os, sys
from collections import Counter, defaultdict
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import OUT, RESULTS, sample
from run import RATES, interval

q = argparse.ArgumentParser(); q.add_argument("--side", required=True); q.add_argument("--cond", required=True); q.add_argument("labels", nargs="+"); a = q.parse_args()
def docs(l):
    P = json.load(open(f"{OUT}/pages-{l}-{a.cond}-{a.side}.json")); D = defaultdict(Counter)
    for p in sample(a.side):
        if p["id"] in P: D[p["doc"]].update(P[p["id"]])
    return D
G = {p["doc"]: p["group"] for p in sample(a.side)}; B = docs(a.labels[0]); out = {"base": a.labels[0], "side": a.side, "condition": a.cond}
for l in a.labels[1:]:
    N = docs(l); out[l] = {}
    for k, (x, y) in RATES.items():
        d = [i for i in B if B[i][y] and N[i][y]]
        v = interval([N[i][x] / N[i][y] - B[i][x] / B[i][y] for i in d], [G[i] for i in d], np.random.default_rng(1)); out[l][k] = v
        if k in ("cer", "cer_spaces", "wer", "num3_exact", "num6_exact", "missed_lines"): print(f"{l:20} {a.cond:5} {k:13} {100 * v[0]:+7.2f} points [{100 * v[1]:+.2f}, {100 * v[2]:+.2f}]{'' if v[1] <= 0 <= v[2] else ' *'}")
json.dump(out, open(f"{RESULTS}/ocr-compare-{a.labels[0]}-{a.cond}-{a.side}.json", "w"), indent=1)
