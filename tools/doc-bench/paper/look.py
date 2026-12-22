"""What the synthetic photos are made of: desk surfaces, screens, page pictures. Two families, one a side: `dev` and
`held` share no drawing code for surfaces and screens, so a fix tuned to one family's look does not score on the other.
Nothing here comes from tools/paper-net/make_synth.py, which drew the network's training scenes."""
import cv2, numpy as np
T = 1400  # texture side, px

def noise(r, cells, amp=1.0, shape=(T, T)):
    c = (max(2, int(cells[0])), max(2, int(cells[1])))
    return cv2.resize(r.normal(0, amp, c).astype(np.float32), shape[::-1], interpolation=cv2.INTER_CUBIC)
def fractal(r, cy, cx, octaves=4):
    return sum(noise(r, (min(T, cy * 2 ** o), min(T, cx * 2 ** o)), .55 ** o) for o in range(octaves))
def mix(t, a, b):
    t = np.clip(t, 0, 1)[..., None]; return np.float32(a) * (1 - t) + np.float32(b) * t
def flat(c): return np.ones((T, T, 3), np.float32) * np.float32(c)
def grid(): return np.meshgrid(np.arange(T, dtype=np.float32), np.arange(T, dtype=np.float32))
def shade(im, m): return im * m[..., None]

