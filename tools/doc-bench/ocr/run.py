"""Score a reader on the sampled pages.

  python -I tools/doc-bench/ocr/run.py --side dev|held --engine paddle|vision --cond clean|scan [--quick]
      [--threads 3] [--fresh] [--label NAME] [--lab "--side 1280 --det x.onnx"] [--pred FILE.json]

Reads the pages with the example `ocr_bench` (the app bridge's own path) unless a kept read exists, scores by position
(score.py) and writes aggregates to tools/doc-bench/results/ocr-<label>.json; per-page counts stay in $DATA/out/ocr/.
Another reader: --pred with {page id: [{"text", "quad": [[x, y] x 4], "chars"?: [a quad per letter]}]}, quads in the
pixels of $DATA/out/ocr/<cond>/<page id>.png|jpg, and --label. Pages it leaves out count as read empty.
Means are over documents, with bootstrap 95 % intervals over near-duplicate groups. Setup, once: pages.py, render.mjs,
truth.py, scan.py, then both engines on both sides at `clean`, then missing.py.
"""
import argparse, json, os, subprocess, sys
from collections import Counter, defaultdict
from multiprocessing import Pool
import numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import OUT, REPO, RESULTS, load_truth, sample
from score import page_score

BIN = os.environ.get("OCR_BENCH_BIN", f"{REPO}/rust/target/ocr-agent/release/examples/ocr_bench")
RATES = {  # name: (numerator, denominator)
    "cer": ("err", "n"), "cer_spaces": ("errsp", "nsp"), "wer": ("werr", "words"), "num3_exact": ("ok3", "num3"), "num6_exact": ("ok6", "num6"),
    "missed_lines": ("missed", "lines"), "cer_from_missed_lines": ("err missed", "n"), "substituted": ("sub", "n"), "lost": ("del", "n"), "added": ("ins", "n"),
    "invented": ("invented", "out"), "space_lost": ("space lost", "space"), "space_added": ("space added", "nospace"), "number_covered": ("covered", "cov"), "reading_order": ("next ok", "next")}

def read(ids, a, path):
    have = set()
    if os.path.exists(path) and not a.fresh: have = {json.loads(l)["id"] for l in open(path)}
    todo = [i for i in ids if i not in have]
    if todo:
        if not os.path.exists(BIN): sys.exit("build the reader first: cd rust && CARGO_TARGET_DIR=$PWD/target/ocr-agent cargo build --release -p sw-ocr --features vision --example ocr_bench")
        lst, tmp = f"{path}.{os.getpid()}.list", f"{path}.{os.getpid()}.part"; open(lst, "w").write("\n".join(f"{OUT}/{a.cond}/{i}.{'png' if a.cond == 'clean' else 'jpg'}" for i in todo))
        subprocess.run([BIN, "--list", lst, "--out", tmp, "--engine", a.engine, "--threads", str(a.threads)] + a.lab.split(), check=True)
        with open(path, "a" if have else "w") as f: f.write(open(tmp).read())
        os.remove(lst); os.remove(tmp)
    return {v["id"]: v for v in map(json.loads, open(path))}

def one(x):
    pid, pred, cond, m = x; T = load_truth(pid); T["ignore"] = T["ignore"] + m.get("ignore", []); skip = m.get("segs", [])
    C, P, conf = page_score(T, pred, json.load(open(f"{OUT}/scan/{pid}.json")) if cond == "scan" else None, skip)
    C["out"] = C["read"] + C["invented"]; C["nospace"] = C["gap"] - C["space"]
    return C, P, conf

def interval(v, g, rng, B=1000):
    """Mean over documents and the 2.5 and 97.5 percentiles over resampled groups."""
    v, g = np.asarray(v, float), np.unique(g, return_inverse=True)[1]
    s, n = np.bincount(g, v), np.bincount(g); k = rng.integers(0, len(n), (B, len(n))); m = s[k].sum(1) / n[k].sum(1)
    return [round(float(x), 4) for x in (v.mean(), *np.percentile(m, [2.5, 97.5]))]

def aggregate(S, R):
    rng = np.random.default_rng(1); D, Q, group, folder = defaultdict(Counter), defaultdict(lambda: defaultdict(list)), {}, {}
    for p, (C, P, _) in zip(S, R):
        d = p["doc"]; D[d].update(C); group[d], folder[d] = p["group"], p["folder"]
        for k, v in P.items(): Q[d][k] += v
    def rate(num, den, docs=None, least=1):
        r = [(D[d][num] / D[d][den], group[d]) for d in docs or D if D[d][den] >= least]
        return dict(zip(("mean", "low", "high"), interval(*zip(*r), rng)), docs=len(r)) if r else None
    out = {"pages": len(S), "documents": len(D), "groups": len(set(group.values())), "letters": sum(c["n"] for c in D.values())}
    for k, (a, b) in RATES.items(): out[k] = rate(a, b)
    out["pooled"] = {k: round(sum(c[a] for c in D.values()) / max(1, sum(c[b] for c in D.values())), 4) for k, (a, b) in RATES.items()}
    out["cer_median_document"] = round(float(np.median([c["err"] / max(1, c["n"]) for c in D.values()])), 4)
    for k, name in (("pos", "letter_position_error"), ("edge", "number_edge_error"), ("over", "number_overcover")):  # in letter heights
        v = [(np.median(Q[d][k]), np.percentile(Q[d][k], 95), group[d]) for d in D if len(Q[d][k]) >= 5]
        if v: out[name] = {"median": interval([x[0] for x in v], [x[2] for x in v], rng), "p95": interval([x[1] for x in v], [x[2] for x in v], rng)}
    names = sorted({k[2:] for c in D.values() for k in c if k.startswith("n:")})
    out["cer_by_height"] = {n[2:]: {**rate("e:" + n, "n:" + n, least=30), "share": round(sum(c["n:" + n] for c in D.values()) / out["letters"], 3)} for n in names if n.startswith("h:") and rate("e:" + n, "n:" + n, least=30)}
    out["missed_by_height"] = {n[2:]: rate("missed:" + n[2:], "lines:" + n[2:], least=3) for n in names if n.startswith("h:")}
    out["cer_by_place"] = {n[2:]: rate("e:" + n, "n:" + n, least=30) for n in names if n.startswith("k:")}
    out["error_by_script"] = {n: {**(rate("e:" + n, "n:" + n, least=5) or {}), "share": round(sum(c["n:" + n] for c in D.values()) / out["letters"], 4)} for n in names if ":" not in n}  # of the letters of that kind, substituted or lost
    out["cer_by_folder"] = {f: rate("err", "n", [d for d in D if folder[d] == f]) for f in sorted(set(folder.values()))}
    return out

