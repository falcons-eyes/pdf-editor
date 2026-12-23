#!/usr/bin/env python3
"""Draw places with NO sheet of paper in them, for paper-net: monitors, laptops, tablets, phones, televisions, windows, framed pictures,
keyboards, mugs, pens, on desks and before walls. They are its scenes without a sheet and, with a sheet pasted on, what lies beside one.
A page shown on a screen is not paper: what tells them apart is the rim, so a large device keeps its rim in the frame (without it
the picture is a sheet on a smooth desk, and the label a lie). Only drawn pages and the training sheets of prep.py appear on the screens.
usage: make_rooms.py <cache dir> [count]. Writes synslide.npy (pages that are not white, for sheets), synroom.npy (training) and synroom-val.npy (600, other seeds), 256x256 RGB."""
import sys
from multiprocessing import Pool
import cv2, numpy as np
import make_synth
S = make_synth.S = 512  # drawn at twice the size, then averaged down
UNIT = np.float32([[0, 0], [1, 0], [1, 1], [0, 1]]); DOC = None

def start(cache):
    global DOC; cv2.setNumThreads(1); DOC = [np.load(f"{cache}/{n}.npy", mmap_mode="r") for n in ("syndoc", "doc")]
def hue(r, lo=0, hi=255): return tuple(float(v) for v in r.uniform(lo, hi, 3))
def grey(r, lo, hi): v = r.uniform(lo, hi); return tuple(float(x) for x in v + r.normal(0, 4, 3))

def lines(r, im, x, y, w, h, c, gap):
    """Text as thin bars, some lines short, some left out."""
    t = y
    while t < y + h - gap:
        if r.random() < .85: cv2.line(im, (int(x), int(t)), (int(x + w * r.choice([1, 1, .97, r.uniform(.2, .9)])), int(t)), c, max(1, int(gap * .4)))
        t += gap
def page(r):
    d = DOC[int(r.random() < .4)]; return np.asarray(d[r.integers(len(d))], np.float32)
def content(r, w, h):
    """What a screen shows."""
    k = r.integers(8); dark = r.random() < .4; bg = grey(r, 8, 55) if dark else grey(r, 225, 255); ink = grey(r, 140, 230) if dark else grey(r, 30, 120); im = np.ones((h, w, 3), np.float32) * np.float32(bg)
    if k == 0: a = r.uniform(0, 255, (int(r.integers(2, 6)), int(r.integers(2, 6)), 3)).astype(np.float32); im = np.clip(cv2.resize(a, (w, h), interpolation=cv2.INTER_CUBIC), 0, 255)  # a picture
    elif k == 1: im[:] = hue(r) if r.random() < .5 else bg  # nothing much, or off
    elif k in (2, 3):  # one page, or some side by side, in a reader
        im[:] = grey(r, 40, 215); n = int(r.integers(1, 4)); ph = h * r.uniform(.7, 1.0); pw = min(ph * r.uniform(.68, .8), w / n * .95)
        for i in range(n): x = int((i + .5) * w / n - pw / 2); y = int((h - ph) * r.random()); p = cv2.resize(page(r), (max(2, int(pw)), max(2, int(ph))), interpolation=cv2.INTER_AREA); im[y:y + p.shape[0], max(0, x):max(0, x) + p.shape[1]] = p[: h - y, : w - max(0, x)]
    elif k == 4: lines(r, im, w * r.uniform(.02, .3), h * .08, w * r.uniform(.4, .68), h * .9, ink, r.uniform(7, 20))  # text over the whole window
    elif k == 5:  # a table
        for x in np.linspace(0, w, int(r.integers(4, 14))): cv2.line(im, (int(x), 0), (int(x), h), ink, 1)
        for y in np.linspace(0, h, int(r.integers(6, 26))): cv2.line(im, (0, int(y)), (w, int(y)), ink, 1)
    elif k == 6:  # boxes and pictures, a site
        for _ in range(int(r.integers(4, 16))): x, y = r.uniform(0, w), r.uniform(0, h); cv2.rectangle(im, (int(x), int(y)), (int(x + w * r.uniform(.08, .4)), int(y + h * r.uniform(.05, .35))), hue(r), -1)
        lines(r, im, w * .1, h * .5, w * .5, h * .4, ink, 14)
    else: im[:] = hue(r); x, y = w * r.uniform(.05, .4), h * r.uniform(.05, .4); cv2.rectangle(im, (int(x), int(y)), (int(x + w * .5), int(y + h * .5)), grey(r, 235, 255), -1); lines(r, im, x + 14, y + 20, w * .4, h * .4, grey(r, 30, 120), 13)  # a window over a wallpaper
    if r.random() < .5: im[: int(h * r.uniform(.03, .09))] = grey(r, 20, 240)
    if r.random() < .3: im[-int(h * r.uniform(.04, .08)):] = grey(r, 20, 240)
    if r.random() < .25: im[:, : int(w * r.uniform(.08, .25))] = grey(r, 20, 240)
    im = im * r.uniform(.45, 1.15) + r.uniform(0, 18)
    if r.random() < .3: a = r.uniform(0, np.pi); yy, xx = np.mgrid[:h, :w]; im = im + (r.uniform(4, 18) * np.sin((xx * np.cos(a) + yy * np.sin(a)) * r.uniform(.2, 1.2)))[..., None]  # moire
    if r.random() < .3: im = im + 90 * np.clip(cv2.resize(np.float32(r.normal(0, 1, (3, 4))), (w, h), interpolation=cv2.INTER_CUBIC) - .6, 0, 1)[..., None]  # the lamp in the glass
    return np.clip(im, 0, 255)
