"""Turn the drawn candidate pages and their text layers into truth, and fix the sample.

  python -I tools/doc-bench/ocr/truth.py [--jobs 6]     after pages.py and render.mjs

For each page: each letter's place (pdf.js's own glyph origins where they pair up with the run, else the run's measured
widths), dropped when the drawn page has no ink there; letters joined into pieces of a line (a piece ends at a gap over
1.6 letter heights). Writes truth/<page>.json {w, h, segs: [{t, x0[], x1[], b, h, cell, exact (per letter: placed by its glyph)}], ignore: [boxes]} and
sample.json (the first two passing pages a document). An existing sample.json is never changed. Prints counts only.
"""
import gzip, json, os, sys, unicodedata as U
from collections import Counter
from multiprocessing import Pool
import cv2, numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import DATA, FILL, OUT, fold
cv2.setNumThreads(1)

def letters(P, G, s):
    """[(char, x0, x1, base, h, space before, exact, order)], and the boxes of turned text."""
    u = P["text"].encode("utf-16-le", "surrogatepass"); units = [u[i:i + 2] for i in range(0, len(u), 2)]
    g = np.array(G["glyphs"], float).reshape(-1, 3); g = g[np.argsort(g[:, 1], kind="stable")]
    gy = g[:, 1]; pos = {}
    text = b"".join(units)
    def places(r):
        ox, oy, dx, dy, ux, uy, h, cum = P["runs"][r][:8]; X, H = ox * s, h * s; c = np.array(cum) * s
        a, z = np.searchsorted(gy, [oy * s - 0.1 * H, oy * s + 0.1 * H]); near = g[a:z]
        near = near[(near[:, 0] > X - 0.15 * H) & (near[:, 0] < X + c[-1] + 0.05 * H)]
        xs = np.unique(np.round(near[:, 0], 0)); return X + c, xs, H, oy * s
    out, turned, sp, i, n = [], [], True, 0, len(units); byrun = {}
    for k, at in enumerate(P["map"]):
        if at: byrun.setdefault(at[0], {})[at[1]] = units[k]
    for r, chars in byrun.items():
        ox, oy, dx, dy, ux, uy, h, cum = P["runs"][r][:8]
        if abs(dy) > 0.05 or dx < 0: continue
        c, xs, H, _ = places(r); m = len(cum) - 1
        ink = [k for k in range(m) if chars.get(k, b" \0").decode("utf-16-le", "replace").strip()]
        x0, x1, exact = c[:-1].copy(), c[1:].copy(), False
        for ks in (list(range(m)), ink):
            if len(xs) == len(ks) and len(ks) and np.abs(xs - c[ks]).max() < 1.5 * H + 0.1 * (c[-1] - c[0]):
                x0[ks] = xs; exact = True
                nx = np.append(x0[ks][1:], c[-1]); w = np.maximum(c[1:][ks] - c[:-1][ks], 0.25 * H)
                x1[ks] = np.minimum(nx, x0[ks] + np.maximum(w * 1.15, 0.3 * H)); break
        pos[r] = (x0, x1, H, oy * s, exact)
    while i < n:
        at = P["map"][i]; c = units[i].decode("utf-16-le", "replace"); j = i + 1
        if 0xD800 <= int.from_bytes(units[i], "little") < 0xDC00 and j < n: c = (units[i] + units[j]).decode("utf-16-le", "replace"); j += 1
        if not at or not c.strip(): sp = True; i = j; continue
        while j < n and P["map"][j]:  # NFD Hangul, combining marks
            d = units[j].decode("utf-16-le", "replace"); e = U.normalize("NFC", c + d)
            if len(e) > 1 or len(d.strip()) == 0: break
            c = e; j += 1
        r = at[0]; run = P["runs"][r]
        if r not in pos:
            X, Y, H = run[0] * s, run[1] * s, run[6] * s; k = run[7]
            p = [(X + run[2] * k[at[1]] * s + v * run[4] * H, Y + run[3] * k[at[1]] * s + v * run[5] * H) for v in (-.3, 1)]; e = k[min(at[1] + 1, len(k) - 1)] * s
            p += [(X + run[2] * e + v * run[4] * H, Y + run[3] * e + v * run[5] * H) for v in (-.3, 1)]
            turned.append([min(q[0] for q in p), min(q[1] for q in p), max(q[0] for q in p), max(q[1] for q in p)])
        else:
            x0, x1, H, b, ex = pos[r]; z = P["map"][j - 1][1] if j - 1 > i and P["map"][j - 1][0] == r else at[1]
            f = fold(U.normalize("NFC", c))
            a, w = x0[at[1]], (max(x1[z], x0[at[1]]) - x0[at[1]]) / max(1, len(f))
            for q, d in enumerate(f):
                if d != " ": out.append((d, a + q * w, a + (q + 1) * w, b, H, sp and q == 0, ex, len(out)))
        sp = False; i = j
    return out, turned

def segments(L):
    """Pieces of a line: each letter linked to its nearest neighbour on the right."""
    n = len(L); x0 = np.array([l[1] for l in L]); x1 = np.array([l[2] for l in L]); b = np.array([l[3] for l in L]); h = np.array([l[4] for l in L])
    top, bot = b - 0.8 * h, b + 0.2 * h; nxt = np.full(n, -1); prv = {}
    for i in range(n):
        d = x0 - x1[i]; m = np.minimum(h, h[i]); ov = np.minimum(bot, bot[i]) - np.maximum(top, top[i])
        ok = (x0 > x0[i] + 0.05 * h[i]) & (ov > 0.5 * m) & (d > -0.6 * m) & (d < np.where(m / np.maximum(h, h[i]) < 0.8, 0.35, 1.6) * m)
        if ok.any():
            k = np.nonzero(ok)[0]; j = k[np.argmin(x0[k] + 2 * np.abs(b[k] - b[i]))]
            if j not in prv or x0[prv[j]] < x0[i]: 
                if j in prv: nxt[prv[j]] = -1
                nxt[i] = j; prv[j] = i
    segs = []
    for i in range(n):
        if i in prv: continue
        s, k = [], i
        while k >= 0: s.append(k); k = nxt[k]
        segs.append(s)
    return segs

