"""How well the app finds the sheet of paper in a photo.

  python -I tools/doc-bench/paper/run.py --side dev|held|real [--part plain] [--quick] [--label NAME] [--seed N]

dev, held: SYNTHETIC photos of pages of the documents of that side of split.json (scenes.py, look.py; each side has its own
surfaces, screens, shadows and camera), corners known. Made once and kept in $DATA/out/paper, private like the documents.
--part plain: scenes of their own, scored apart: a white sheet and nothing else, on a smooth desk, far away, filling the frame, turned by 45
degrees; and smooth desks without one.
real: labelled PHOTOS from SmartDoc 2015 and the Mendeley corner set that tools/paper-net/prep.py kept out of training.
Both go through rust/crates/sw-ocr/examples/paper_bench.rs: the answer for a photo and the one for a camera frame. IoU is
taken inside the frame (a sheet may be cut off); a miss counts 0. `folded`: answers that name one corner twice. Corner error: mean distance of the true corners in the
frame to the found ones, over the sheet's diagonal, found photos only. Intervals: 95 %, bootstrap over document groups
(videos, runs of 10 neighbouring numbers for the real sets). Writes tools/doc-bench/results/paper-<label>.json: sums only.
Weights and rules are chosen on dev (and paper-net's val); held and real are for the baseline and a finished candidate.
"""
import argparse, collections, hashlib, json, os, re, subprocess, sys
from multiprocessing import get_context
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE)
import cv2, numpy as np
import scenes
ROOT = os.path.abspath(f"{HERE}/../../.."); DATA = os.environ.get("DOC_BENCH_DATA", os.path.expanduser("~/datasets/docs-private")); SETS = os.environ.get("PAPER_SETS", os.path.expanduser("~/datasets")); OUT = f"{DATA}/out/paper"
ap = argparse.ArgumentParser(); ap.add_argument("--side", choices=["dev", "held", "real"], required=True); ap.add_argument("--part", choices=["all", "plain"], default="all"); ap.add_argument("--quick", action="store_true"); ap.add_argument("--label"); ap.add_argument("--seed", type=int, default=20261222); ap.add_argument("--threads", type=int, default=6)
VERSION = "v1"
RUST = os.environ.get("CARGO_TARGET_DIR", f"{ROOT}/rust/target/paper-agent")

def tool(name, *args):
    """Runs a Rust example, building it first (cargo does nothing when it is up to date)."""
    env = {**os.environ, "PATH": "/opt/homebrew/opt/rustup/bin:" + os.environ["PATH"], "CARGO_TARGET_DIR": RUST}
    b = subprocess.run(["cargo", "build", "-q", "--release", "--offline", "-j", "6", "-p", "sw-ocr", "--example", name], cwd=f"{ROOT}/rust", env=env, capture_output=True, text=True)
    if b.returncode: raise SystemExit(b.stderr[-3000:])
    return subprocess.run([f"{RUST}/release/examples/{name}", *map(str, args)], check=True, capture_output=True, text=True).stdout
def find(paths, threads, *flags):
    os.makedirs(OUT, exist_ok=True); p = f"{OUT}/list-{os.getpid()}.txt"; open(p, "w").write("\n".join(paths) + "\n")
    r = [json.loads(l) for l in tool("paper_bench", p, threads, *flags).splitlines()]; os.remove(p); assert len(r) == len(paths) and all(r), "a photo could not be read"; return r

def pages(side):
    """One document a group, its first page and one from its middle, as pictures. Returns [(path, group, brightness)]."""
    split = json.load(open(f"{DATA}/split.json")); by = collections.defaultdict(list); d = f"{OUT}/pages/{side}"; os.makedirs(d, exist_ok=True)
    for i, v in split.items():
        if v["side"] == side: by[v["group"]].append(i)
    jobs = []
    for g, m in sorted(by.items()):
        i = min(m, key=lambda x: hashlib.sha256(x.encode()).hexdigest()); n = 1 + int(hashlib.sha256(i.encode()).hexdigest(), 16) % 6
        jobs += [(f"{DATA}/files/{i}.pdf", p, f"{d}/{i}-{k}.png", g) for k, p in (("a", 0), ("b", n))]
    stats = f"{d}/pages.json"
    if not os.path.exists(stats):
        t = f"{OUT}/render-{side}.tsv"; open(t, "w").write("\n".join("\t".join(map(str, j[:3])) for j in jobs) + "\n"); print(side, tool("paper_render", t, 1400).strip()); out, have = [], set()
        for _, _, p, g in jobs:
            im = cv2.imread(p) if os.path.exists(p) else None
            if im is None or min(im.shape[:2]) < 200: continue
            h = hashlib.md5(im.tobytes()).hexdigest()  # a one-page document gives its page twice
            if h not in have and im.std() > 4: have.add(h); out.append((p, g, float(cv2.cvtColor(im, cv2.COLOR_BGR2GRAY).mean())))
        json.dump(out, open(stats, "w"))
    return json.load(open(stats))

