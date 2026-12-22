"""Synthetic photos of pages with known corners, drawn in space: a pinhole camera over a desk with a wall behind it, sheets
(flat, curled, dog-eared), monitors, laptops, tablets, windows and small things as flat pieces in centimetres; then light,
shadow, lens and JPEG. tools/paper-net (the training scenes) pastes flat pictures at 256 x 256 instead and has no
screens or windows. See run.py."""
import cv2, json, math, os, zlib, numpy as np
import look
cv2.setNumThreads(1)
np.seterr(divide="ignore", over="ignore", invalid="ignore")  # numpy 2.0 on Apple silicon raises these for sound matmuls
PAPER = ["plain", "wood", "pattern", "white", "photo", "clutter", "dark", "curl", "dogear", "cut", "papers", "monitor", "laptop", "tablet", "window"]
PLAINLY = ["smooth", "far", "fill", "turned"]  # scored apart (run.py --part plain): a white sheet and nothing else, on smooth desks or (the last three, half of them) others
EMPTY = ["desk", "clutter", "monitor", "laptop", "tablet", "window"]
V = lambda *a: np.array(a, float)
def rz(t): c, s = math.cos(t), math.sin(t); return np.array([[c, -s, 0], [s, c, 0], [0, 0, 1.]])
def area(q): q = np.asarray(q); return abs(np.sum(q[:, 0] * np.roll(q[:, 1], -1) - np.roll(q[:, 0], -1) * q[:, 1])) / 2
def seen(q, W, H):
    """Share of the W x H frame a quad covers, and the share of the quad inside it."""
    a, p = cv2.intersectConvexConvex(cv2.convexHull(np.float32(q)), np.float32([[0, 0], [W, 0], [W, H], [0, H]])); return a / (W * H), a / max(area(q), 1e-6)

class Cam:
    def __init__(s, eye, at, roll, f, W, H):
        z = at - eye; z /= np.linalg.norm(z); up = V(0, 0, 1) if abs(z[2]) < .999 else V(0, 1, 0); x = np.cross(z, up); x /= np.linalg.norm(x); y = np.cross(z, x)
        c, q = math.cos(roll), math.sin(roll); s.R = np.stack([c * x + q * y, -q * x + c * y, z]); s.eye, s.f, s.W, s.H = eye, f, W, H
    def px(s, P):
        v = (np.atleast_2d(P) - s.eye) @ s.R.T; s.near = v[:, 2].min(); w = np.maximum(v[:, 2:], 1e-3); return v[:, :2] / w * s.f + [s.W / 2, s.H / 2]
    def sees(s, P): q = s.px(P); return s.near > 3, q