def pane(r, w, h):
    """A window: daylight or night, bars, blinds or curtains."""
    im = cv2.resize(np.float32([hue(r, 170, 255), hue(r, 150, 255), hue(r, 60, 230)] if r.random() < .8 else [hue(r, 0, 40)] * 3)[:, None], (w, h), interpolation=cv2.INTER_LINEAR)
    for _ in range(int(r.integers(0, 6))): x, y = r.uniform(0, w), h * r.uniform(.3, 1); cv2.ellipse(im, (int(x), int(y)), (int(r.uniform(10, w * .3)), int(r.uniform(10, h * .3))), 0, 0, 360, hue(r, 40, 230), -1)
    if r.random() < .5: im = cv2.GaussianBlur(im, (0, 0), r.uniform(2, 9))
    c = grey(r, 180, 250) if r.random() < .6 else grey(r, 25, 120); t = int(r.uniform(5, 18))
    for x in np.linspace(0, w, int(r.integers(1, 5)) + 1)[1:-1]: cv2.line(im, (int(x), 0), (int(x), h), c, t)
    for y in np.linspace(0, h, int(r.integers(1, 4)) + 1)[1:-1]: cv2.line(im, (0, int(y)), (w, int(y)), c, t)
    if r.random() < .2: g = r.uniform(9, 26); im[(np.arange(h) % g) < g * .55] = grey(r, 160, 240)
    if r.random() < .2: b = int(w * r.uniform(.1, .3)); f = np.float32(hue(r, 90, 235)); im[:, :b] = f * (.85 + .15 * np.sin(np.arange(b) * .4))[None, :, None]
    cv2.rectangle(im, (0, 0), (w - 1, h - 1), c, t * 2); return np.clip(im * r.uniform(.8, 1.4), 0, 255)
def board(r, w, h):
    k = w / int(r.integers(11, 17)); base = r.uniform(15, 235); im = np.full((h, w, 3), base, np.float32); c = grey(r, 10, 60) if base > 90 or r.random() < .5 else grey(r, 90, 200)
    for y in np.arange(k * .3, h - k * .6, k):
        for x in np.arange(k * .3, w - k * .6, k): cv2.rectangle(im, (int(x), int(y)), (int(x + k * .72), int(y + k * .72)), c, -1)
    return im

