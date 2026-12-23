"""The app's seals (seal.mjs) against the labels → results/seal-<side>.json; counts only.   python -I seal_score.py --side S
Labelled pages: a seal is found when a seal-like patch and its label hold each other's middle. Ordinary pages: a find is
true or false by seal-wide-marks.json (labelled by hand, by document, page and place); without a label it is "unlabelled".
Those labels were given to red patches picked by looser limits, so a seal that made no such patch is not counted as missed."""
import sys, collections
sys.path.insert(0, __file__.rsplit("/", 1)[0])
from common import *
side = sys.argv[sys.argv.index("--side") + 1]; D = f"{OUT}/sign/{side}"
def inside(a, b): return b[0] <= (a[0] + a[2]) / 2 <= b[2] and b[1] <= (a[1] + a[3]) / 2 <= b[3]
box = lambda p: [p["x"], p["y"], p["x"] + p["w"], p["y"] + p["h"]]
def labelled():
    T = json.load(open(f"{D}/truth.json")); I = json.load(open(f"{D}/ink.json")); M = json.load(open(f"{OUT}/sign/ink-marks.json"))[side]
    what = {n: w for w in ("seal", "sign", "logo", "skip") for n in M[w]}; at = {r["k"]: (r["doc"], r["page"]) for r in T}; by = collections.defaultdict(list)
    for n, i in enumerate(I): by[at[i["k"]]].append((what.get(n, "other"), n, i["box"]))
    return by, M
def whole(rows, by):
    """of the seals with a box, how many it hides whole (95 % of the label's box)"""
    n = ok = 0
    for r in rows:
        for w, _, l in by[r["doc"], r["page"]]:
            if w != "seal": continue
            c = [max(0, min(l[2], b[2] + 3) - max(l[0], b[0] - 3)) * max(0, min(l[3], b[3] + 3) - max(l[1], b[1] - 3)) / ((l[2] - l[0]) * (l[3] - l[1])) for b in map(box, r["boxes"])]
            if c and max(c) > .1: n += 1; ok += max(c) >= .95
    return {"with_a_box": n, "hidden_whole": ok}
def score(rows, by, M, keep=lambda p: p["seal"]):
    hit, C, err = set(), collections.Counter(), []; dup = collections.Counter()
    for r in rows:
        L = by[r["doc"], r["page"]]
        for p in r["patches"]:
            if not keep(p): continue
            b = box(p); near = sorted((w != "seal", w, n) for w, n, l in L if inside(b, l) or inside(l, b))
            w = near[0][1] if near else "other"
            if w == "seal": hit.add(near[0][2])
            elif w != "skip": C[w] += 1; err.append((r, p, w))
    return hit, C, err
if __name__ == "__main__":
    rows = json.load(open(f"{D}/patches.json"))["rows"]; by, M = labelled(); hit, C, err = score(rows, by, M); n = len(M["seal"])
    res = {"side": side, "pages": len(rows), "seals": n, "found": len(hit), "recall": round(len(hit) / n, 3), "false": sum(C.values()), "false_on": dict(C), "pages_with_false": len({(r["doc"], r["page"]) for r, *_ in err}), "boxes": whole(rows, by)}
    f = f"{D}/patches-wide.json"
    if os.path.exists(f):
        W = json.load(open(f))["rows"]; m = f"{OUT}/sign/seal-wide-marks.json"; marks = json.load(open(m)).get(side, []) if os.path.exists(m) else []; O = collections.Counter(); docs = set(); got = set(); ms = sorted(r["ms"] for r in W)
        for r in W:
            for p in r["patches"]:
                if not p["seal"]: continue
                on = [k for k, x in enumerate(marks) if x["doc"] == r["doc"] and x["page"] == r["page"] and (inside(box(p), x["box"]) or inside(x["box"], box(p)))]
                w = min((marks[k]["what"] != "seal", marks[k]["what"]) for k in on)[1] if on else "unlabelled"; O[w] += 1; got.update(k for k in on if marks[k]["what"] == "seal")
                if w not in ("seal", "unlabelled"): docs.add(r["doc"])
        res["ordinary"] = {"pages": len(W), "documents": len({r["doc"] for r in W}), "seals_labelled": sum(x["what"] == "seal" for x in marks), "seals_found": len(got), "finds": dict(O), "documents_with_false": len(docs), "ms_a_page_median": ms[len(ms) // 2], "ms_a_page_95": ms[int(.95 * len(ms))]}
    os.makedirs(RESULTS, exist_ok=True); json.dump(res, open(f"{RESULTS}/seal-{side}.json", "w"), indent=1); print(json.dumps(res))