def photo_desks(side):
    """Places beside the sheet in photos paper-net TRAINED on (never its val or test photos): backgrounds only."""
    rows = lambda p: [(l.split(",")[0], np.array(l.strip().split(",")[-8:], float).reshape(4, 2)) for l in open(p) if l.strip()]
    kept = [x for n in ("val-mendeley", "test-mendeley", "test-mendeley-hard") for x, _ in rows(f"{SETS}/cache/{n}.csv")]; md5 = lambda p: hashlib.md5(open(p, "rb").read()).hexdigest(); bad = {md5(p) for p in kept}; out = []
    for p, q in rows(f"{SETS}/mendeley-corners/manifest-fixed.csv"):
        if int(re.search(r"\((\d+)\)", p).group(1)) // 40 % 10 in ((0, 1, 2, 4) if side == "dev" else (6, 8, 9)) and md5(p) not in bad: out.append((p, q))
    out += [(p, q) for p, q in rows(f"{SETS}/smartdoc15/test-frames/manifest.csv") if p.split("/")[-3][-2:] in (("01", "02") if side == "dev" else ("04",)) and p.split("/")[-2][-1] in "123"][::12]; res = []
    for p, q in out:
        im = cv2.imread(p, cv2.IMREAD_COLOR | cv2.IMREAD_IGNORE_ORIENTATION); h, w = im.shape[:2]; m = .03 * max(w, h); (x0, y0), (x1, y1) = q.min(0) - m, q.max(0) + m
        c = [b for b in ((0, 0, x0, h), (x1, 0, w, h), (0, 0, w, y0), (0, y1, w, h)) if min(b[2] - b[0], b[3] - b[1]) > max(.22 * min(w, h), 300)]
        if c: res.append([p, [int(v) for v in max(c, key=lambda b: min(b[2] - b[0], b[3] - b[1]))]])
    return res

def synthetic(side, quick, seed, threads, part="all"):
    plain = part == "plain"
    d = f"{OUT}/scenes/{VERSION}-{seed}-{side}{'-plain' if plain else ''}{'-quick' if quick else ''}"; meta = f"{d}/scenes.json"
    if not os.path.exists(meta):
        os.makedirs(d, exist_ok=True); r = np.random.default_rng(seed); P = [v for v in pages(side) if not plain or v[2] > 205]; by = collections.defaultdict(list); [by[g].append(p) for p, g, _ in P]; dark = [(p, g) for p, g, m in P if m < 130]; S = photo_desks(side); G = sorted(by); r.shuffle(G); jobs, at = [], 0
        for paper, kinds, n in ((True, scenes.PLAINLY if plain else scenes.PAPER, 20 if quick else 100), (False, ["smooth"] if plain else scenes.EMPTY, 16 if quick else 80)):
            for k in kinds:
                D = [dark[i] for i in r.permutation(len(dark))] if k == "dark" else None
                for i in range(n):
                    if D: p, g = D[i % len(D)]
                    else: g = G[at % len(G)]; at += 1; p = by[g][r.integers(len(by[g]))]
                    more = [by[x][r.integers(len(by[x]))] for x in r.choice(G, 2)]; j = f"{'p' if paper else 'n'}-{k}-{i}"
                    jobs.append(dict(id=j, side=side, kind=k, paper=paper, pages=[p] + more, group=g if paper else j, seed=seed, photo=S[r.integers(len(S))] if k == "photo" else None, out=f"{d}/{j}.jpg"))
        with get_context("spawn").Pool(threads) as pool: R = pool.map(scenes.make, jobs, chunksize=4)
        print(side, "scenes", len(R), "without a view", sum(x is None for x in R), "groups", len(G), "pages", len(P), "dark pages", len(dark), "photo desks", len(S)); json.dump([x for x in R if x], open(meta, "w"))
    R = json.load(open(meta)); return [f"{d}/{x['id']}.jpg" for x in R], R

def iou(a, b):
    f = np.float32([[0, 0], [1000, 0], [1000, 1000], [0, 1000]]); A, B = (cv2.intersectConvexConvex(cv2.convexHull(np.float32(v) * 1000), f) for v in (a, b))
    if min(A[0], B[0]) <= 0: return 0.0
    i = cv2.intersectConvexConvex(A[1], B[1])[0]; return float(i / (A[0] + B[0] - i))