class Scene:
    def __init__(s, cam, r, sun): s.c, s.r, s.sun = cam, r, sun; s.im = np.zeros((cam.H, cam.W, 3), np.float32); s.em = np.zeros((cam.H, cam.W), np.float32); s.wall = None
    def room(s, desk, wall, yw, cm):
        """Desk (z = 0) to the wall at y = yw, both endless; `cm` is what one texture side covers."""
        c = s.c; u, v = np.meshgrid(np.arange(c.W) - c.W / 2 + .5, np.arange(c.H) - c.H / 2 + .5); d = np.stack([u / c.f, v / c.f, np.ones_like(u)], -1) @ c.R
        td = np.where(d[..., 2] < -1e-6, -c.eye[2] / np.minimum(d[..., 2], -1e-6), 1e9); tw = np.where(d[..., 1] > 1e-6, (yw - c.eye[1]) / np.maximum(d[..., 1], 1e-6), 1e9)
        on = tw < td; t = np.minimum(np.minimum(td, tw), 1e5)[..., None]; p = c.eye + t * d
        def tex(im, a, b, k): return cv2.remap(im, np.float32(a % 1e4 * k), np.float32(b % 1e4 * k), cv2.INTER_LINEAR, borderMode=cv2.BORDER_REFLECT)
        k = desk.shape[0] / cm; th = s.r.uniform(-.2, .2); X, Y = p[..., 0] * math.cos(th) - p[..., 1] * math.sin(th) + 500, p[..., 0] * math.sin(th) + p[..., 1] * math.cos(th) + 500
        # reflect by hand: remap only takes coordinates below 32768
        fold = lambda a: np.abs((a / cm) % 2 - 1) * (cm - .2)
        s.im[:] = tex(desk, fold(X), fold(Y), k)
        if on.any(): s.im[on] = tex(wall, fold(p[..., 0]), fold(p[..., 2]), k)[on]
    def put(s, col, a, glow=0.0): a3 = a[..., None]; s.im = s.im * (1 - a3) + col * a3; s.em = s.em * (1 - a) + glow * a
    def quad(s, tex, P, glow=0.0, alpha=None, light=1.0):
        """`tex` on the quad P (4 points in space, from the texture's top-left, clockwise)."""
        ok, q = s.c.sees(P)
        if not ok or not (seen(q, s.c.W, s.c.H)[0] > 0): return q
        h, w = tex.shape[:2]; k = math.sqrt(area(q) / (w * h))
        if k < .7: 
            z = (max(2, int(w * k * 1.2)), max(2, int(h * k * 1.2))); tex = cv2.resize(tex, z, interpolation=cv2.INTER_AREA); alpha = None if alpha is None else cv2.resize(alpha, z, interpolation=cv2.INTER_AREA); w, h = z
        M = cv2.getPerspectiveTransform(np.float32([[0, 0], [w, 0], [w, h], [0, h]]), np.float32(q)); sz = (s.c.W, s.c.H)
        col = cv2.warpPerspective(tex, M, sz, flags=cv2.INTER_LINEAR, borderMode=cv2.BORDER_REPLICATE).astype(np.float32) * light; a = s.poly(q)
        if alpha is not None: a = a * cv2.warpPerspective(alpha, M, sz, flags=cv2.INTER_LINEAR)
        s.put(col, a, glow); return q
    def poly(s, q):
        m = np.zeros((s.c.H, s.c.W), np.uint8); cv2.fillPoly(m, [np.int32(np.round(np.clip(q, -20000, 20000) * 16))], 255, cv2.LINE_AA, 4); return np.float32(m) / 255
    def shadow(s, P, lift, soft, deep):
        """The shadow of a thing with outline P, `lift` cm over the desk."""
        P = np.array(P, float); P[:, :2] += s.sun * lift; P[:, 2] = 0; ok, q = s.c.sees(P)
        if ok: m = cv2.GaussianBlur(s.poly(cv2.convexHull(np.float32(q))[:, 0]), (0, 0), max(.8, soft)); s.im *= (1 - deep * m * (1 - s.em))[..., None]
    def block(s, x, y, w, l, h, th, top, side):
        """A box on the desk: `top` a texture, `side` a colour."""
        b = V([-w / 2, l / 2, 0], [w / 2, l / 2, 0], [w / 2, -l / 2, 0], [-w / 2, -l / 2, 0]) @ rz(th).T + [x, y, 0]; t = b + [0, 0, h]
        s.shadow(t, h, 3 + 2 * h, .45)
        for i in sorted(range(4), key=lambda i: -np.linalg.norm((b[i] + b[(i + 1) % 4]) / 2 - s.c.eye)):
            j = (i + 1) % 4; s.quad(np.full((4, 4, 3), side, np.uint8), np.stack([t[i], t[j], b[j], b[i]]), light=.6 + .1 * i)
        return s.quad(top, t)
    def mug(s, x, y, rad, h, c):
        a = np.linspace(0, 2 * math.pi, 40); b = np.stack([x + rad * np.cos(a), y + rad * np.sin(a), 0 * a], 1); t = b + [0, 0, h]; s.shadow(t, h * .6, 9, .4)
        for P, k in ((np.vstack([b, t]), .75), (t, 1.05), (V(x, y, h) + (t - V(x, y, h)) * .86, .3)):
            ok, q = s.c.sees(P)
            if ok: s.put(np.float32(c) * k, s.poly(cv2.convexHull(np.float32(q))[:, 0]))
    def cable(s, pts, w, c):
        ok, q = s.c.sees(pts)
        if ok: m = np.zeros((s.c.H, s.c.W), np.uint8); cv2.polylines(m, [np.int32(q * 16)], False, 255, max(1, int(w * s.c.f / np.linalg.norm(s.c.eye))), cv2.LINE_AA, 4); s.put(np.float32(c), np.float32(m) / 255)
    def sheet(s, tex, P0, curl, lift, alpha=None):
        """A sheet with corners P0 on the desk. `curl`: height along its length. Its corners in the frame."""
        n = 1 if curl == "flat" else 28; u = np.linspace(0, 1, n + 1); z = {"flat": u * 0, "arch": lift * 4 * u * (1 - u), "end": lift * np.maximum(0, (u - .45) / .55) ** 2, "folds": lift * .5 * np.abs((u * 3 + 1) % 2 - 1)}[curl]
        A = P0[0] + (P0[3] - P0[0]) * u[:, None] + V(0, 0, 1) * z[:, None]; B = P0[1] + (P0[2] - P0[1]) * u[:, None] + V(0, 0, 1) * z[:, None]
        s.shadow(np.vstack([A, B]), .35 + z.max() * .5, 2 + 2 * z.max(), .4); h = tex.shape[0]; ln = np.linalg.norm(P0[3] - P0[0]); sl = np.diff(z) * n / ln
        order = np.argsort([-np.linalg.norm((A[i] + B[i]) / 2 - s.c.eye) for i in range(n)]); d = (P0[3] - P0[0])[:2] / ln @ s.sun
        for i in order:
            a, b = int(u[i] * h), max(int(u[i] * h) + 2, int(u[i + 1] * h)); s.quad(tex[a:b], np.stack([A[i], B[i], B[i + 1], A[i + 1]]), alpha=None if alpha is None else alpha[a:b], light=float(np.clip(1 - .5 * sl[i] * d * 2 - .15 * abs(sl[i]), .6, 1.15)))
        return s.c.px(np.stack([A[0], B[0], B[-1], A[-1]]))

