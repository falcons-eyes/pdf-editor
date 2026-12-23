#!/usr/bin/env python3
"""Train paper-net. usage: train.py <cache dir> <out dir> [--steps N] [--preview]. Every batch is made on the GPU:
labelled photos under a random camera move, sheets pasted onto other scenes (among them make_rooms.py's, with screens and windows; some with
other sheets about), and scenes with no sheet. `--init` starts from trained weights, `--lr` sets the highest step.
Every 500 steps the whole state goes to <out>/state.pt; the same command again goes on from there."""
import argparse, os, time
import cv2, numpy as np, torch, torch.nn.functional as F
from net import PaperNet
ap = argparse.ArgumentParser(); ap.add_argument("cache"); ap.add_argument("out"); ap.add_argument("--steps", type=int, default=12000)
ap.add_argument("--batch", type=int, default=64); ap.add_argument("--preview", action="store_true"); ap.add_argument("--seed", type=int, default=1)
ap.add_argument("--init"); ap.add_argument("--lr", type=float, default=3e-3); ap.add_argument("--none", type=float, default=.2, help="share of scenes with no sheet"); ap.add_argument("--rooms", type=float, default=.45, help="share of pasted sheets that lie in a room"); ap.add_argument("--slides", type=float, default=.2, help="share of pasted sheets that are dark or coloured pages")
ap.add_argument("--plain", type=float, default=.3, help="share of pasted sheets on a smooth desk of one colour"); ap.add_argument("--photos", type=float, default=.53, help="share of photos among the scenes with a sheet"); ap.add_argument("--smart", type=float, default=.6, help="weight of SmartDoc to 1 of Mendeley")
A = ap.parse_args(); dev = "mps" if torch.backends.mps.is_available() else "cpu"; torch.manual_seed(A.seed); np.random.seed(A.seed); os.makedirs(A.out, exist_ok=True)
S, O = 256, 128
def gpu(a): return torch.from_numpy(np.ascontiguousarray(a.transpose(0, 3, 1, 2))).to(dev)
tr = np.load(f"{A.cache}/train.npz"); ok = np.array([cv2.isContourConvex(np.float32(q * 1000)) for q in tr["q"]]); print("photos", len(ok), "left out for a crossed label", (~ok).sum())
X, Q, SRC = gpu(tr["x"][ok]), tr["q"][ok], tr["src"][ok]
BG = [gpu(np.load(f"{A.cache}/{n}.npy")) for n in ("bg", "synbg")]; ROOM = gpu(np.load(f"{A.cache}/synroom.npy")); DOC = [gpu(np.load(f"{A.cache}/{n}.npy")) for n in ("doc", "syndoc")]; SLIDE = gpu(np.load(f"{A.cache}/synslide.npy"))
R = np.random.default_rng(A.seed); lin = (torch.arange(S, device=dev).float() + .5) / S; GY, GX = torch.meshgrid(lin, lin, indexing="ij")
UNIT = np.float32([[0, 0], [1, 0], [1, 1], [0, 1]])
def homs(src, dst): return np.stack([cv2.getPerspectiveTransform(a.astype(np.float32), b.astype(np.float32)) for a, b in zip(src, dst)])
def apply(H, p): v = np.einsum("bij,bkj->bki", H, np.concatenate([p, np.ones((*p.shape[:2], 1))], -1)); return v[..., :2] / v[..., 2:]
def coords(H):
    h = torch.from_numpy(H.astype(np.float32)).to(dev)[:, :, :, None, None]; r = [h[:, k, 0] * GX + h[:, k, 1] * GY + h[:, k, 2] for k in range(3)]
    return torch.stack([r[0] / r[2], r[1] / r[2]], -1)
def rquad(n, lo, hi, turned=None):
    """Outlines of n sheets: a rectangle of a likely shape, turned, tilted, inside the frame or a little out of it."""
    asp = np.exp(R.normal(0, .45, n)); size = np.sqrt(R.uniform(lo, hi, n)); w = size * np.sqrt(asp); h = size / np.sqrt(asp); f = np.maximum(np.maximum(w, h) / 1.0, 1); w, h = w / f, h / f
    th = np.where(R.random(n) < .75, R.normal(0, .12, n), R.uniform(-np.pi, np.pi, n)); th = th if turned is None else np.where(turned, R.choice([-3, -1, 1, 3], n) * np.pi / 4 + R.normal(0, .08, n), th); q = (UNIT[None] - .5) * np.stack([w, h], -1)[:, None]
    c, s = np.cos(th), np.sin(th); q = np.einsum("bij,bkj->bki", np.stack([np.stack([c, -s], -1), np.stack([s, c], -1)], -2), q)
    q *= 1 + R.normal(0, .07, (n, 4, 1)); lim = np.abs(q).max(1); return q + .5 + R.uniform(-1, 1, (n, 2))[:, None] * np.maximum(.52 - lim, .02)[:, None]