# ---- desks. Every function gives T x T RGB 0..255 for about 80 x 80 cm.
WOODS = [((214, 180, 138), (176, 134, 92)), ((150, 104, 68), (104, 66, 40)), ((92, 62, 46), (54, 36, 28)), ((226, 206, 176), (198, 170, 134)), ((168, 160, 150), (128, 120, 112))]
PLAIN = [(58, 60, 66), (120, 124, 130), (34, 52, 84), (170, 150, 128), (92, 110, 92), (140, 50, 48), (28, 28, 30), (186, 178, 160)]
def dev_plain(r): return shade(flat(PLAIN[r.integers(len(PLAIN))]) + r.normal(0, 8, 3), 1 + .05 * fractal(r, 3, 3) + .02 * r.normal(0, 1, (T, T)))
def dev_white(r): return shade(flat(np.full(3, r.uniform(212, 244)) + r.normal(0, 5, 3)), 1 + .012 * fractal(r, 3, 3) + .006 * r.normal(0, 1, (T, T)))
def dev_wood(r):
    a, b = WOODS[r.integers(len(WOODS))]; im = mix(.5 + .28 * fractal(r, 60, 2, 5) + .1 * noise(r, (T, 12)), a, b)
    if r.random() < .5:  # boards, each its own shade
        n = r.integers(4, 9); s = np.repeat(r.normal(1, .07, n), T // n + 1)[:T].astype(np.float32)
        s[(np.arange(T) % (T // n + 1)) < 3] *= .45; im = im * s[:, None, None]
    return im
def dev_pattern(r):
    xx, yy = grid(); k = r.integers(4); a, b = np.float32(r.uniform(30, 235, 3)), np.float32(r.uniform(30, 235, 3))
    if k == 0: p = r.uniform(40, 130); im = mix(.5 * ((xx % p) < p / 2) + .5 * ((yy % p) < p / 2), a, (240, 238, 232))      # gingham
    elif k == 1: p = r.uniform(30, 160); im = mix(((xx + .2 * yy) % p < p * r.uniform(.2, .6)).astype(np.float32), a, b)      # stripes
    elif k == 2:                                                                                                          # tiles, each its own shade
        p = int(r.uniform(150, 420)); s = r.normal(1, .06, (T // p + 1, T // p + 1)).astype(np.float32); im = flat(a) * np.kron(s, np.ones((p, p), np.float32))[:T, :T, None]
        g = ((xx % p) < 7) | ((yy % p) < 7); im[g] = im[g] * .3 + 130
    else:                                                                                                                 # marble
        v = np.abs(fractal(r, 4, 4, 5) + .3 * fractal(r, 2, 2)); im = mix(np.exp(-v * 7) * .8, r.uniform(200, 240) * np.ones(3), r.uniform(70, 130) * np.ones(3))
    return shade(im, 1 + .02 * r.normal(0, 1, (T, T)))
def held_plain(r):
    c = np.float32([(76, 82, 88), (44, 44, 52), (150, 146, 138), (104, 74, 52), (36, 70, 66), (196, 170, 150), (88, 92, 128), (62, 40, 44)][r.integers(8)]) + r.normal(0, 7, 3)
    m = cv2.GaussianBlur(np.float32(r.random((T, T))), (0, 0), r.uniform(1.5, 5)); m = (m - m.mean()) / m.std()  # leather, felt, concrete
    return shade(flat(c), 1 + r.uniform(.02, .07) * m + .05 * noise(r, (2, 3)))
def held_white(r):
    m = cv2.GaussianBlur(np.float32(r.random((T, T))), (0, 0), 2); m = (m - m.mean()) / m.std()
    return shade(flat(np.full(3, r.uniform(208, 242)) + np.array([4, 0, -6]) * r.uniform(-1, 1.6)), 1 + r.uniform(.003, .015) * m + .015 * noise(r, (2, 2)))
def held_wood(r):
    a, b = np.float32(WOODS[r.integers(len(WOODS))]) + r.normal(0, 10, 3); xx, yy = grid()
    d = np.hypot((xx - r.uniform(-T, 2 * T)) * r.uniform(.03, .12), yy - r.uniform(-.5, 1.5) * T) + 26 * fractal(r, 3, 3, 3)  # year rings cut lengthwise
    im = mix(.5 + .35 * np.sin(d / r.uniform(5, 14)) + .1 * r.normal(0, 1, (T, 1)), a, b)
    if r.random() < .5:  # parquet: blocks turned by turns
        p = int(r.uniform(180, 360)); t = np.ascontiguousarray(np.rot90(im)); c = ((xx // p + yy // p) % 2 == 0); im = np.where(c[..., None], im, t); g = ((xx % p) < 3) | ((yy % p) < 3); im[g] *= .55
    return im
def held_pattern(r):
    k = r.integers(4); a = r.uniform(20, 235, 3)
    if k == 0:  # terrazzo
        im = flat(r.uniform(170, 235) * np.ones(3))
        for _ in range(500): c = r.uniform(0, T, 2); cv2.fillConvexPoly(im, np.int32(cv2.convexHull(np.float32(c + r.normal(0, r.uniform(4, 22), (6, 2))))), tuple(map(float, r.uniform(40, 210, 3))), cv2.LINE_AA)
    elif k == 1:  # spots
        im = flat(a); p = r.uniform(50, 150); f = tuple(map(float, r.uniform(20, 245, 3)))
        for i, y in enumerate(np.arange(0, T, p * .87)):
            for x in np.arange((i % 2) * p / 2, T, p): cv2.circle(im, (int(x), int(y)), int(p * .22), f, -1, cv2.LINE_AA)
    elif k == 2:  # herringbone
        im = flat(a * .5); w = int(r.uniform(40, 90)); L = w * 4
        for j in range(-6, T // w + 6):
            for i in range(-2, T // L + 3):
                for d in (1, -1):
                    c = np.array([i * L * 1.42 + (L * .71 if d < 0 else 0), j * w * 1.42]); u, v = np.array([.707, d * .707]) * L, np.array([-d * .707, .707]) * (w - 4)
                    cv2.fillConvexPoly(im, np.int32([c, c + u, c + u + v, c + v]), tuple(map(float, np.clip(a * r.uniform(.8, 1.15), 0, 255))), cv2.LINE_AA)
    else:  # cork, granite
        m = cv2.GaussianBlur(np.float32(r.random((T, T))), (0, 0), r.uniform(2, 7)); m = (m - m.mean()) / m.std(); im = mix(.5 + .35 * m, a, a * .45)
    return shade(im, 1 + .02 * r.normal(0, 1, (T, T)))
DESK = {s: {k: globals()[f"{s}_{k}"] for k in ("plain", "white", "wood", "pattern")} for s in ("dev", "held")}
def smooth(r, side):
    """One colour, next to no pattern: any hue, a third of them light, some grey."""
    k = r.random(); v = r.uniform(170, 238) if k < .35 else r.uniform(15, 175); c = np.full(3, v) + (r.normal(0, 3, 3) if r.random() < .35 else r.normal(0, 28, 3)); return shade(flat(np.clip(c, 8, 242)), 1 + r.uniform(0, .02) * fractal(r, 2, 2) + r.uniform(0, .012) * r.normal(0, 1, (T, T)))
def desk(r, side, kind): return np.clip(smooth(r, side) if kind == "smooth" else DESK[side][kind](r), 0, 255).astype(np.uint8)

# ---- what a screen shows, W x H; `doc` is a page picture for a reader window
def words(r, im, x0, y0, x1, y1, gap, c, fill=.45):
    for y in np.arange(y0, y1 - gap * fill, gap):
        x = x0
        while x < x1 - 8:
            w = r.uniform(1, 6) * gap; 
            if r.random() < .88: cv2.rectangle(im, (int(x), int(y)), (int(min(x + w, x1)), int(y + gap * fill)), c, -1)
            x += w + gap * .5
            if r.random() < .05: break
def col(r, a, b): return tuple(map(float, r.uniform(a, b, 3)))
def fit(im, doc, x0, y0, x1, y1):
    h, w = doc.shape[:2]; k = min((x1 - x0) / w, (y1 - y0) / h); w, h = max(2, int(w * k)), max(2, int(h * k)); x, y = int((x0 + x1 - w) / 2), int((y0 + y1 - h) / 2)
    im[y:y + h, x:x + w] = cv2.resize(doc, (w, h), interpolation=cv2.INTER_AREA)
def dev_screen(r, W, H, doc):
    k = r.integers(5); im = np.zeros((H, W, 3), np.float32)
    if k == 0: im[:] = col(r, 60, 110); fit(im, doc, W * .2, H * .06, W, H); im[: int(H * .06)] = col(r, 200, 240); cv2.rectangle(im, (0, int(H * .06)), (int(W * .16), H), col(r, 225, 245), -1); return im, "reader"
    if k == 1:  # an editor in the dark
        im[:] = col(r, 20, 45); im[:, : int(W * .15)] *= 1.3
        for y in np.arange(H * .05, H * .95, H * .03): x = W * (.18 + .04 * r.integers(4)); cv2.rectangle(im, (int(x), int(y)), (int(x + W * r.uniform(.05, .5)), int(y + H * .012)), col(r, 90, 230), -1)
        return im, "dark"
    if k == 2:  # a sheet of figures
        im[:] = 250; im[: int(H * .14)] = col(r, 190, 235)
        for x in np.arange(0, W, W / 14): cv2.line(im, (int(x), int(H * .14)), (int(x), H), (205, 205, 205), 1)
        for y in np.arange(H * .14, H, H / 32): cv2.line(im, (0, int(y)), (W, int(y)), (205, 205, 205), 1)
        words(r, im, 0, H * .16, W * .7, H * .8, H / 32, (90, 90, 90)); return im, "light"
    if k == 3:  # a picture or a film
        a, b = np.float32(col(r, 10, 240)), np.float32(col(r, 10, 240)); im = cv2.resize(np.float32(r.uniform(0, 255, (5, 8, 3))), (W, H), interpolation=cv2.INTER_CUBIC) * .5 + cv2.resize(np.float32([[a], [b]]), (W, H)) * .5; return np.clip(im, 0, 255), "picture"
    im[:] = 247; im[: int(H * .08)] = col(r, 40, 230); words(r, im, W * .2, H * .14, W * .8, H * .95, H * .028, (70, 70, 75)); cv2.rectangle(im, (int(W * .2), int(H * .3)), (int(W * .8), int(H * .55)), col(r, 40, 220), -1); return im, "light"
def held_screen(r, W, H, doc):
    k = r.integers(5); xx, yy = np.meshgrid(np.linspace(0, 1, W, dtype=np.float32), np.linspace(0, 1, H, dtype=np.float32))
    if k == 0: im = np.full((H, W, 3), r.uniform(30, 70), np.float32); fit(im, doc, W * .02, H * .1, W * .6, H * .97); fit(im, doc, W * .6, H * .1, W * .99, H * .97); return im, "reader"
    wall = mix(xx * r.uniform(-.5, 1) + yy * r.uniform(0, 1) + .15 * np.sin(6 * xx + 9 * yy * r.uniform(-1, 1)), col(r, 0, 255), col(r, 0, 255))
    if k == 1: 
        for i in range(r.integers(4, 20)): x, y = W * (.03 + .07 * (i // 6)), H * (.05 + .14 * (i % 6)); cv2.rectangle(wall, (int(x), int(y)), (int(x + W * .035), int(y + W * .035)), col(r, 60, 255), -1)
        wall[int(H * .95):] = wall[int(H * .95):] * .4 + 30; return wall, "picture"
    if k == 2:  # cards on a pale page
        im = np.full((H, W, 3), 240, np.float32)
        for i in range(3):
            for j in range(4): x, y = W * (.04 + .24 * j), H * (.12 + .3 * i); cv2.rectangle(im, (int(x), int(y)), (int(x + W * .21), int(y + H * .26)), (255, 255, 255), -1); cv2.rectangle(im, (int(x), int(y)), (int(x + W * .21), int(y + H * .14)), col(r, 40, 230), -1); words(r, im, x + 6, y + H * .16, x + W * .19, y + H * .25, H * .03, (120, 120, 120))
        return im, "light"
    if k == 3: im = np.full((H, W, 3), 12, np.float32); words(r, im, W * .02, H * .03, W * .7, H * r.uniform(.4, .95), H * .035, col(r, 120, 230)); return im, "dark"
    cv2.rectangle(wall, (int(W * .3), int(H * .2)), (int(W * .7), int(H * .8)), (250, 250, 250), -1); words(r, wall, W * .34, H * .3, W * .66, H * .7, H * .06, (80, 80, 90)); return wall, "light"  # a dialog
def screen(r, side, W, H, doc): im, k = {"dev": dev_screen, "held": held_screen}[side](r, W, H, doc); return np.clip(im, 0, 255).astype(np.uint8), k
def outside(r, side, W, H):
    """A window with its bars, the day behind it."""
    if side == "dev": sky = cv2.resize(np.float32([[[205, 226, 250]], [[250, 252, 255]], [[150, 176, 140]]]), (W, H), interpolation=cv2.INTER_CUBIC); bars = [(0, .5)]
    else:
        sky = np.full((H, W, 3), r.uniform(215, 255), np.float32)
        for i in range(6): x = r.uniform(0, W); cv2.rectangle(sky, (int(x), int(H * r.uniform(.3, .8))), (int(x + W * r.uniform(.1, .3)), H), col(r, 110, 210), -1)
        bars = [(0, .33), (0, .67), (1, .5)]
    f = max(4, int(W * .04)); c = col(r, 190, 245) if r.random() < .6 else col(r, 40, 110)
    for ax, t in bars:
        p = int((W, H)[ax] * t); cv2.rectangle(sky, (p - f // 2, 0) if ax == 0 else (0, p - f // 2), (p + f // 2, H) if ax == 0 else (W, p + f // 2), c, -1)
    cv2.rectangle(sky, (0, 0), (W, H), c, f * 2); return np.clip(sky, 0, 255).astype(np.uint8)
def keys(r, W, H, base):
    im = np.full((H, W, 3), base, np.float32); n = 15; k = W / n; c = tuple(float(v) for v in (np.ones(3) * (30 if base > 90 else base * .5 + 40)))
    for y in range(int(H / k)):
        for x in range(n): cv2.rectangle(im, (int(x * k + k * .1), int(y * k + k * .1)), (int((x + 1) * k - k * .1), int((y + 1) * k - k * .1)), c, -1)
    return im.astype(np.uint8)
def fake_page(r):
    """A drawn page, for looking at scenes without a private document in them."""
    W, H = [(990, 1400), (990, 1400), (1400, 788), (500, 1400), (1400, 880)][r.integers(5)]; dark = r.random() < .2
    im = np.full((H, W, 3), 255, np.float32); ink = (30, 30, 34)
    if dark: im[:] = col(r, 10, 110); ink = (235, 235, 235)
    cv2.rectangle(im, (int(W * .1), int(H * .06)), (int(W * r.uniform(.4, .9)), int(H * .1)), col(r, 20, 160) if not dark else ink, -1)
    words(r, im, W * .1, H * .15, W * .9, H * r.uniform(.4, .95), 26, ink)
    if r.random() < .4: cv2.rectangle(im, (int(W * .1), int(H * .5)), (int(W * .9), int(H * .75)), col(r, 60, 235), -1)
    return im.astype(np.uint8)