def page(c):
    pid = f"{c['doc']}_{c['page']}"; f = f"{OUT}/clean/{pid}"
    if not os.path.exists(f + ".json"): return pid, "not drawn", 0
    G = json.load(open(f + ".json")); P = json.loads(gzip.open(f"{DATA}/index/{c['doc']}.json.gz").read())["pages"][c["page"]]
    img = cv2.imread(f + ".png", 0); H, W = img.shape
    L, turned = letters(P, G, G["s"])
    if len(turned) > len(L): return pid, "turned page", 0
    keep, off, blank, dup, seen = [], 0, 0, 0, {}
    for l in L:
        ch, a, z, b, h = l[:5]; mx, my = (a + z) / 2, b - 0.35 * h
        if not (0 <= mx < W and 0 <= my < H): off += 1; continue
        k = (ch, round(mx / (0.3 * h + 1)), round(b / (0.3 * h + 1)))
        if any(abs(o[0] - mx) < 0.15 * h and abs(o[1] - b) < 0.15 * h for o in seen.get(ch, [])): dup += 1; continue
        box = img[max(0, int(b - 0.85 * h)):int(b + 0.2 * h) + 1, max(0, int(a)):int(z) + 1]
        if box.size == 0 or int(box.max()) - int(box.min()) < 40: blank += 1; continue
        seen.setdefault(ch, []).append((mx, b)); keep.append(l)
    n = len(keep) + off + blank
    fill = {k for m in FILL.finditer("".join(l[0] for l in keep)) for k in range(*m.span())}
    keep = [l for k, l in enumerate(keep) if k not in fill]
    if len(keep) < 50: return pid, "under 50 visible letters", 0
    if off + blank > 0.05 * n: return pid, "over 5 % of the letters off the page or without ink", 0
    pics = [p for p in G["pics"] if p[2] - p[0] > 8 and p[3] - p[1] > 8]
    m = np.zeros((H // 8 + 1, W // 8 + 1), bool)
    for p in pics: m[max(0, int(p[1] / 8)):max(0, int(p[3] / 8)), max(0, int(p[0] / 8)):max(0, int(p[2] / 8))] = True
    if m.mean() > 0.5: return pid, "pictures over half the page", 0
    segs = []
    for s in segments(keep):
        ls = [keep[k] for k in s]; t, x0, x1, e = "", [], [], []
        for q, l in enumerate(ls):
            if q:
                g = l[1] - ls[q - 1][2]; hh = min(l[4], ls[q - 1][4])
                if (l[5] and g > 0.05 * hh) or g > 0.3 * hh: t += " "; x0.append(ls[q - 1][2]); x1.append(max(l[1], ls[q - 1][2])); e.append("0")
            t += l[0]; x0.append(l[1]); x1.append(l[2]); e.append("01"[l[6]])
        hs = np.array([l[4] for l in ls])
        segs.append({"t": t, "x0": np.round(x0, 1).tolist(), "x1": np.round(x1, 1).tolist(), "b": round(float(np.median([l[3] for l in ls])), 1), "h": round(float(np.median(hs)), 1), "exact": "".join(e), "o": min(l[7] for l in ls)})
    segs.sort(key=lambda s: s["o"])
    A = np.array([[s["x0"][0], s["x1"][-1], s["b"], s["h"]] for s in segs])
    for s, (a, z, b, h) in zip(segs, A):  # a table cell: two or more other pieces on its row, and none of them long
        r = np.nonzero(np.abs(A[:, 2] - b) < 0.5 * h)[0]; s["cell"] = bool(len(r) >= 3)
    json.dump({"w": W, "h": H, "segs": segs, "pics": pics, "ignore": [[round(v, 1) for v in b] for b in turned]}, open(f"{OUT}/truth/{pid}.json", "w"))
    return pid, None, {"letters": len(keep), "exact": sum(s["exact"].count("1") for s in segs), "off": off, "blank": blank, "dup": dup, "rulers": len(fill), "turned": len(turned), "segs": len(segs), "cells": sum(s["cell"] for s in segs)}

if __name__ == "__main__":
    os.makedirs(f"{OUT}/truth", exist_ok=True)
    C = json.load(open(f"{OUT}/candidates.json")); jobs = int(sys.argv[sys.argv.index("--jobs") + 1]) if "--jobs" in sys.argv else 6
    with Pool(jobs) as p: R = p.map(page, C, chunksize=4)
    why, tot, n, out = {"dev": Counter(), "held": Counter()}, Counter(), Counter(), []
    for c, (pid, bad, v) in zip(C, R):
        why[c["side"]][bad or "passed"] += 1
        if bad: continue
        tot.update(v)
        if n[c["doc"]] < 2: n[c["doc"]] += 1; out.append({**c, "id": pid})
    print({k: dict(v) for k, v in why.items()}); print(dict(tot))
    if not os.path.exists(f"{OUT}/sample.json"): json.dump(out, open(f"{OUT}/sample.json", "w"))
    S = json.load(open(f"{OUT}/sample.json"))
    for side in ("dev", "held"): s = [p for p in S if p["side"] == side]; print(side, "pages", len(s), "documents", len({p["doc"] for p in s}), "groups", len({p["group"] for p in s}))