def outline(r, cx, cy, w, h, turn, slant):
    """A w x h piece about (cx, cy), turned, its sides drawn together as if seen at a slant."""
    q = (UNIT - .5) * [w, h]; a, b = r.normal(0, slant, 2); q = q / (1 + q[:, :1] / w * a + q[:, 1:] / h * b); q[:, 0] += q[:, 1] * r.normal(0, slant * .5); c, s = np.cos(turn), np.sin(turn); return np.float32(q @ np.float32([[c, s], [-s, c]]) + [cx, cy])
def lay(im, tex, q):
    M = cv2.getPerspectiveTransform(UNIT * np.float32([tex.shape[1], tex.shape[0]]), q); m = np.zeros((S, S), np.uint8); cv2.fillPoly(m, [np.int32(np.clip(q, -9000, 9000) * 16)], 255, cv2.LINE_AA, 4); a = (np.float32(m) / 255)[..., None]
    im[:] = im * (1 - a) + cv2.warpPerspective(np.float32(tex), M, (S, S), flags=cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE) * a
def under(r, im, q, deep=.5):
    m = np.zeros((S, S), np.uint8); cv2.fillPoly(m, [np.int32(np.clip(q + r.normal(0, 7, 2), -9000, 9000))], 255); im *= (1 - deep * r.random() * cv2.GaussianBlur(np.float32(m) / 255, (0, 0), r.uniform(2, 14)))[..., None]
def within(q, u0, v0, u1, v1): return np.float32(cv2.perspectiveTransform(np.float32([[[u0, v0], [u1, v0], [u1, v1], [u0, v1]]]), cv2.getPerspectiveTransform(UNIT, q))[0])

