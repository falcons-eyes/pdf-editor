"""Places to sign against the labels.   python -I sign_score.py --side dev|held   → results/sign-<side>.json
Found: an offered box touches the labelled place enlarged by 12 pt across and 6 pt down (one box for one place, nearest
first). Again: a further box at a place already found. False: near no place, asked for or not. Intervals: documents'
families drawn again (bootstrap, 95 %)."""
import sys, random, collections
sys.path.insert(0, __file__.rsplit("/", 1)[0])
from common import *
side = sys.argv[sys.argv.index("--side") + 1]; D = f"{OUT}/sign/{side}"; sp = split()
def gap(s, b): return max(b[0] - 12 - s["x"] - s["w"], s["x"] - b[2] - 12, b[1] - 6 - s["y"] - s["h"], s["y"] - b[3] - 6)
def dist(s, b): return ((s["x"] + s["w"] / 2 - (b[0] + b[2]) / 2) ** 2 + (s["y"] + s["h"] / 2 - (b[1] + b[3]) / 2) ** 2) ** .5
def page(places, spots):
    pairs = sorted((dist(s, p["box"]), i, j) for i, p in enumerate(places) for j, s in enumerate(spots) if gap(s, p["box"]) <= 0)
    A, B, d = {}, set(), []
    for q, i, j in pairs:
        if i in A or j in B or places[i]["maybe"]: continue
        A[i] = j; B.add(j); d.append(q)
    near = {j for _, i, j in pairs}
    return A, d, near - B, [j for j in range(len(spots)) if j not in near]
def ci(v, f, n=2000):
    r = random.Random(5); g = collections.defaultdict(list)
    for x in v: g[x["g"]].append(x)
    G = list(g.values()); X = sorted(f([x for c in r.choices(G, k=len(G)) for x in c]) for _ in range(n)) if G else [0]
    return [round(X[int(len(X) * .025)], 3), round(X[int(len(X) * .975)], 3)]
rec = lambda v: sum(x["found"] for x in v) / max(1, sum(x["n"] for x in v))
fpp = lambda v: sum(x["false"] for x in v) / max(1, len(v))
def cell(v):
    return {"pages": len(v), "pages_with_places": sum(x["n"] > 0 for x in v), "places": sum(x["n"] for x in v), "found": sum(x["found"] for x in v), "recall": round(rec(v), 3), "recall_ci": ci(v, rec),
            "empty": [sum(x["ef"] for x in v), sum(x["e"] for x in v)], "signed": [sum(x["sf"] for x in v), sum(x["s"] for x in v)], "again": sum(x["again"] for x in v), "false": sum(x["false"] for x in v), "false_per_page": round(fpp(v), 3), "false_ci": ci(v, fpp),
            "centre_pt_median": round(sorted(q for x in v for q in x["d"])[len([q for x in v for q in x["d"]]) // 2], 1) if any(x["d"] for x in v) else None}
if __name__ == "__main__":
    truth = json.load(open(f"{D}/truth.json")); out = {"side": side, "tolerance_pt": [12, 6], "conditions": {}}; err = []
    for c in ("text", "scan-vision", "scan-paddle", "ocr-vision", "ocr-paddle"):
        try: F = json.load(open(f"{D}/found-{c}.json"))
        except FileNotFoundError: continue
        by = {}; read = {(d["doc"], p) for d in F["docs"] for p in d["pages"]}
        for d in F["docs"]:
            for s in d["spots"]: by.setdefault((d["doc"], s["page"]), []).append(s)
        V = []
        for r in truth:
            if (r["doc"], r["page"]) not in read or r["blank"] != c.startswith("scan"): continue
            S = by.get((r["doc"], r["page"]), []); P = r["places"]; A, d, again, false = page(P, S); Y = [i for i, p in enumerate(P) if not p["maybe"]]
            V.append({"g": sp[r["doc"]]["group"], "f": r["doc"][:2], "why": r["why"], "n": len(Y), "found": len(A), "d": d, "again": len(again), "false": len(false),
                      "e": sum(not P[i]["signed"] for i in Y), "ef": sum(not P[i]["signed"] for i in A), "s": sum(P[i]["signed"] for i in Y), "sf": sum(P[i]["signed"] for i in A)})
            for i in Y:
                if i not in A: err.append({"c": c, "k": r["k"], "doc": r["doc"], "page": r["page"], "miss": P[i]})
            for j in false: err.append({"c": c, "k": r["k"], "doc": r["doc"], "page": r["page"], "false": S[j]})
        out["conditions"][c] = {"failed": len(F["failed"]), "all": cell(V), "by_folder": {f: cell([x for x in V if x["f"] == f]) for f in sorted({x["f"] for x in V})}, "by_pick": {w: cell([x for x in V if x["why"] == w]) for w in sorted({x["why"] for x in V})}}
        a = out["conditions"][c]["all"]; print(f"{side} {c:12} pages {a['pages']:4} places {a['places']:4} found {a['found']:4} {a['recall']:.3f} {a['recall_ci']} empty {a['empty']} signed {a['signed']} again {a['again']} false {a['false']} {a['false_per_page']:.3f}/page {a['false_ci']} centre {a['centre_pt_median']} failed {len(F['failed'])}")
        print("   ", "  ".join(f"{f}: {x['found']}/{x['places']} f{x['false']}/{x['pages']}" for f, x in out["conditions"][c]["by_folder"].items()))
    save_jsonl(f"{OUT}/sign/errors-{side}.jsonl", err); json.dump(out, open(f"{RESULTS}/sign-{side}.json", "w"), ensure_ascii=False, indent=1)