def stand(cx, y, z0, w, h, yaw, lean):
    """A panel standing on the desk or hanging, facing the viewer, leaning back by `lean`."""
    return V([-w / 2, math.sin(lean) * h, math.cos(lean) * h], [w / 2, math.sin(lean) * h, math.cos(lean) * h], [w / 2, 0, 0], [-w / 2, 0, 0]) @ rz(yaw).T + [cx, y, z0]
def inner(P, a, b=None):
    """P drawn in by share a at the sides and top, b at the bottom."""
    b = a if b is None else b; f = lambda u, v: (P[0] * (1 - u) + P[1] * u) * (1 - v) + (P[3] * (1 - u) + P[2] * u) * v; k = np.linalg.norm(P[1] - P[0]) / np.linalg.norm(P[3] - P[0])
    return np.stack([f(a, a * k), f(1 - a, a * k), f(1 - a, 1 - b * k), f(a, 1 - b * k)])
def flatq(x, y, w, l, th, z=0.): return V([-w / 2, l / 2, z], [w / 2, l / 2, z], [w / 2, -l / 2, z], [-w / 2, -l / 2, z]) @ rz(th).T + [x, y, 0]

def device(kind, side, r, x, y, th):
    """Pieces (what, corners) of a device, and the outline a finder could take for paper."""
    if kind == "monitor": w = r.uniform(48, 68); h = w * r.choice([.5625, .625, .42 if side == "held" else .5625]); P = stand(x, y, r.uniform(5, 14), w, h, th, r.uniform(0, .2)); return dict(P=P, S=inner(P, r.uniform(.006, .03), r.uniform(.01, .06)), foot=flatq(x, y + 5, 22, 16, th))
    if kind == "laptop": w = r.uniform(29, 37); d = w * r.uniform(.64, .72); b = flatq(x, y - d / 2, w, d, 0) - [x, y, 0]; b = b @ rz(th).T + [x, y, 0]; P = stand(x, y, .8, w, d * .95, th, r.uniform(.15, .6)); return dict(P=P, S=inner(P, r.uniform(.01, .03), r.uniform(.015, .05)), base=b + [0, 0, .8])
    if kind == "tablet": w, d = r.uniform(16, 22), r.uniform(23, 29); w, d = (d, w) if r.random() < .5 else (w, d); P = flatq(x, y, w, d, th, .6); return dict(P=P, S=inner(P, r.uniform(.02, .06)))
    if kind == "window": w, h = r.uniform(70, 130), r.uniform(80, 130); P = stand(x, y - .5, r.uniform(8, 45), w, h, 0, 0); return dict(P=P, S=P)
