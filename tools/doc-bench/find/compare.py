"""Two versions of the finding on the same pages, paired.   python -I compare.py --side dev|held --a <tag> --b <tag> [--show] [--json name]
Tags are replay.mjs's ("" = found-<side>-<cond>.json). For each condition and set of kinds: found and false before and after,
numbers gained and lost with the document groups they are in, and the difference's 95 % interval (bootstrap over groups)."""
import sys, re, collections
sys.path.insert(0, __file__.rsplit("/", 1)[0])
from common import *
import numpy as np
from score import truth_real, score, APP
def arg(k, d=""): return sys.argv[sys.argv.index(k) + 1] if k in sys.argv else d
def diff(G, reps=2000):
    a = np.array(list(G.values()), float); k = np.random.default_rng(5).integers(0, len(a), (reps, len(a))); s = a[k].sum(1); n = np.maximum(s[:, 2], 1)
    return [round(float(x), 4) for x in np.percentile((s[:, 1] - s[:, 0]) / n, [2.5, 97.5])]
if __name__ == "__main__":
    side = arg("--side"); gof = {i: v["group"] for i, v in split().items()}; T = truth_real(side); res = {}
    for c in arg("--cond", "text,vision,paddle").split(","):
        F = [json.load(open(f"{OUT}/found-{side}-{c}{'@' + t if t else ''}.json")) for t in (arg("--a"), arg("--b"))]
        both = {d["doc"] for d in F[0] if "error" not in d} & {d["doc"] for d in F[1] if "error" not in d}; F = [sorted([d for d in f if d["doc"] in both], key=lambda d: d["doc"]) for f in F]
        for which in ("default", "bizno"):
            (ta, fa, pages, _), (tb, fb, _, _) = [score(T, f, gof, which) for f in F]
            key = lambda t: (t["doc"], t["page"], t["n"]); B = {key(t): t for t in tb}; R = collections.defaultdict(lambda: [0, 0, 0]); K = collections.defaultdict(lambda: [0, 0, 0, 0, 0]); FG = collections.defaultdict(lambda: [0, 0, 0]); up, down, fix, brk = [], [], [], []
            for d, n in pages.items(): FG[gof[d]][2] += n
            for t in ta:
                u = B[key(t)]; x, y = t["share"] >= .85, u["share"] >= .85; k = K[t["kind"]]; k[0] += x; k[1] += y; k[2] += 1; k[3] += x and t["as"] == t["kind"]; k[4] += y and u["as"] == u["kind"]
                if t["kind"] in APP: r = R[gof[t["doc"]]]; r[0] += x; r[1] += y; r[2] += 1
                if x != y: (up if y else down).append(u)
                elif x and t["as"] != u["as"]: (fix if u["as"] == u["kind"] else brk).append({**u, "was": t["as"]})
            for f in fa: FG[gof[f["doc"]]][0] += 1
            for f in fb: FG[gof[f["doc"]]][1] += 1
            fk = [collections.Counter(f["kind"] for f in x) for x in (fa, fb)]; s = np.array(list(R.values())).sum(0); grp = lambda v: len({gof[t["doc"]] for t in v}); P = sum(pages.values())
            o = {"recall": [round(float(s[0] / s[2]), 4), round(float(s[1] / s[2]), 4)], "found_of": [int(s[0]), int(s[1]), int(s[2])], "recall_diff_ci": diff(R), "gained": [len(up), grp(up)], "lost": [len(down), grp(down)], "kind_put_right": [len(fix), grp(fix)], "kind_put_wrong": len(brk),
                 "false": [len(fa), len(fb)], "false_per_100_pages": [round(100 * len(fa) / P, 2), round(100 * len(fb) / P, 2)], "false_per_100_diff_ci": [round(100 * x, 2) for x in diff(FG)], "kinds": {k: {"found": [int(v[0]), int(v[1])], "right_kind": [int(v[3]), int(v[4])], "of": v[2]} for k, v in sorted(K.items())}, "false_kinds": {k: [fk[0][k], fk[1][k]] for k in sorted(set(fk[0]) | set(fk[1]))}}
            res[f"{c} {which}"] = o
            if which == "bizno" or "--default" in sys.argv:
                print(f"{side} {c:7}{which:8} recall {o['recall'][0]:.3f} → {o['recall'][1]:.3f} {o['recall_diff_ci']} gained {o['gained']} lost {o['lost']} kind right {o['kind_put_right']} wrong {len(brk)} | false {len(fa)} → {len(fb)} /100p {o['false_per_100_pages']} {o['false_per_100_diff_ci']}")
                print("    ", " ".join(f"{k} {v['found'][0]}→{v['found'][1]}/{v['of']}" for k, v in o["kinds"].items()), "| false", " ".join(f"{k} {v[0]}→{v[1]}" for k, v in o["false_kinds"].items()))
                if "--show" in sys.argv: # digits masked to their shape
                    sh = lambda t: re.sub(r"[A-Za-z가-힣]", "a", re.sub(r"\d", "9", t["text"])) if "text" in t else t["kind"] + ":" + str(len(t["norm"]))
                    old = {(f["doc"], f["page"], str(f["boxes"][0])) for f in fa}
                    for n, v in (("gained", up), ("LOST", down), ("wrong kind", brk), ("NEW FALSE", [f for f in fb if (f["doc"], f["page"], str(f["boxes"][0])) not in old])): print("    ", n, collections.Counter((t["kind"], sh(t), t.get("as") or "") for t in v).most_common(14), "groups", grp(v))
    if "--json" in sys.argv: json.dump(res, open(f"{RESULTS}/{arg('--json')}.json", "w"), indent=1)