def corner_error(q, t, w, h):
    q, t = np.array(q) * [w, h], np.array(t) * [w, h]; ok = ((t > -1) & (t < [w + 1, h + 1])).all(1); diag = (np.linalg.norm(t[0] - t[2]) + np.linalg.norm(t[1] - t[3])) / 2
    return float(min(np.linalg.norm(np.roll(v, k, 0) - t, axis=1)[ok].mean() for v in (q, q[::-1]) for k in range(4)) / diag) if ok.any() else None
def judge(rec, got):
    """Adds what each path made of the photo. `shot`: the live scan would take it by itself (ScanLive.kt: at least a fifth of the frame, off the edges)."""
    for way in ("still", "live"):
        q = got[way]; e = {"found": q is not None}
        if q is not None: a = np.array(q); e["shot"] = bool(scenes.area(a) >= .2 and a.min() >= .012 and a.max() <= .988); e["device"] = iou(q, rec["device"]) if rec.get("device") else 0.0
        if rec["paper"]: e["iou"] = iou(q, rec["truth"]) if q is not None else 0.0; e["err"] = corner_error(q, rec["truth"], got["w"], got["h"]) if q is not None else None
        if q is not None: e["folded"] = len({(round(x, 4), round(y, 4)) for x, y in q}) < 4
        rec[way] = e
    rec.update({k: got[k] for k in ("sure", "share", "areas", "corners", "ms", "copy_ms", "live_ms")}, net_share=got["share"]); return rec

def ci(rows, f, n=1000):
    g = collections.defaultdict(list); [g[r["group"]].append(f(r)) for r in rows]; s = np.array([[sum(v), len(v)] for v in g.values()], float); m = s[:, 0].sum() / s[:, 1].sum()
    i = np.random.default_rng(1).integers(0, len(s), (n, len(s))); b = s[i].sum(1); lo, hi = np.percentile(b[:, 0] / b[:, 1], [2.5, 97.5]); return [round(float(v), 4) for v in (m, lo, hi)]
def score(rows, way):
    a, b = [r for r in rows if r["paper"]], [r for r in rows if not r["paper"]]; o = {}
    if a:
        e = [r[way]["err"] for r in a if r[way]["err"] is not None]
        o.update(photos=len(a), groups=len({r["group"] for r in a}), found=ci(a, lambda r: r[way]["found"]), iou=ci(a, lambda r: r[way]["iou"]), iou90=ci(a, lambda r: r[way]["iou"] >= .9), iou95=ci(a, lambda r: r[way]["iou"] >= .95), folded=ci(a, lambda r: r[way].get("folded", False)), wrong_place=ci(a, lambda r: r[way]["found"] and r[way]["iou"] < .5), corner_error_median=round(float(np.median(e)), 4) if e else None, corner_error_p90=round(float(np.percentile(e, 90)), 4) if e else None)
        if any("device" in r for r in a): o["took_device"] = ci(a, lambda r: r[way]["found"] and r[way].get("device", 0) > r[way]["iou"])
    if b: o.update(empty=len(b), false_find=ci(b, lambda r: r[way]["found"]), false_shot=ci(b, lambda r: r[way].get("shot", False)), false_on_device=ci(b, lambda r: r[way].get("device", 0) > .5) if any("device" in r for r in b) else None)
    return o
def report(rows, cuts):
    return {way: {"all": score(rows, way), **{c: {str(k): score([r for r in rows if f(r) == k], way) for k in sorted({f(r) for r in rows if f(r) is not None})} for c, f in cuts.items()}} for way in ("still", "live")}
def timing(rows): return {k: {"median": round(float(np.median([r[k] for r in rows])), 1), "p95": round(float(np.percentile([r[k] for r in rows], 95)), 1)} for k in ("ms", "copy_ms", "live_ms")}

def upright(p, t):
    """A label on the stored pixels, in shares of the photo turned upright by its EXIF orientation, as the app reads it."""
    from PIL import Image
    im = Image.open(p); w, h = im.size; o = im.getexif().get(274, 1); q = t / [w, h]; x, y = q[:, 0], q[:, 1]; assert o in (0, 1, 3, 6, 8), o
    return np.stack({3: (1 - x, 1 - y), 6: (1 - y, x), 8: (y, 1 - x)}.get(o, (x, y)), 1), o not in (0, 1)