def draw_device(s, kind, D, side, r, page):
    w = 1100; L = lambda a, b: np.linalg.norm(a - b); hgt = lambda P: max(20, int(w * L(P[0], P[3]) / L(P[0], P[1]))); c = r.choice([22, 30, 45, 190, 225] if side == "held" else [18, 24, 34, 60, 170])
    if kind == "window": s.quad(look.outside(r, side, w, hgt(D["P"])), D["P"], glow=1.0, light=r.uniform(.95, 1.5)); return "window"
    if "foot" in D: s.shadow(D["foot"], 1, 6, .5); s.quad(np.full((8, 8, 3), c, np.uint8), D["foot"], light=.9); m = (D["P"][2] + D["P"][3]) / 2; s.quad(np.full((8, 8, 3), c, np.uint8), np.stack([m + [-3, 2, 4], m + [3, 2, 4], [m[0] + 3, m[1] + 4, 0], [m[0] - 3, m[1] + 4, 0]]), light=.7)
    if "base" in D: s.shadow(D["base"], 1, 5, .5); s.quad(np.full((8, 8, 3), c, np.uint8), D["base"]); k = look.keys(r, 900, 380, c); b = D["base"]; e = lambda u, v: (b[0] * (1 - u) + b[1] * u) * (1 - v) + (b[3] * (1 - u) + b[2] * u) * v; s.quad(k, np.stack([e(.06, .1), e(.94, .1), e(.94, .58), e(.06, .58)]))
    if kind == "tablet": s.shadow(D["P"], .8, 3, .45)
    s.quad(np.full((8, 8, 3), c, np.uint8), D["P"]); t, k = look.screen(r, side, w, hgt(D["S"]), page); gl = r.uniform(.6, 1.15)
    if r.random() < .3: t = np.uint8(np.clip(t * (1 - .1) + 255 * .25 * cv2.resize(np.float32(r.random((3, 4))) ** 3, (t.shape[1], t.shape[0]), interpolation=cv2.INTER_CUBIC)[..., None], 0, 255))  # the room in the glass
    s.quad(t, D["S"], glow=1.0, light=gl); return k

