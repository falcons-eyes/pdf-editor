"""Why the finder errs, DEVELOPMENT photos only: python -I tools/doc-bench/paper/diagnose.py [--label baseline-dev]. Needs run.py --side dev
(and --side real, whose val_* photos chose the weights) first. Runs paper.onnx itself and asks: would another certainty limit help, is the
sheet among the areas the network marked when the wrong one was taken, what do those areas look like. Prints sums only."""
import collections, json, os, sys
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE); sys.argv = [sys.argv[0], "--side", "dev"] + sys.argv[1:]
import cv2, numpy as np, onnxruntime as ort
import run
A = run.ap.parse_args(); rows = json.load(open(f"{run.OUT}/rows-{A.label or 'baseline-dev'}.json")); d = f"{run.OUT}/scenes/{run.VERSION}-{A.seed}-dev"; val = [r for r in json.load(open(f"{run.OUT}/rows-baseline-real.json")) if r["set"].startswith("val_")]
o = ort.SessionOptions(); o.intra_op_num_threads = 4; net = ort.InferenceSession(f"{run.ROOT}/rust/crates/sw-ocr/assets/paper.onnx", o)
P, E = [r for r in rows if r["paper"]], [r for r in rows if not r["paper"]]; pc = lambda v: f"{100 * float(np.mean(v)):.1f}"; dev = ("monitor", "laptop", "tablet", "window")
print("photos with a sheet", len(P), "without", len(E))
print("\nlimit on mean certainty (now 0.80): false finds, sheets at IoU>=.9 kept, and the same on paper-net's real val photos")
for t in (.8, .9, .94, .96, .98, .99, .995): print(t, pc([r["still"]["found"] and r["sure"] >= t for r in E]), pc([r["still"]["iou"] >= .9 and r["sure"] >= t for r in P]), pc([r["still"]["iou"] >= .9 and r["sure"] >= t for r in val]))
print("\nlimit on the weakest corner's certainty")
for t in (0, .1, .2, .3, .4, .5, .6): f = lambda r: r["corners"] is not None and min(r["corners"]) >= t; print(t, pc([r["still"]["found"] and f(r) for r in E]), pc([r["still"]["iou"] >= .9 and f(r) for r in P]), pc([r["still"]["iou"] >= .9 and f(r) for r in val]))

print("\ncorners in another order (paper_bench.rs, `reordered`): found, IoU, >=.9, >=.95, answers naming a corner twice")
for n, v in (("sheets", P), ("real val", val)):
    for w in ("still", "reordered"): print(f"{n:9} {w:9}", pc([r[w]["found"] for r in v]), pc([r[w]["iou"] for r in v]), pc([r[w]["iou"] >= .9 for r in v]), pc([r[w]["iou"] >= .95 for r in v]), pc([r[w].get("folded", False) for r in v]))
print("by kind, share at IoU>=.9:", {k: (pc([r["still"]["iou"] >= .9 for r in P if r["kind"] == k]), pc([r["reordered"]["iou"] >= .9 for r in P if r["kind"] == k])) for k in run.scenes.PAPER})

def look(r):
    """The network's areas in a scene: at several cuts, what of the sheet they cover and what else they take."""
    im = cv2.imread(f"{d}/{r['id']}.jpg")[:, :, ::-1]; x = cv2.resize(im, (256, 256), interpolation=cv2.INTER_AREA); m = net.run(None, {"x": (x.transpose(2, 0, 1)[None] / 255).astype(np.float32)})[0][0][0]; g = cv2.resize(im.min(2), (128, 128), interpolation=cv2.INTER_AREA); out = {}
    t = np.zeros((128, 128), np.uint8)
    if r["paper"]: cv2.fillConvexPoly(t, np.int32(np.array(r["truth"]) * 128), 1)
    for cut in (.5, .8, .9, .95):
        k, lab, st, _ = cv2.connectedComponentsWithStats((m > cut).astype(np.uint8), connectivity=4); C = []
        for j in range(1, k):
            if st[j, 4] < .03 * 128 * 128: continue
            c = lab == j; i = (c & (t > 0)).sum(); C.append(dict(size=int(st[j, 4]), sure=float(m[c].mean()), clip=float((g[c] > 250).mean()), recall=float(i / max(1, t.sum())), pure=float(i / st[j, 4]), iou=float(i / max(1, t.sum() + st[j, 4] - i))))
        out[cut] = sorted(C, key=lambda c: -c["size"])
    return out
L = {r["id"]: look(r) for r in rows}
print("\nwhat stays wrong (IoU < .9) with the corners in order, by the area it came from"); T = collections.defaultdict(collections.Counter)
for r in P:
    if r["reordered"]["iou"] >= .9: continue
    C = L[r["id"]][.5]
    T[r["kind"]]["nothing marked" if not C else "area right (IoU>=.9), corners wrong" if C[0]["iou"] >= .9 else "another area is the sheet" if any(c["iou"] >= .8 for c in C[1:]) else "area is not the sheet" if C[0]["recall"] < .1 else "joined with something else" if C[0]["pure"] < .88 and C[0]["recall"] >= .8 else "part of the sheet" if C[0]["pure"] >= .88 else "part of the sheet and something else"] += 1
for k in run.scenes.PAPER: print(f"{k:8}", dict(T[k].most_common()))
print("\nbeside a device: the largest area is the sheet (IoU>=.8), any area is, by the cut that makes areas")
two = [r for r in P if r["kind"] in dev]
for cut in (.5, .8, .9, .95): print(cut, pc([bool(L[r["id"]][cut]) and L[r["id"]][cut][0]["iou"] >= .8 for r in two]), pc([any(c["iou"] >= .8 for c in L[r["id"]][cut]) for r in two]), " surest:", pc([bool(L[r["id"]][cut]) and max(L[r["id"]][cut], key=lambda c: c["sure"])["iou"] >= .8 for r in two]))
print("\nno sheet, falsely found: the outline is the device itself (IoU>.7); found by what it shows")
for k in ("clutter",) + dev: e = [r for r in E if r["kind"] == k and r["still"]["found"]]; print(k, len(e), pc([r["still"]["device"] > .7 for r in e]) if e else "-", {s: f"{sum(r['still']['found'] for r in E if r['kind'] == k and r.get('screen') == s)}/{sum(r['kind'] == k and r.get('screen') == s for r in E)}" for s in sorted({r["screen"] for r in E if r["kind"] == k and "screen" in r})})
print("\nrejecting blown-out areas: share of the area with every channel over 250 (false finds left, good sheets kept)")
for t in (.1, .2, .3, .5): f = lambda r: bool(L[r["id"]][.5]) and L[r["id"]][.5][0]["clip"] <= t; print(t, pc([r["still"]["found"] and f(r) for r in E]), pc([r["still"]["iou"] >= .9 and f(r) for r in P]), "of", pc([r["still"]["iou"] >= .9 for r in P]))
