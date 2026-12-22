#!/usr/bin/env python3
"""Draw desks (pegboard, planks, tiles, cloth, plain) and printed pages (text, tables, tinted boxes, folds, blank)
for paper-net's composites. usage: make_synth.py <cache dir> [count]. Writes synbg.npy and syndoc.npy, 256x256 RGB."""
import sys
from multiprocessing import Pool
import cv2, numpy as np
S = 256

def smooth(r, cells, amp):
    return cv2.resize(r.normal(0, amp, (cells, cells)).astype(np.float32), (S, S), interpolation=cv2.INTER_CUBIC)

def desk(seed):
    r = np.random.default_rng(seed); kind = r.integers(6)
    base = np.array([[205, 175, 135], [150, 105, 70], [225, 220, 212], [120, 120, 125], [60, 65, 75], [235, 232, 225], [90, 60, 45]][r.integers(7)], np.float32) + r.normal(0, 18, 3)
    im = np.ones((S, S, 3), np.float32) * base
    if kind in (0, 1, 2):  # wood grain, for planks and pegboard too
        g = np.cumsum(r.normal(0, 1, S)); g = (g - cv2.GaussianBlur(g.astype(np.float32).reshape(1, -1), (0, 0), 12).ravel()) * r.uniform(1, 5)
        wob = smooth(r, 5, r.uniform(1, 5)); xx, yy = np.meshgrid(np.arange(S, dtype=np.float32), np.arange(S, dtype=np.float32))
        im += np.interp(((xx + wob) % S).ravel(), np.arange(S), g).reshape(S, S, 1)
    if kind == 0:  # pegboard
        step, rad = r.uniform(10, 28), r.uniform(1.2, 4); ox, oy = r.uniform(0, step, 2)
        for y in np.arange(oy, S, step):
            for x in np.arange(ox, S, step):
                cv2.circle(im, (int(x * 16), int(y * 16)), int(rad * 16), tuple(float(v) for v in base * r.uniform(.1, .35)), -1, cv2.LINE_AA, 4)
    elif kind in (1, 3):  # planks or tiles
        step = r.integers(35, 130); d = float(r.uniform(-60, 50)); off = int(r.integers(step))
        for x in range(off, S, step): cv2.line(im, (x, 0), (x, S), tuple(float(v) for v in base + d), int(r.integers(1, 3)), cv2.LINE_AA)
        if kind == 3:
            for y in range(off, S, step): cv2.line(im, (0, y), (S, y), tuple(float(v) for v in base + d), int(r.integers(1, 3)), cv2.LINE_AA)
    elif kind == 4:  # cloth
        yy, xx = np.mgrid[:S, :S]; f = r.uniform(.3, 1.5)
        im += ((np.sin(xx * f) + np.sin(yy * f)) * r.uniform(2, 12))[..., None]
    if r.random() < .25:  # desk edge
        a, b = r.integers(0, S, 2); pts = np.array([[a, 0], [S, 0], [S, S], [b, S]], np.int32); cv2.fillPoly(im, [pts], tuple(float(v) for v in r.uniform(20, 235, 3)))
    if r.random() < .3:  # things lying about
        for _ in range(r.integers(1, 4)):
            c = r.uniform(0, S, 2); cv2.ellipse(im, tuple(int(v) for v in c), tuple(int(v) for v in r.uniform(6, 45, 2)), float(r.uniform(0, 180)), 0, 360, tuple(float(v) for v in r.uniform(10, 240, 3)), -1, cv2.LINE_AA)
    im += r.normal(0, r.uniform(0, 7), (S, S, 1)) + smooth(r, 4, r.uniform(0, 12))[..., None]
    if r.random() < .5: im = np.rot90(im)
    return np.clip(im, 0, 255).astype(np.uint8)

def page(seed):
    r = np.random.default_rng(seed + 10**6); im = np.ones((S, S, 3), np.float32) * (r.uniform(225, 253) + r.normal(0, 4, 3))
    ink = tuple(float(v) for v in r.uniform(10, 90, 3) * [1, 1, 1])
    kind = r.integers(5)
    if kind == 4 and r.random() < .5: im[:] = r.uniform(20, 235, 3)  # coloured leaflet or card
    m = int(r.uniform(12, 40)); y = m
    if kind in (1, 4):  # a tinted box or panel, the thing not to mistake for the sheet
        for _ in range(r.integers(1, 3)):
            x0, y0 = r.integers(0, 90, 2); x1, y1 = r.integers(150, S + 1, 2)
            cv2.rectangle(im, (int(x0), int(y0)), (int(x1), int(y1)), tuple(float(v) for v in (np.ones(3) * r.uniform(150, 225) if r.random() < .5 else r.uniform(20, 240, 3))), -1 if r.random() < .75 else 2)
    if kind == 2:  # table
        x0, y0, x1, y1 = m, int(r.integers(m, 120)), S - m, int(r.integers(150, S - m)); n, k = r.integers(3, 14), r.integers(2, 6)
        for t in np.linspace(y0, y1, n): cv2.line(im, (x0, int(t)), (x1, int(t)), ink, 1)
        for t in np.linspace(x0, x1, k): cv2.line(im, (int(t), y0), (int(t), y1), ink, 1)
    if kind != 3:  # text
        gap = r.uniform(5, 12); end = r.uniform(.4, 1) * (S - m)
        while y < end:
            x = m
            while x < S - m - 6:
                w = int(r.uniform(4, 20)); cv2.rectangle(im, (x, int(y)), (min(x + w, S - m), int(y + gap * .4)), ink, -1); x += w + int(r.uniform(2, 5))
                if r.random() < .06: break
            y += gap * (2 if r.random() < .1 else 1)
    for _ in range(r.integers(0, 3)):  # folds
        t = int(r.uniform(60, 196)); g = np.zeros((S, S), np.float32); s = r.uniform(4, 14)
        if r.random() < .5: g[t:] = s
        else: g[:, t:] = s
        im += (g - s / 2)[..., None]
    return np.clip(im + r.normal(0, 2, (S, S, 1)), 0, 255).astype(np.uint8)

if __name__ == "__main__":
    out, n = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 3000
    with Pool() as p:
        np.save(f"{out}/synbg.npy", np.stack(p.map(desk, range(n), chunksize=32)))
        np.save(f"{out}/syndoc.npy", np.stack(p.map(page, range(n), chunksize=32)))
