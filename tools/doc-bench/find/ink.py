"""Seals already on a page: labelled set and the cheapest detector.
  ink.py --side S --crops       loose colour blobs of the signing pages, and the signed places, as numbered pictures to label
  ink.py --side S --score       the detector below against the labels → results/sign-ink-<side>.json
The prototype. The app has its own finder since (redPatches in web/pdf-editor.html), measured by seal.mjs."""
import sys, collections
sys.path.insert(0, __file__.rsplit("/", 1)[0])
from common import *
import cv2, numpy as np
side = sys.argv[sys.argv.index("--side") + 1]; D = f"{OUT}/sign/{side}"
def page(k):
    z = json.load(open(f"{D}/{k}.json")); im = cv2.imread(f"{D}/{k}.png"); return im, im.shape[1] / z["w"]
def blobs(im, s, ratio, sat, join):
    """red ink: red over green and blue; near pieces joined; → boxes in points with shape numbers"""
    b, g, r = [im[..., i].astype(np.float32) for i in range(3)]; hi = np.maximum(np.maximum(r, g), b)
    m = ((r > ratio * g) & (r > (1 + (ratio - 1) * .5) * b) & ((hi - np.minimum(g, b)) / np.maximum(hi, 1) > sat)).astype(np.uint8)
    q = max(1, int(join * s)); n, lab, st, _ = cv2.connectedComponentsWithStats(cv2.dilate(m, np.ones((q, q), np.uint8)), connectivity=8); out = []
    for i in range(1, n):
        x, y, w, h, _ = st[i]; on = (lab[y:y + h, x:x + w] == i) & (m[y:y + h, x:x + w] > 0); a = int(on.sum())
        if w / s < 16 or h / s < 16 or w / s > 150 or h / s > 150 or a < 40: continue
        ys, xs = np.nonzero(on); x0, x1, y0, y1 = xs.min(), xs.max() + 1, ys.min(), ys.max() + 1; w, h = x1 - x0, y1 - y0; on = on[y0:y1, x0:x1]
        cell = cv2.resize(on.astype(np.float32), (6, 6), interpolation=cv2.INTER_AREA) > .02                  # ink spread over the box, not in a corner
        edge = np.count_nonzero(np.diff(on.astype(np.int8), axis=1)) / h                                      # strokes crossed by a row
        out.append({"box": [round(float(v) / s, 1) for v in (x + x0, y + y0, x + x1, y + y1)], "aspect": round(w / h, 2), "fill": round(a / (w * h), 3), "spread": round(float(cell.mean()), 2), "cross": round(float(edge), 1)})
    return out
def detect(im, s):
    return [c for c in blobs(im, s, 1.25, .18, 2.5) if 20 <= min(c["box"][2] - c["box"][0], c["box"][3] - c["box"][1]) and max(c["box"][2] - c["box"][0], c["box"][3] - c["box"][1]) <= 110
            and .5 <= c["aspect"] <= 1.6 and .07 <= c["fill"] <= .8 and c["spread"] >= .7 and c["cross"] >= 4]
if __name__ == "__main__":
    T = json.load(open(f"{D}/truth.json"))
    if "--crops" in sys.argv:
        items = []
        for r in T:
            im, s = page(r["k"]); B = [c["box"] for c in blobs(im, s, 1.12, .1, 3)]
            for p in r["places"]:
                b = p["box"]
                if p["signed"] and not any(c[0] < b[2] + 6 and c[2] > b[0] - 6 and c[1] < b[3] + 6 and c[3] > b[1] - 6 for c in B): B.append([b[0] - 25, b[1] - 14, b[2] + 25, b[3] + 14])
            for b in B:
                cx, cy = (b[0] + b[2]) / 2, (b[1] + b[3]) / 2; R = max(b[2] - b[0], b[3] - b[1]) / 2 + 12
                x0, y0, x1, y1 = [int(v * s) for v in (cx - R, cy - R, cx + R, cy + R)]; pad = cv2.copyMakeBorder(im, 400, 400, 400, 400, cv2.BORDER_CONSTANT, value=(225, 225, 225))
                c = cv2.resize(pad[y0 + 400:y1 + 400, x0 + 400:x1 + 400], (128, 128), interpolation=cv2.INTER_AREA); cv2.putText(c, str(len(items)), (2, 13), 0, .45, (200, 0, 0), 1); items.append({"k": r["k"], "box": [round(v, 1) for v in b], "crop": c})
        for j in range(0, len(items), 130):
            S = np.full((10 * 132, 13 * 132, 3), 255, np.uint8)
            for i, it in enumerate(items[j:j + 130]): y, x = i // 13 * 132, i % 13 * 132; S[y:y + 128, x:x + 128] = it["crop"]
            cv2.imwrite(f"{D}/ink-{j // 130}.png", S)
        json.dump([{"k": i["k"], "box": i["box"]} for i in items], open(f"{D}/ink.json", "w")); print(side, len(items))
    if "--score" in sys.argv:
        I = json.load(open(f"{D}/ink.json")); M = json.load(open(f"{OUT}/sign/ink-marks.json"))[side]; what = {n: w for w in ("seal", "sign", "logo", "skip") for n in M[w]}; by = collections.defaultdict(list)
        for n, i in enumerate(I): by[i["k"]].append((what.get(n, "other"), n, i["box"]))
        hit, C, places, err = set(), collections.Counter(), [0, 0], []
        inside = lambda a, b: b[0] <= (a[0] + a[2]) / 2 <= b[2] and b[1] <= (a[1] + a[3]) / 2 <= b[3]
        for r in T:
            im, s = page(r["k"])
            for c in detect(im, s):
                near = sorted(((w != "seal", w, n) for w, n, b in by[r["k"]] if inside(c["box"], b) or inside(b, c["box"])))
                if near and near[0][1] == "seal": hit.add(near[0][2]); C["seal"] += 1
                else: C[near[0][1] if near else "other"] += 1; err.append((r["k"], near[0][1] if near else "other", c))
        n = len(M["seal"]); bad = C["logo"] + C["other"] + C["sign"]
        res = {"side": side, "pages": len(T), "labelled": {"seals": n, "signatures": len(M["sign"]), "logo_look_alikes": len(M["logo"])}, "found_seals": len(hit), "recall": round(len(hit) / n, 3), "false": bad, "false_on": {k: C[k] for k in ("logo", "sign", "other")}, "pages_with_false": len({e[0] for e in err if e[1] != "skip"})}
        json.dump(res, open(f"{RESULTS}/sign-ink-{side}.json", "w"), indent=1); print(res)
        if side == "dev": print("missed", [(m, blobs(*page(I[m]["k"]), 1.25, .18, 2.5) and [c for c in blobs(*page(I[m]["k"]), 1.25, .18, 2.5) if inside(c["box"], I[m]["box"])]) for m in M["seal"] if m not in hit]); print("false", [(e[0], e[1], e[2]) for e in err][:40])