def low(n, c, k, amp): return F.interpolate(torch.randn(n, c, k, k, device=dev), (S, S), mode="bicubic", align_corners=False) * amp
def u(n, a, b): return torch.rand(n, 1, 1, 1, device=dev) * (b - a) + a
def T0(v): return torch.from_numpy(np.float32(v)).to(dev)[:, None, None, None]
def pick(sets, n, p0):
    t = [s[torch.from_numpy(R.integers(0, len(s), n)).to(dev)].float() / 255 for s in sets]; return torch.where(torch.rand(n, 1, 1, 1, device=dev) < p0, t[0], t[1])
def sample(x, g):
    """grid_sample with border edges, done on the coordinates: MPS has no such padding mode."""
    e = .5 / x.shape[-1]; return F.grid_sample(x, g.clamp(e, 1 - e) * 2 - 1, padding_mode="zeros", align_corners=False)
def check_sampler():
    """MPS grid_sample has silently returned wrong pixels for some memory layouts: compare with the CPU."""
    g = coords(np.float64([[[.8, .1, .05], [-.1, .8, .1], [0, 0, 1]]] * 8)); x = X[torch.arange(0, len(X), len(X) // 8 + 1, device=dev)].float() / 255
    d = (sample(x, g[:len(x)]).cpu() - sample(x.cpu(), g[:len(x)].cpu())).abs().max().item(); assert d < 1e-3, f"GPU sampling is off by {d}"
def smooth(n):
    """Smooth surfaces of one colour, any hue, a third of them light, with next to no pattern."""
    v = np.where(R.random((n, 1)) < .35, R.uniform(.66, .95, (n, 1)), R.uniform(.04, .7, (n, 1))) + R.normal(0, 1, (n, 3)) * np.where(R.random((n, 1)) < .35, .01, .11)
    return (torch.from_numpy(np.float32(v)).to(dev)[:, :, None, None] * (1 + low(n, 1, 3, .1) * u(n, 0, 1)) + torch.randn(n, 1, S, S, device=dev) * u(n, 0, .015)).clamp(0, 1)
def d4(x): 
    k = int(R.integers(4)); x = torch.rot90(x, k, (2, 3)); return x.flip(3) if R.random() < .5 else x
def batch(n, corners=False):
    nn = round(n * A.none); nr = round((n - nn) * A.photos); ns = n - nr - nn
    pr = np.where(SRC == 1, 1 / (SRC == 1).sum(), A.smart / (SRC == 0).sum()); i = R.choice(len(X), nr, p=pr / pr.sum())
    # photos: camera move = where the frame's corners land in the photo
    z = np.exp(R.normal(-.05, .2, nr)); th = R.integers(0, 4, nr) * np.pi / 2 + R.normal(0, .12, nr); c, s = np.cos(th), np.sin(th)
    f = np.einsum("bij,bkj->bki", np.stack([np.stack([c, -s], -1), np.stack([s, c], -1)], -2), (np.repeat(UNIT[None], nr, 0) - .5) * z[:, None, None]) + .5 + R.normal(0, .05, (nr, 1, 2)) + R.normal(0, .025, (nr, 4, 2))
    fl = R.random(nr) < .5; f[fl] = f[fl][:, [1, 0, 3, 2]]
    H = homs(np.repeat(UNIT[None], nr, 0), f); g = coords(H); xr = sample(X[torch.from_numpy(i).to(dev)].float() / 255, g)
    qr = apply(np.linalg.inv(H), Q[i]); Hq = homs(qr, np.repeat(UNIT[None], nr, 0)); uv = coords(Hq); mr = ((uv > 0) & (uv < 1)).all(-1)[:, None].float()

    # sheets pasted on other scenes, their edges a little curled, casting a shadow
    bg = d4(pick(BG, ns + nn, .6)); rm = ROOM[torch.from_numpy(R.integers(0, len(ROOM), ns + nn)).to(dev)].float() / 255; rm = rm.flip(3) if R.random() < .5 else rm; share = np.r_[np.full(ns, A.rooms), np.full(nn, .8)]; room = R.random(ns + nn) < share; bg = torch.where(torch.from_numpy(room).to(dev)[:, None, None, None], rm, bg)
    easy = R.random(ns + nn) < np.r_[np.full(ns, A.plain), np.full(nn, .08)]; bg = torch.where(torch.from_numpy(easy).to(dev)[:, None, None, None], smooth(ns + nn), bg); easy, room = easy[:ns], (room & ~easy)[:ns]; way = R.random(ns) * np.where(easy, 1, 2.5)  # on any desk some sheets are far away, fill the frame, or lie at 45 degrees
    qs = rquad(ns, np.where(way < .2, .04, np.where(way < .4, .75, .06)), np.where(way < .2, .16, np.where(way < .4, 1.0, np.where(room, .4, .85))), (way >= .4) & (way < .6)); far = (R.random(ns) < .12) & ~easy; qs[far] += (R.uniform(.1, .32, (far.sum(), 2)) * R.choice([-1, 1], (far.sum(), 2)))[:, None]  # some run out of the frame
    # other sheets about: smaller than this one, or mostly out of the frame
    for _ in range(2):
        sz = np.sqrt((qs.max(1) - qs.min(1)).prod(1)); q3 = rquad(ns, .3, .7); c3 = q3.mean(1, keepdims=True); q3 = (q3 - c3) * (sz * R.uniform(.35, .75, ns))[:, None, None] + R.uniform(-.1, 1.1, (ns, 1, 2)); v3 = coords(homs(q3, np.repeat(UNIT[None], ns, 0))); m3 = ((v3 > 0) & (v3 < 1)).all(-1)[:, None].float() * (u(ns, 0, 1) < .18) * T0(~easy)
        o3 = sample(d4(pick(DOC, ns, .55)), v3) * u(ns, .6, 1.1); bg = torch.cat([bg[:ns] * (1 - m3) + o3 * m3, bg[ns:]])
    uv = coords(homs(qs, np.repeat(UNIT[None], ns, 0))); curl = low(ns, 2, 4, 1.0) * u(ns, 0, .012); uvc = uv + curl.permute(0, 2, 3, 1)
    ms = ((uvc > 0) & (uvc < 1)).all(-1)[:, None].float(); doc = pick(DOC, ns, .55); doc = torch.where(torch.rand(ns, 1, 1, 1, device=dev) < A.slides * T0(~easy), SLIDE[torch.from_numpy(R.integers(0, len(SLIDE), ns)).to(dev)].float() / 255, doc); d = sample(d4(doc), uvc)
    d = d * (1 + low(ns, 1, 5, .05)) * u(ns, .6, 1.1); b0, b1 = bg[:ns], bg[ns:]
    mt = u(ns, 0, 1); dm = (d * ms).sum((1, 2, 3), keepdim=True) / (3 * ms.sum((1, 2, 3), keepdim=True) + 1); bm = b0.mean((1, 2, 3), keepdim=True)
    b0 = torch.where(mt < .25, (b0 * (dm / (bm + .05)).clamp(.5, 2.5)).clamp(0, 1), b0)  # a desk as bright as the sheet
    pl = u(ns, 0, 1); b0 = torch.where(pl < .2, F.avg_pool2d(b0, 41, 1, 20, count_include_pad=False) + (b0 - F.avg_pool2d(b0, 41, 1, 20, count_include_pad=False)) * .1, b0)  # a desk with next to no pattern
    # another sheet under this one, a little askew
    t2 = R.normal(0, .06, ns); c2, s2 = np.cos(t2), np.sin(t2); mid = qs.mean(1, keepdims=True); q2 = np.einsum("bij,bkj->bki", np.stack([np.stack([c2, -s2], -1), np.stack([s2, c2], -1)], -2), qs - mid) + mid + R.normal(0, .015, (ns, 1, 2))
    uv2 = coords(homs(q2, np.repeat(UNIT[None], ns, 0))); m2 = ((uv2 > 0) & (uv2 < 1)).all(-1)[:, None].float() * (u(ns, 0, 1) < .2) * T0(~easy); under = (dm * u(ns, .85, 1.1)).clamp(0, 1); b0 = b0 * (1 - m2) + under * m2
    dx, dy = R.integers(-6, 7, 2); sh = F.avg_pool2d(torch.roll(ms, (int(dy), int(dx)), (2, 3)), 9, 1, 4); b0 = b0 * (1 - sh * u(ns, 0, .55))
    a = F.avg_pool2d(ms, 3, 1, 1); xs = b0 * (1 - a) + d * a
    hc = homs(np.repeat(UNIT[None], ns, 0), qs); cd = np.stack([sample(curl, torch.from_numpy(qs.astype(np.float32))[:, k][:, None, None].to(dev))[:, :, 0, 0].cpu().numpy() for k in range(4)], 1); qs = apply(hc, UNIT[None] - cd)
    x = torch.cat([xr, xs, b1]); m = torch.cat([mr, ms, torch.zeros(nn, 1, S, S, device=dev)]); q = np.concatenate([qr, qs, np.full((nn, 4, 2), -9.)])
    # a finger, a pin, a pen on the border or on the sheet, a cable across it all: the sheet's area stays what it was
    T = lambda v: torch.from_numpy(np.asarray(v, np.float32)).to(dev)[:, None, None]
    def colour(skin): return torch.from_numpy(np.float32(np.where(R.random((n, 1)) < skin, R.uniform([.6, .4, .3], [.95, .75, .65], (n, 3)), np.where(R.random((n, 1)) < .4, R.uniform(0, .2, (n, 1)), R.random((n, 3)))))).to(dev)[:, :, None, None]
    for k in range(4):
        on = T(np.float32(R.random(n) < (.2 if k < 2 else .15)))[:, None]; e = R.integers(0, 4, n); t = R.random((n, 1)); c = q[np.arange(n), e] * (1 - t) + q[np.arange(n), (e + 1) % 4] * t; th = R.uniform(0, np.pi, n); r1, r2 = R.uniform(.01, .05, n), R.uniform(.01, .16, n)
        if k > 1: v = R.random((n, 1)); c = c * v + q.mean(1) * (1 - v)
        ddx, ddy = GX[None] - T(c[:, 0]), GY[None] - T(c[:, 1]); co, si = T(np.cos(th)), T(np.sin(th)); pw = 2 if k % 2 == 0 else 8  # round, or straight-sided like a pen
        el = (((ddx * co + ddy * si).abs() / T(r1)) ** pw + ((ddy * co - ddx * si).abs() / T(r2)) ** pw < 1).float()[:, None] * on; x = x * (1 - el) + colour(.5 if k < 2 else .1) * el
    for _ in range(2):
        on = T(np.float32(R.random(n) < .15))[:, None]; th = R.uniform(0, np.pi, n); co, si = T(np.cos(th)), T(np.sin(th)); c = np.where(q[:, :1, 0] < -1, .5, q.mean(1)) + R.normal(0, .12, (n, 2)); a1, a2, a3, w1 = R.normal(0, .8, n), R.uniform(0, .08, n), R.uniform(3, 14, n), R.uniform(.003, .011, n)
        ddx, ddy = GX[None] - T(c[:, 0]), GY[None] - T(c[:, 1]); p, r = ddx * co + ddy * si, ddy * co - ddx * si; f = r - T(a1) * p ** 2 - T(a2) * torch.sin(p * T(a3)); df = 2 * T(a1) * p + T(a2) * T(a3) * torch.cos(p * T(a3))
        el = (f.abs() / torch.sqrt(1 + df ** 2) < T(w1)).float()[:, None] * on; x = x * (1 - el) + colour(0) * el
    # light and lens
    x = x * (1 + low(n, 1, 3, 1) * u(n, 0, .22)) * (1 + .1 * torch.randn(n, 3, 1, 1, device=dev)); x = x.clamp(0, 1) ** torch.exp(torch.randn(n, 1, 1, 1, device=dev) * .3); x = (x - .5) * u(n, .5, 1.2) + .5 + torch.randn(n, 1, 1, 1, device=dev) * .08
    gl = (low(n, 1, 4, 1) - 1.2).clamp(0, 1); x = x + gl * (torch.rand(n, 1, 1, 1, device=dev) < .2) * .5
    w = torch.rand(n, 1, 1, 1, device=dev); x = torch.where(w < .15, F.avg_pool2d(x, 5, 1, 2), torch.where(w < .4, F.avg_pool2d(x, 3, 1, 1), x)); gr = x.mean(1, keepdim=True); x = gr + (x - gr) * u(n, 0, 1.4)
    x = (x + torch.randn_like(x) * u(n, 0, .04)).clamp(0, 1); m = F.avg_pool2d(m, 2)
    # corner heat, 1.6 px wide at 128
    gy, gx = torch.meshgrid(torch.arange(O, device=dev) + .5, torch.arange(O, device=dev) + .5, indexing="ij"); qt = torch.from_numpy(np.float32(q * O)).to(dev)
    heat = torch.exp(-((gx - qt[..., 0, None, None]) ** 2 + (gy - qt[..., 1, None, None]) ** 2) / (2 * 1.6 ** 2)).amax(1, keepdim=True)
    return (x, m, heat, q) if corners else (x, m, heat)
def decode(mask, heat):
    """The four-cornered outline of the largest area in `mask`, each corner moved to the corner heat near it."""
    k, lab, st, _ = cv2.connectedComponentsWithStats((mask > .5).astype(np.uint8))
    if k < 2: return None
    j = 1 + st[1:, 4].argmax(); 
    if st[j, 4] < .03 * O * O: return None
    hull = cv2.convexHull(cv2.findContours((lab == j).astype(np.uint8), cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)[0][0]); q = cv2.approxPolyN(hull, 4, ensure_convex=True).reshape(4, 2).astype(np.float32) + .5
    for c in q:
        y, x = np.mgrid[:O, :O] + .5; near = heat * ((x - c[0]) ** 2 + (y - c[1]) ** 2 < 8 ** 2); p = near.argmax()
        if near.flat[p] > .3:
            py, px = divmod(p, O); w = near * (abs(x - px - .5) < 3) * (abs(y - py - .5) < 3); c[:] = (w * x).sum() / w.sum(), (w * y).sum() / w.sum()
    return q / O
def iou(a, b):
    a, b = (cv2.convexHull(np.float32(v) * 1000) for v in (a, b)); i = cv2.intersectConvexConvex(a, b)[0]; return i / (cv2.contourArea(a) + cv2.contourArea(b) - i)
def sure(mask):
    """The largest area's mean certainty: paper.rs reports nothing under MIN_SURE."""
    k, lab, st, _ = cv2.connectedComponentsWithStats((mask > .5).astype(np.uint8), connectivity=4); return 0. if k < 2 else float(mask[lab == 1 + st[1:, 4].argmax()].mean())
MIN_SURE = .8
va = np.load(f"{A.cache}/val.npz"); VX = torch.cat([F.interpolate(gpu(va["x"][i:i + 64]).cpu().float() / 255, (S, S), mode="area").to(dev) for i in range(0, len(va["x"]), 64)])
def evaluate(net):
    net.eval()
    with torch.no_grad(): o = torch.cat([torch.sigmoid(net(VX[i:i + 64])) for i in range(0, len(VX), 64)]).cpu().numpy()
    net.train(); s = np.array([0 if (q := decode(*p)) is None else iou(q, t) for p, t in zip(o, va["q"])]); net_ok = [(s[va["src"] == k].mean(), (s[va["src"] == k] >= .9).mean(), (s[va["src"] == k] >= .95).mean()) for k in (0, 1)]
    with torch.no_grad(): net.eval(); o = torch.cat([torch.sigmoid(net(SX[i:i + 64])) for i in range(0, len(SX), 64)]).cpu().numpy(); net.train()
    f = np.array([(q := decode(*p)) is not None and sure(p[0]) >= MIN_SURE for p in o]); g = np.array([0 if (q := decode(*p)) is None else iou(q, t) if t[0, 0] > -5 else 0 for p, t in zip(o, SQ)]); has = SQ[:, 0, 0] > -5; k = np.arange(len(SQ)) >= PLAIN0; m = has & ~k; return net_ok, (f[~has].mean(), (g[m] >= .9).mean(), f[m].mean(), ((g >= .9) & f)[has & k].mean())
def synthetic_val(n=1024):
    """Drawn scenes for choosing weights: the same maker with rooms and random numbers training never sees. The last ones, from PLAIN0 on, are
    sheets on smooth desks and nothing else."""
    global ROOM, R, PLAIN0
    keep = ROOM, R, A.none, A.photos, A.plain, A.smart, A.rooms, A.slides; A.photos, A.plain, A.smart, A.rooms, A.slides = .53, .15, .6, .6, .1; ROOM = gpu(np.load(f"{A.cache}/synroom-val.npy")); R = np.random.default_rng(987); torch.manual_seed(987); A.none = .4; out = []
    for _ in range(n // 64): x, _, _, q = batch(64, True); out.append((x, q))
    A.none, A.photos, A.plain = 0, 1 / 64, 1; more = []
    for _ in range(6): x, _, _, q = batch(64, True); more.append((x[1:], q[1:]))  # the first is a photo
    ROOM, R, A.none, A.photos, A.plain, A.smart, A.rooms, A.slides = keep; torch.manual_seed(A.seed); x = torch.cat([a for a, _ in out]); q = np.concatenate([b for _, b in out]); photo = np.concatenate([np.arange(64) < round((64 - round(64 * .4)) * .53) for _ in out]); PLAIN0 = int((~photo).sum()); return torch.cat([x[torch.from_numpy(~photo).to(dev)]] + [a for a, _ in more]), np.concatenate([q[~photo]] + [b for _, b in more])
if __name__ == "__main__":
    check_sampler()
    if A.preview:
        x, m, h = batch(60); ims = (torch.cat([x], 0) * 255).byte().permute(0, 2, 3, 1).cpu().numpy(); mm = F.interpolate(m, (S, S))[:, 0].cpu().numpy(); hh = F.interpolate(h, (S, S))[:, 0].cpu().numpy(); t = []
        for a, b, c in zip(ims, mm, hh): a = a.copy(); cv2.drawContours(a, cv2.findContours((b > .5).astype(np.uint8), cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)[0], -1, (0, 255, 0), 1); a[c > .5] = (255, 0, 0); t.append(a)
        cv2.imwrite(f"{A.out}/preview.jpg", np.vstack([np.hstack(t[r * 10:r * 10 + 10]) for r in range(6)])[:, :, ::-1]); raise SystemExit
    SX, SQ = synthetic_val(); net = PaperNet().to(dev); A.init and net.load_state_dict(torch.load(A.init, map_location=dev)); print("params", sum(p.numel() for p in net.parameters())); opt = torch.optim.AdamW(net.parameters(), A.lr, weight_decay=.02); sch = torch.optim.lr_scheduler.OneCycleLR(opt, A.lr, total_steps=A.steps, pct_start=.08)
    ema = PaperNet().to(dev); ema.load_state_dict(net.state_dict()); best = 0; t0 = time.time(); first = 1
    if os.path.exists(f"{A.out}/state.pt"):
        z = torch.load(f"{A.out}/state.pt", map_location=dev, weights_only=False); net.load_state_dict(z["net"]); ema.load_state_dict(z["ema"]); opt.load_state_dict(z["opt"]); sch.load_state_dict(z["sch"]); best, first = z["best"], z["it"] + 1; R.bit_generator.state = z["rng"]; torch.manual_seed(A.seed + z["it"]); print("on from step", first, flush=True)
    for it in range(first, A.steps + 1):
        x, m, h = batch(A.batch); o = net(x); p = torch.sigmoid(o[:, :1]); inter = (p * m).sum((1, 2, 3)); dice = 1 - (2 * inter + 50) / (p.sum((1, 2, 3)) + m.sum((1, 2, 3)) + 50)
        loss = F.binary_cross_entropy_with_logits(o[:, :1], m) + dice.mean() + 2 * (F.binary_cross_entropy_with_logits(o[:, 1:], h, reduction="none") * (1 + 20 * h)).mean()
        opt.zero_grad(); loss.backward(); torch.nn.utils.clip_grad_norm_(net.parameters(), 5.); opt.step(); sch.step()
        with torch.no_grad():
            dk = min(.998, it / (it + 100))
            for a, b in zip(ema.state_dict().values(), net.state_dict().values()): a.lerp_(b, 1 - dk) if a.is_floating_point() else a.copy_(b)
        if it % 500 == 0 or it == 100:
            (sd, me), (ff, sy, fo, pl) = evaluate(ema); sc = sd[1] + me[0] + me[1] + me[2] + sy + fo + pl + 1 - ff; print(f"{it} loss {loss.item():.3f} smartdoc {sd[0]:.3f} {sd[1]:.1%} {sd[2]:.1%} | mendeley {me[0]:.3f} {me[1]:.1%} {me[2]:.1%} | drawn {sy:.1%} found {fo:.1%} plain {pl:.1%} false {ff:.1%} | {time.time() - t0:.0f}s", flush=True)
            if sc >= best: best = sc; torch.save(ema.state_dict(), f"{A.out}/best.pt")
            torch.save(dict(net=net.state_dict(), ema=ema.state_dict(), opt=opt.state_dict(), sch=sch.state_dict(), it=it, best=best, rng=R.bit_generator.state), f"{A.out}/state.tmp"); os.replace(f"{A.out}/state.tmp", f"{A.out}/state.pt")
    torch.save(ema.state_dict(), f"{A.out}/last.pt")