def real(quick):
    """[(path, record)] of the labelled photos outside paper-net's training. `unseen_*` were scored by its author to report, and SmartDoc
    background 05 was looked at to improve the second run; `val_*` chose the weights; `extra_*` is SmartDoc nobody used: new scene, documents
    1-3 that training saw on other desks."""
    f = {"unseen_smartdoc03": "test-smartdoc", "seen_smartdoc05": "test-smartdoc", "unseen_mendeley": "test-mendeley", "unseen_mendeley_hard": "test-mendeley-hard", "val_smartdoc04": "val-smartdoc", "val_mendeley": "val-mendeley"}; out = []
    src = [(n, f"{SETS}/cache/{c}.csv") for n, c in f.items()] + [("extra_smartdoc03", f"{SETS}/smartdoc15/test-frames/manifest.csv"), ("extra_smartdoc05", f"{SETS}/smartdoc15/test-frames/manifest.csv"), ("extra_smartdoc00", f"{SETS}/smartdoc15/sample-frames/manifest.csv")]
    for n, c in src:
        L = []
        for l in open(c):
            v = l.strip().split(","); p = v[0]
            if "smartdoc" in n and p.split("/")[-3][-2:] != n[-2:]: continue
            if n in ("extra_smartdoc03", "extra_smartdoc05") and p.split("/")[-2][-1] not in "123": continue
            t, turned = upright(p, np.array(v[-8:], float).reshape(4, 2)); m = re.search(r"\((\d+)\)", p)
            L.append((p, dict(set=n, paper=True, truth=t.tolist(), turned=turned, group="/".join(p.split("/")[-3:-1]) if "smartdoc" in n else f"m{int(m.group(1)) // 10}")))
        out += L[::4] if quick else L
    return out

if __name__ == "__main__":
    A = ap.parse_args(); label = A.label or f"{A.side}{'-plain' if A.part == 'plain' else ''}{'-quick' if A.quick else ''}"
    if A.side == "real":
        L = real(A.quick); rows = [judge(r, g) for (_, r), g in zip(L, find([p for p, _ in L], A.threads))]; res = report(rows, {"set": lambda r: r["set"]}); un = [r for r in rows if r["set"].startswith("unseen_mendeley")]
        for way in ("still", "live"): del res[way]["all"]; res[way]["set"]["unseen_mendeley_both"] = score(un, way)
        t = [p for p, r in L if r["set"] == "unseen_mendeley"][:60]; res["time_one_thread"] = {"photos": len(t), **timing(find(t, 1))}; note = "REAL photos, sets kept out of paper-net's training; val_* chose its weights"
    else:
        paths, R = synthetic(A.side, A.quick, A.seed, A.threads, A.part); rows = [judge(r, g) for r, g in zip(R, find(paths, A.threads))]; has = lambda t: lambda r: t if t in r["tags"] else None
        size = lambda r: None if not r["paper"] else "0 under 10 %" if r["share"] < .1 else "a 10-20 %" if r["share"] < .2 else "b 20-40 %" if r["share"] < .4 else "c over 40 %"
        res = report(rows, {"kind": lambda r: r["kind"], "surface": lambda r: r["base"], "tag": lambda r: None, "page": lambda r: r.get("page"), "size": size, "screen": lambda r: r.get("screen"), "tilt": lambda r: None if not r["paper"] else "steep (over 30 degrees)" if r["tilt"] > .52 else "from above"})
        for way in ("still", "live"): res[way]["tag"] = {t: score([r for r in rows if t in r["tags"]], way) for t in sorted({t for r in rows for t in r["tags"]})}
        t = paths[:: max(1, len(paths) // 60)]; res["time_one_thread"] = {"photos": len(t), **timing(find(t, 1))}; note = "SYNTHETIC photos of private pages (private pictures, sums only here)"
    json.dump(rows, open(f"{OUT}/rows-{label}.json", "w")); keep = os.environ.get("DOC_BENCH_RESULTS") or f"{HERE}/../results"; os.makedirs(keep, exist_ok=True)
    onnx = f"{ROOT}/rust/crates/sw-ocr/assets/paper.onnx"
    json.dump({"what": note, "side": A.side, "part": A.part, "quick": A.quick, "seed": A.seed, "scenes": VERSION, "model_sha": hashlib.sha256(open(onnx, "rb").read()).hexdigest()[:12], "values": "[mean, low, high]: 95 % by group", **res}, open(f"{keep}/paper-{label}.json", "w"), indent=1)
    pc = lambda v: "      -      " if v is None else f"{100 * v[0]:5.1f} ({100 * v[1]:.0f}-{100 * v[2]:.0f})"
    for way in ("still", "live"):
        print(f"\n{way}: group  photos  found | IoU | IoU>=.9 | IoU>=.95 | corner err med/p90 || empty  false find | false shot")
        for c, v in res[way].items():
            for k, s in ({"": v} if c == "all" else v).items():
                print(f"{c:8}{k:26}", f"{s['photos']:5} {pc(s['found'])} | {pc(s['iou'])} | {pc(s['iou90'])} | {pc(s['iou95'])} | {s['corner_error_median']} / {s['corner_error_p90']}" if "photos" in s else " " * 60, f"|| {s['empty']:4} {pc(s['false_find'])} | {pc(s['false_shot'])}" if "empty" in s else "")
    print("time, one photo at a time:", res["time_one_thread"])