def thing(r, im, kind, size, cx, cy):
    """One thing of about `size` (share of the frame's side) at (cx, cy)."""
    L = size * S; up = r.normal(0, .06) if r.random() < .85 else r.uniform(-.5, .5); flat = r.uniform(-np.pi, np.pi) if r.random() < .6 else r.normal(0, .15); sl = r.uniform(.05, .35); case = grey(r, 8, 60) if r.random() < .65 else grey(r, 120, 245)
    def lit(q, w, h, e, chin):
        W = 560; H = max(40, int(W * h / w)); t = content(r, W, H); edge = grey(r, 8, 90) if t.mean() > 170 else case  # a pale screen in a pale rim could be a sheet
        lay(im, np.full((8, 8, 3), edge, np.float32), q); lay(im, t, within(q, e, e * w / h, 1 - e, 1 - max(e, chin) * w / h))
    if kind in ("monitor", "tv"):
        w, h = L, L * r.choice([.5625, .5625, .625, .75, .42]); q = outline(r, cx, cy, w, h, up, sl)
        if r.random() < .85: b = (q[2] + q[3]) / 2; d = (q[3] - q[0]) / np.linalg.norm(q[3] - q[0]); n = np.float32([-d[1], d[0]]); f = b + d * h * r.uniform(.12, .4); t = w * r.uniform(.03, .12); lay(im, np.full((8, 8, 3), np.float32(case) * .8, np.float32), np.float32([b - n * t, b + n * t, f + n * t, f - n * t])[[1, 0, 3, 2]]); e = w * r.uniform(.12, .25); cv2.ellipse(im, tuple(int(v) for v in f), (int(e), int(e * r.uniform(.15, .5))), 0, 0, 360, case, -1, cv2.LINE_AA)
        lit(q, w, h, r.uniform(.01, .04), r.uniform(.01, .07))
    elif kind == "laptop":
        w, h = L, L * r.uniform(.56, .7); q = outline(r, cx, cy - h * .5, w, h, up, sl); d = (q[3] - q[0] + q[2] - q[1]) / 2; k = r.uniform(.35, 1.0); o = r.uniform(-.05, .25) * (q[2] - q[3]); b = np.float32([q[3], q[2], q[2] + d * k + o, q[3] + d * k - o]); under(r, im, b); lay(im, np.full((8, 8, 3), case, np.float32), b); lay(im, board(r, 500, 200), within(b, .05, .08, .95, .6))
        if r.random() < .8: lay(im, np.full((8, 8, 3), np.float32(case) * r.uniform(.85, 1.1), np.float32), within(b, .34, .66, .66, .95))
        lit(q, w, h, r.uniform(.01, .04), r.uniform(.01, .07))
    elif kind in ("tablet", "phone"):
        w, h = L * (r.uniform(.66, .78) if kind == "tablet" else r.uniform(.45, .52)), L; w, h = (h, w) if r.random() < .4 else (w, h); q = outline(r, cx, cy, w, h, flat, sl); under(r, im, q)
        if kind == "phone" and r.random() < .5: lay(im, np.full((8, 8, 3), np.float32(case) * min(1, 90 / np.mean(case)), np.float32), q)  # its back, never as pale as a blank sheet
        else: lit(q, w, h, r.uniform(.015, .07), 0)
    elif kind == "window": w, h = L, L * r.uniform(.6, 1.7); lay(im, pane(r, 400, max(80, int(400 * h / w))), outline(r, cx, cy, w, h, up, sl))
    elif kind == "frame":
        w, h = L, L * r.uniform(.65, 1.5); q = outline(r, cx, cy, w, h, up, sl); under(r, im, q); e = r.uniform(.03, .12); lay(im, np.full((8, 8, 3), hue(r, 10, 230), np.float32), q); a = np.clip(cv2.resize(np.float32(r.uniform(0, 255, (int(r.integers(3, 7)), int(r.integers(3, 7)), 3))), (300, 300), interpolation=cv2.INTER_CUBIC), 0, 255)
        if r.random() < .5: lay(im, np.full((8, 8, 3), grey(r, 215, 250), np.float32), within(q, e, e * w / h, 1 - e, 1 - e * w / h)); e *= 2.2
        lay(im, a, within(q, e, e * w / h, 1 - e, 1 - e * w / h))
    elif kind == "keys": w = L; h = L * r.uniform(.28, .42); q = outline(r, cx, cy, w, h, flat, sl); under(r, im, q); lay(im, board(r, 520, int(520 * h / w)), q)
    elif kind == "mat": w = L; h = L * r.uniform(.4, .9); q = outline(r, cx, cy, w, h, flat, sl); under(r, im, q); c = np.float32(hue(r, 5, 200)); lay(im, np.full((8, 8, 3), c * min(1, 115 / c.mean()), np.float32), q)
    elif kind == "mug": e = L * .22; under(r, im, outline(r, cx, cy, 2 * e, 2 * e, 0, 0)); c = hue(r, 15, 240); d = r.normal(0, e * .8, 2); cv2.line(im, (int(cx), int(cy)), (int(cx + d[0]), int(cy + d[1])), c, int(2 * e), cv2.LINE_AA); cv2.circle(im, (int(cx), int(cy)), int(e), tuple(min(255., v * 1.1) for v in c), -1, cv2.LINE_AA); cv2.circle(im, (int(cx), int(cy)), int(e * .85), hue(r, 5, 110), -1, cv2.LINE_AA)
    elif kind == "pen": a = flat; d = np.float32([np.cos(a), np.sin(a)]) * L * .3; cv2.line(im, (int(cx - d[0]), int(cy - d[1])), (int(cx + d[0]), int(cy + d[1])), hue(r), max(2, int(L * .03)), cv2.LINE_AA)
    else: p = np.cumsum(r.normal(0, L * .12, (9, 2)), 0) + [cx, cy]; t = np.linspace(0, 8, 90); cv2.polylines(im, [np.int32(np.stack([np.interp(t, np.arange(9), cv2.GaussianBlur(np.float32(p[:, i:i + 1]), (1, 5), 1.2).ravel()) for i in (0, 1)], 1))], False, hue(r, 5, 200), int(r.integers(2, 8)), cv2.LINE_AA)