def things(s, r, side, n, keep, spread, paper):
    """Small things on the desk, clear of the outlines in `keep` (desk points)."""
    out = []
    for _ in range(n * 8):
        if len(out) >= n: break
        k = r.choice(["mug", "pen", "keys", "phone", "pad", "lid", "cable"] if not paper else ["mug", "pen", "keys", "phone", "pad", "cable", "book"]); x, y = r.uniform(-spread, spread, 2); th = r.uniform(-math.pi, math.pi); w, l, h = dict(mug=(9, 9, 10), pen=(1.1, 14.5, .9), keys=(40, 14, 2), phone=(7.4, 15.5, .8), pad=(24, 20, .3), lid=(33, 23, 1.8), cable=(6, 6, .5), book=(15, 21, r.uniform(1, 4)))[k]
        P = np.float32(flatq(x, y, w, l, th)[:, :2]) + 1000
        if any(cv2.intersectConvexConvex(cv2.convexHull(P), cv2.convexHull(np.float32(K[:, :2]) + 1000))[0] > 0 for K in keep + out): continue
        out.append(P.astype(float) - 1000); c = r.uniform(25, 230, 3)
        if not paper: c = c * min(1, 120 / c.mean())  # nothing pale that could pass for a sheet where there is none
        if k == "mug": s.mug(x, y, r.uniform(3.5, 5), h, c)
        elif k == "cable": t = np.linspace(0, 1, 60); s.cable(np.stack([x + 45 * (t - .5) * math.cos(th) + 5 * np.sin(t * r.uniform(4, 12)), y + 45 * (t - .5) * math.sin(th) + 6 * np.sin(t * r.uniform(4, 12) + 1), t * 0 + .3], 1), .5, c * .4)
        elif k == "keys": s.block(x, y, w, l, h, th, look.keys(r, 900, 320, r.choice([35, 200, 230])), (50, 50, 52))
        elif k == "book": t = np.full((300, 210, 3), c, np.uint8); cv2.rectangle(t, (30, 40), (180, 90), tuple(map(float, 255 - c)), -1); s.block(x, y, w, l, h, th, t, (225, 220, 205))
        else: g = {"phone": r.choice([15, 25, 220 if paper else 60]), "lid": r.choice([40, 90, 120, 160])}.get(k); s.block(x, y, w, l, h, th, np.full((8, 8, 3), c if g is None else g, np.uint8), c * .5 if g is None else (g * .7,) * 3)
    return len(out)