def confusions(S, R, side):
    T = Counter(); [T.update(c) for _, _, c in R]; tot = sum(v for k, v in T.items() if k[0] not in ("pair", "seen", "read"))
    kinds = Counter({f"{'lost with its line' if k[0] == '-line' else 'lost' if k[0] == '-' else 'added' if k[0] == '+' else k[0] + ' read as'} {k[1]}": v for k, v in T.items() if k[0] not in ("pair", "seen", "read")})
    out = {"errors": tot, "kinds": {k: round(v / tot, 4) for k, v in kinds.most_common(24)}}
    out["symbols_read"] = {k[1]: [T["read", k[1]], v] for k, v in sorted(((k, v) for k, v in T.items() if k[0] == "seen" and v >= 20), key=lambda x: -x[1])[:60]}
    if side == "dev": out["pairs"] = [[k[1], k[2], v] for k, v in T.most_common() if k[0] == "pair" and "(line)" not in k and v >= 5][:80]
    return out

if __name__ == "__main__":
    q = argparse.ArgumentParser(); q.add_argument("--side", choices=["dev", "held"], required=True); q.add_argument("--cond", choices=["clean", "scan"], required=True)
    q.add_argument("--engine", default="paddle"); q.add_argument("--quick", action="store_true"); q.add_argument("--threads", type=int, default=3); q.add_argument("--fresh", action="store_true")
    q.add_argument("--label"); q.add_argument("--lab", default=""); q.add_argument("--pred"); q.add_argument("--read-only", action="store_true"); a = q.parse_args()
    if (a.lab or a.pred) and not a.label: sys.exit("--label is needed with --lab or --pred")
    if a.lab and a.engine != "vision": a.engine = "lab"
    name = a.label or a.engine; S = sample(a.side, a.quick); os.makedirs(f"{OUT}/pred", exist_ok=True); os.makedirs(RESULTS, exist_ok=True)
    miss = json.load(open(f"{OUT}/missing.json")) if os.path.exists(f"{OUT}/missing.json") else None
    if a.pred: V = json.load(open(a.pred)); ms, bad = [], sum(p["id"] not in V for p in S)
    else:
        V = read([p["id"] for p in S], a, f"{OUT}/pred/{name}-{a.cond}-{a.side}.jsonl"); ms = [V[p["id"]]["ms"] for p in S if "ms" in V[p["id"]]]; bad = sum("error" in V[p["id"]] for p in S)
        V = {k: v if "text" in v else [] for k, v in V.items()}
    if a.read_only: sys.exit()
    if miss is None: print("warning: no missing.json yet; text the layer lacks counts as invented")
    miss = miss or {}; S = [p for p in S if not miss.get(p["id"], {}).get("drop")]
    X = [(p["id"], V.get(p["id"], []), a.cond, miss.get(p["id"], {})) for p in S]
    with Pool(5) as pool: R = pool.map(one, X, chunksize=8)
    out = {"label": name, "engine": a.engine, "options": a.lab, "side": a.side, "condition": a.cond + (" (synthetic)" if a.cond == "scan" else ""), "quick": a.quick, "failed_pages": bad, **aggregate(S, R), "confusions": confusions(S, R, a.side)}
    if ms: out["ms_page"] = {"threads": a.threads, "median": float(np.median(ms)), "mean": round(float(np.mean(ms))), "p95": float(np.percentile(ms, 95))}
    f = f"{RESULTS}/ocr-{name}-{a.cond}-{a.side}{'-quick' if a.quick else ''}.json"; json.dump(out, open(f, "w"), ensure_ascii=False, indent=1)
    json.dump({p["id"]: {k: int(v) for k, v in r[0].items()} for p, r in zip(S, R)}, open(f"{OUT}/pages-{name}-{a.cond}-{a.side}{'-quick' if a.quick else ''}.json", "w"))
    pr = lambda k: "{:.2%} [{:.2%}, {:.2%}]".format(*(out[k][x] for x in ("mean", "low", "high"))) if out[k] else "-"
    print(name, a.side, a.cond, "pages", len(S), "docs", out["documents"], "failed", bad); print("\n".join(f"  {k:22} {pr(k)}" for k in RATES)); print("  position", out.get("letter_position_error"), "ms", out.get("ms_page"))