def room(seed):
    r = np.random.default_rng(seed + 5 * 10**7); im = make_synth.desk(int(r.integers(1 << 30))).astype(np.float32); k = r.random(); wall = None
    if r.random() < .5:  # a wall behind the desk
        wall = S * r.uniform(.1, .85); t = r.normal(0, .06); w = (np.ones((S, S, 3), np.float32) * np.float32(grey(r, 40, 250) if r.random() < .7 else hue(r, 30, 240)) + make_synth.smooth(r, 3, 9)[..., None]) if r.random() < .8 else make_synth.desk(int(r.integers(1 << 30))).astype(np.float32); yy, xx = np.mgrid[:S, :S]; im = np.where((yy < wall + (xx - S / 2) * t)[..., None], w, im)
    im = np.ascontiguousarray(im)
    if k < .78:  # one to three large things, the first one the main one
        for i in range(int(r.choice([1, 1, 1, 2, 2, 3]))):
            kind = r.choice(["monitor", "tv", "laptop", "tablet", "phone", "window", "frame"], p=[.27, .05, .22, .14, .06, .18, .08]); size = r.uniform(.3, 1.0) if i == 0 else r.uniform(.2, .6); m = max(.04, .54 - size / 2); c = r.uniform(.5 - m, .5 + m, 2) if size > .6 or r.random() < .7 else r.uniform(.05, .95, 2); thing(r, im, kind, size, c[0] * S, c[1] * S)
    for _ in range(int(r.choice([0, 0, 1, 2, 3, 5])) if k < .78 else int(r.integers(0, 8)) if k < .93 else 0): thing(r, im, r.choice(["keys", "mat", "mug", "pen", "cord", "phone"]), r.uniform(.12, .6), *(r.uniform(0, 1, 2) * S))
    return cv2.resize(np.clip(np.nan_to_num(im), 0, 255).astype(np.uint8), (256, 256), interpolation=cv2.INTER_AREA)

def slide(seed):
    """A page that is not white: a slide or a cover, dark or coloured, with pale or dark text, boxes and pictures."""
    r = np.random.default_rng(seed + 9 * 10**7); a, b = np.float32(hue(r, 5, 120) if r.random() < .65 else hue(r, 60, 240)), r.normal(0, 25, 3); im = a + np.linspace(0, 1, S, dtype=np.float32)[:, None, None] * b * np.ones((S, S, 3), np.float32); im = np.ascontiguousarray(im.astype(np.float32)); ink = grey(r, 190, 250) if a.mean() < 130 else grey(r, 10, 70)
    if r.random() < .4: x, y = r.uniform(0, .5, 2) * S; w, h = r.uniform(.25, .6, 2) * S; p = np.clip(cv2.resize(np.float32(r.uniform(0, 255, (4, 5, 3))), (int(w), int(h)), interpolation=cv2.INTER_CUBIC), 0, 255); im[int(y):int(y) + int(h), int(x):int(x) + int(w)] = p[: S - int(y), : S - int(x)]
    for _ in range(int(r.integers(0, 4))): x, y = r.uniform(.03, .7, 2) * S; cv2.rectangle(im, (int(x), int(y)), (int(x + r.uniform(.1, .4) * S), int(y + r.uniform(.05, .3) * S)), hue(r), -1 if r.random() < .7 else 2)
    if r.random() < .3: t = int(S * r.uniform(.08, .25)); im[:t] = hue(r)
    x = r.uniform(.05, .15) * S; cv2.line(im, (int(x), int(S * .14)), (int(x + r.uniform(.2, .7) * S), int(S * .14)), ink, int(r.uniform(8, 26)))
    if r.random() < .8: lines(r, im, x, S * r.uniform(.22, .5), S * r.uniform(.3, .85) - x, S * r.uniform(.2, .6), ink, r.uniform(9, 34))
    return cv2.resize(np.clip(np.nan_to_num(im), 0, 255).astype(np.uint8), (256, 256), interpolation=cv2.INTER_AREA)

if __name__ == "__main__":
    out, n = sys.argv[1], int(sys.argv[2]) if len(sys.argv) > 2 else 9000
    with Pool(6, start, (out,)) as p:
        np.save(f"{out}/synslide.npy", np.stack(p.map(slide, range(2500), chunksize=16)))
        np.save(f"{out}/synroom.npy", np.stack(p.map(room, range(n), chunksize=16))); np.save(f"{out}/synroom-val.npy", np.stack(p.map(room, range(10**7, 10**7 + 600), chunksize=16)))