def expose(s, r, side, tags):
    """Room light, a cast shadow, white balance, lens, sensor. The screens' own light is not shaded."""
    H, W = s.em.shape; yy, xx = np.mgrid[:H, :W].astype(np.float32) / max(W, H); th = r.uniform(0, 2 * math.pi); g = (xx - .5) * math.cos(th) + (yy - .4) * math.sin(th); L = 1 + g * r.uniform(0, 1.0)
    if r.random() < .3: c = r.uniform(0, 1, 2); L = L * (.7 + .6 * np.exp(-((xx - c[0]) ** 2 + (yy - c[1]) ** 2) / r.uniform(.05, .4))); tags.append("lamp")
    if r.random() < .35:
        m = np.zeros((H, W), np.uint8)
        if side == "dev":  # a hand with a phone over the page
            c, a = r.uniform(.2, .8, 2) * [W, H], r.uniform(0, 2 * math.pi); u, v = V(math.cos(a), math.sin(a)), V(-math.sin(a), math.cos(a)); b = .17 * max(W, H) * r.uniform(.7, 1.4)
            cv2.fillPoly(m, [np.int32([c - u * b - v * b * .5, c + u * b - v * b * .5, c + u * b + v * b * .5, c - u * b + v * b * .5])], 255); cv2.line(m, tuple(np.int32(c).tolist()), tuple(np.int32(c + v * 2 * max(W, H)).tolist()), 255, int(b * .6))
        elif r.random() < .5:  # blinds
            p = r.uniform(.05, .16); m = np.uint8((((xx * math.cos(th) + yy * math.sin(th)) % p) < p * .5) * 255)
        else: c = r.uniform(.1, .9, 2) * [W, H]; cv2.ellipse(m, tuple(np.int32(c).tolist()), tuple(np.int32(r.uniform(.12, .3, 2) * max(W, H)).tolist()), 0, 0, 360, 255, -1); cv2.ellipse(m, tuple(np.int32(c + [0, .4 * H]).tolist()), (int(.35 * W), int(.3 * H)), 0, 0, 360, 255, -1)  # head and shoulders
        L = L * (1 - r.uniform(.25, .6) * cv2.GaussianBlur(np.float32(m) / 255, (0, 0), r.uniform(3, 40))); tags.append("shadow")
    e = r.uniform(.72, 1.08)
    if r.random() < .15: e = r.uniform(.25, .5); tags.append("dim")
    em = cv2.GaussianBlur(s.em, (0, 0), 1); x = s.im / 255; glow = cv2.GaussianBlur(cv2.resize(x * em[..., None], (W // 8, H // 8), interpolation=cv2.INTER_AREA), (0, 0), 12); x = x * ((L * e)[..., None] * (1 - em[..., None]) + em[..., None]) + .12 * cv2.resize(glow, (W, H))
    x = x * np.float32([math.exp(r.normal(0, .09)), 1, math.exp(r.normal(0, .12))]); b = r.random()
    if b < .18: x = cv2.GaussianBlur(x, (0, 0), r.uniform(1.8, 4.5)); tags.append("blur")
    elif b < .3: n = int(r.uniform(9, 26)); k = np.zeros((n, n), np.float32); a = r.uniform(0, math.pi); d = V(math.cos(a), math.sin(a)) * n / 2; cv2.line(k, tuple(np.int32(n / 2 - d).tolist()), tuple(np.int32(n / 2 + d).tolist()), 1); x = cv2.filter2D(x, -1, k / k.sum()); tags.append("blur")
    else: x = cv2.GaussianBlur(x, (0, 0), r.uniform(.5, 1.1))
    n = r.uniform(.004, .015)
    if r.random() < .25: n = r.uniform(.03, .07); tags.append("noise")
    x = np.clip(x, 0, 1.2); x = x + r.normal(0, 1, x.shape).astype(np.float32) * n * np.sqrt(.15 + x); return np.uint8(np.clip(x, 0, 1) * 255 + .5)

def make(job):
    """One scene: {id, side, kind, paper, pages: [paths] or None for drawn ones, photo: [path, crop], seed} to a JPEG and its record."""
    r = np.random.default_rng([job["seed"], zlib.crc32(job["id"].encode())]); side, kind, paper = job["side"], job["kind"], job["paper"]; tags = []
    pages = [look.fake_page(r) for _ in range(3)] if job["pages"] is None else [cv2.imread(p)[:, :, ::-1] for p in job["pages"]]
    W, H = (1200, 1600) if r.random() < .65 else (1600, 1200); f = 1600 * (r.uniform(.72, .82) if side == "dev" else r.uniform(.66, .95)); dev = kind in ("monitor", "laptop", "tablet", "window"); easy = kind in PLAINLY
    base = kind if kind in ("plain", "wood", "pattern", "white", "smooth") else "smooth" if easy and r.random() < .5 else r.choice(["plain", "wood", "pattern", "white"], p=[.3, .35, .15, .2])
    if kind == "photo": p, (x0, y0, x1, y1) = job["photo"]; t = cv2.imread(p, cv2.IMREAD_COLOR | cv2.IMREAD_IGNORE_ORIENTATION)[y0:y1, x0:x1, ::-1]; n = min(t.shape[:2]); desk = cv2.resize(t[:n, :n], (look.T, look.T), interpolation=cv2.INTER_AREA if n > look.T else cv2.INTER_LINEAR); cm = 45
    else: desk = look.desk(r, side, base); cm = r.uniform(60, 90)
    wall = look.desk(r, side, r.choice(["white", "plain"])); th = r.normal(0, .15) if r.random() < .7 else r.uniform(-math.pi, math.pi)
    tex = pages[0]; h, w = tex.shape[:2]; k = 29.7 * (1 if r.random() < .75 else r.uniform(.45, 1.35)) / max(w, h); w, h = w * k, h * k; P0 = flatq(0, 0, w, h, th); D = None; good = False; want = r.uniform(.12, .65)
    if easy:
        k = 29.7 / max(w, h); w, h = w * k, h * k; span = {"smooth": (.1, .7), "far": (.045, .16), "fill": (.6, .97), "turned": (.1, .5)}[kind]; want = {"smooth": want, "far": r.uniform(.05, .15), "fill": r.uniform(.78, .92), "turned": r.uniform(.15, .45)}[kind]
        th = {"smooth": th, "far": th, "fill": r.normal(0, .02) + (0 if (h > w) == (H > W) else math.pi / 2), "turned": r.choice([-3, -1, 1, 3]) * math.pi / 4 + r.normal(0, .06)}[kind]; P0 = flatq(0, 0, w, h, th)
    for go in range(4000):  # a view that shows what it should
        if paper:
            tilt = r.uniform(.45, 1.05) if kind in ("monitor", "laptop", "window") else abs(r.normal(0, .35)) if r.random() < .8 else r.uniform(.3, .9)
            az = r.normal(0, .3) if dev else r.uniform(-math.pi, math.pi) if tilt < .3 else r.normal(0, .8); at = V(r.normal(0, 6), r.normal(0, 6) + (r.uniform(4, 22) if kind in ("monitor", "laptop", "window") else 0), 0); dist = math.exp(r.uniform(math.log(22), math.log(110)))
            if easy: tilt, az = abs(r.normal(0, .06 if kind == "fill" else .25)), r.normal(0, .04)
            if kind == "fill": at, dist = V(*r.normal(0, .4, 2), 0), r.uniform(16, 40)
            if kind == "far": dist = math.exp(r.uniform(math.log(45), math.log(115)))
            top = max(P0[:, 1]); yw = top + r.uniform(18, 60)
            if dev: x = r.normal(0, 14); y = {"monitor": top + r.uniform(2, 16), "laptop": top + r.uniform(22, 34), "window": yw, "tablet": r.normal(0, 8)}[kind]; x = x if kind != "tablet" else r.choice([-1, 1]) * (np.abs(P0[:, 0]).max() + r.uniform(10, 20)); D = device(kind, side, r, x, y, r.normal(0, .25))
            if kind == "monitor": yw = max(yw, y + 12)
        else:
            yw = r.uniform(35, 90); D = device(kind, side, r, 0, yw if kind == "window" else 0, r.normal(0, .3) if kind != "tablet" else r.uniform(-3, 3)) if dev else None
            if dev and kind != "tablet": tilt, az, at, dist = r.uniform(.9, 1.6), r.normal(0, .35), D["P"].mean(0) + r.normal(0, 7, 3), math.exp(r.uniform(math.log(35), math.log(230)))
            else: tilt, az, at, dist = abs(r.normal(0, .4)), r.uniform(-3, 3), V(*r.normal(0, 5, 2), 0), math.exp(r.uniform(math.log(28), math.log(90)))
        eye = at + dist * V(math.sin(tilt) * math.sin(az), -math.sin(tilt) * math.cos(az), math.cos(tilt))
        if eye[1] > yw - 3 or eye[2] < 3: continue
        cam = Cam(eye, at, r.normal(0, .05), f, W, H)
        if paper:
            ok, q = cam.sees(P0); m = min(q.min(0).min(), W - q[:, 0].max(), H - q[:, 1].max()) if ok else -1
            if not ok: continue
            a, b = seen(q, W, H); out = sum(not (0 <= x <= W and 0 <= y <= H) for x, y in q)
            if (easy and (m < 3 or (abs(a - want) > .04 if go < 2000 else not span[0] < a < span[1]))) or (kind != "cut" and not easy and (m < 12 or a < .1 or a > .8)) or (kind == "cut" and not (1 <= out <= 2 and .6 < b < .97 and a > .2)): continue
            if not dev and go < 2500 and abs(a - want) > .06: continue
            if dev:
                ok, d = cam.sees(D["P"])
                if not ok or not .06 < seen(d, W, H)[0] < .6 or cv2.intersectConvexConvex(cv2.convexHull(np.float32(q)), cv2.convexHull(np.float32(d)))[0] > 0: continue
                if "base" in D and cv2.intersectConvexConvex(cv2.convexHull(np.float32(P0[:, :2])), cv2.convexHull(np.float32(D["base"][:, :2])))[0] > 0: continue
        elif dev:
            ok, d = cam.sees(D["P"])
            if not ok or not .12 < seen(d, W, H)[0] < .85 or seen(d, W, H)[1] < .75: continue
        good = True; break
    if not good: return None
    a = r.uniform(0, 2 * math.pi); s = Scene(cam, r, V(math.cos(a), math.sin(a)) * r.uniform(.2, 1.3)); s.room(desk, wall, yw, cm); rec = dict(id=job["id"], side=side, kind=kind, paper=paper, group=job.get("group"), w=W, h=H, base="photo" if kind == "photo" else str(base))
    keep = [P0] if paper else []
    if D is not None: shows = draw_device(s, kind, D, side, r, pages[-1]); keep.append(D.get("base", D.get("foot", D["P"]))); rec["screen"] = shows; rec["device"] = (cam.px(D["P"]) / [W, H]).round(5).tolist(); rec["device_share"] = float(seen(cam.px(D["P"]), W, H)[0])
    if kind == "papers":
        mine = area(cam.px(P0))
        for j in range(r.integers(1, 4)):
            t = pages[1 + j % 2]; hh, ww = t.shape[:2]; kk = 29.7 / max(hh, ww); under = r.random() < .4; Q = flatq(*(r.normal(0, 2.5, 2) if under else r.normal(0, 24, 2)), ww * kk, hh * kk, th + r.normal(0, .15) if under else r.uniform(-3, 3)); ok, q = cam.sees(Q)
            ov = cv2.intersectConvexConvex(cv2.convexHull(np.float32(P0[:, :2])), cv2.convexHull(np.float32(Q[:, :2])))[0] / area(P0[:, :2]); vis = seen(q, W, H)[0] * W * H if ok else 1e18
            if vis - ov * mine < .5 * mine and vis > 0: s.sheet(t, Q, "flat", 0); keep.append(Q)
    if kind == "clutter": things(s, r, side, int(r.integers(3, 8)), keep, 42, paper)
    elif not easy and r.random() < .3: things(s, r, side, int(r.integers(1, 3)), keep, 40, paper); tags.append("things")
    if paper:
        tint = np.float32(r.uniform(.86, 1.0) * np.array([1, r.uniform(.97, 1), r.uniform(.9, 1)])); tex = np.uint8(np.clip(tex * tint, 0, 255)); al = None; curl, lift = "flat", 0
        if kind == "curl": curl, lift = r.choice(["arch", "end", "folds"]), r.uniform(1, 4); tags.append(str(curl)); 
        if kind == "curl" and r.random() < .5: tex = np.ascontiguousarray(np.rot90(tex)); P0 = np.roll(P0, -1, 0)
        if kind == "dogear":
            hh, ww = tex.shape[:2]; tex = tex.copy(); al = np.ones((hh, ww), np.float32); z = r.uniform(.08, .28) * min(ww, hh); z2 = z * r.uniform(.7, 1.4); i = r.integers(4); fx, fy = (lambda x: ww - x) if i in (1, 2) else (lambda x: x), (lambda y: hh - y) if i in (2, 3) else (lambda y: y)
            tri = lambda *p: np.int32([[fx(x), fy(y)] for x, y in p]); n = V(z2, z); t = 2 * z * z2 / (n @ n); m = (n * t).tolist(); cv2.fillPoly(tex, [tri((z, 0), (0, z2), tuple(m))], tuple(map(float, tint * r.uniform(205, 240)))); cv2.fillPoly(al, [tri((-2, -2), (z, -2), (z, 0), (0, z2), (-2, z2))], 0.0)
        q = s.sheet(tex, P0, str(curl), lift, al)
        g = cv2.cvtColor(tex, cv2.COLOR_RGB2GRAY); rec.update(truth=(q / [W, H]).round(5).tolist(), share=float(seen(q, W, H)[0]), luma=float(g.mean() / 255), tilt=float(tilt)); rec["page"] = "dark" if g.mean() < 115 else "mid" if g.mean() < 190 else "light"
    im = expose(s, r, side, tags); jq = int(r.uniform(35, 95)); tags += ["jpeg"] if jq < 50 else []; cv2.imwrite(job["out"], im[:, :, ::-1], [cv2.IMWRITE_JPEG_QUALITY, jq]); rec["tags"] = tags; return rec
