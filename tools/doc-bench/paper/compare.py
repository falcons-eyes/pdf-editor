"""Two runs of run.py on the same photos, side by side: python -I tools/doc-bench/paper/compare.py OLD NEW [--write NAME] (labels, e.g.
baseline-held order-held). Prints new minus old with paired 95 % bootstrap intervals over the same groups; `*` marks an interval that leaves
out 0. --write saves the differences to tools/doc-bench/results/paper-<NAME>.json."""
import argparse, collections, json, os, sys
import numpy as np
HERE = os.path.dirname(os.path.abspath(__file__)); OUT = os.environ.get("DOC_BENCH_DATA", os.path.expanduser("~/datasets/docs-private")) + "/out/paper"
ap = argparse.ArgumentParser(); ap.add_argument("old"); ap.add_argument("new"); ap.add_argument("--write"); A = ap.parse_args()
a, b = (json.load(open(f"{OUT}/rows-{n}.json")) for n in (A.old, A.new)); assert len(a) == len(b) and all(x.get("id") == y.get("id") and x.get("truth") == y.get("truth") for x, y in zip(a, b)), "not the same photos"
def diff(rows, f, n=2000):
    g = collections.defaultdict(list); [g[x["group"]].append((f(x), f(y), 1)) for x, y in rows]; s = np.array([np.sum(v, 0) for v in g.values()], float); t = s.sum(0); i = np.random.default_rng(2).integers(0, len(s), (n, len(s))); m = s[i].sum(1); d = (m[:, 1] - m[:, 0]) / m[:, 2]
    return [round(float(v), 4) for v in (t[0] / t[2], t[1] / t[2], (t[1] - t[0]) / t[2], *np.percentile(d, [2.5, 97.5]))]
real = "set" in a[0]; P = [(x, y) for x, y in zip(a, b) if x["paper"]]; E = [(x, y) for x, y in zip(a, b) if not x["paper"]]; res = {}
key = "set" if real else "kind"; cuts = ({} if real else {"all": P}); cuts.update({k: [p for p in P if p[0][key] == k] for k in dict.fromkeys(x[key] for x, _ in P)}); empty = {"all": E, **{k: [p for p in E if p[0]["kind"] == k] for k in dict.fromkeys(x["kind"] for x, _ in E)}} if E else {}
if real: cuts["unseen_mendeley_both"] = [p for p in P if p[0]["set"].startswith("unseen_mendeley")]
for way in ("still", "live"):
    r = res[way] = {}
    for k, v in cuts.items(): r[k] = {n: diff(v, f) for n, f in (("found", lambda r: r[way]["found"]), ("iou", lambda r: r[way]["iou"]), ("iou90", lambda r: r[way]["iou"] >= .9), ("iou95", lambda r: r[way]["iou"] >= .95))}
    for k, v in empty.items(): r[f"no sheet: {k}"] = {n: diff(v, f) for n, f in (("false_find", lambda r: r[way]["found"]), ("false_shot", lambda r: r[way].get("shot", False)))}
    print(f"\n{way}: {A.old} -> {A.new}, %")
    for k, v in r.items(): print(f"{k:22}", " | ".join(f"{n} {100 * o:.1f}->{100 * w:.1f} ({100 * d:+.1f}: {100 * lo:+.1f}..{100 * hi:+.1f}){'*' if lo > 0 or hi < 0 else ' '}" for n, (o, w, d, lo, hi) in v.items()))
if A.write: json.dump({"old": A.old, "new": A.new, "values": "[old, new, new - old, low, high]: 95 %, paired, by group", **res}, open(f"{HERE}/../results/paper-{A.write}.json", "w"), indent=1)
