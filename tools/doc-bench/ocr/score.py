"""Score what an engine read against a page's truth, by position. See run.py."""
import re, unicodedata as U
from collections import Counter, defaultdict
import numpy as np
from common import FILL, bucket, fold, script

NUM = re.compile(r"\d(?:[\d.,\-/:]*\d)?")

def units(c):  # rough advance of a letter, for a reader that gives no letter boxes (sw-ocr/src/split.rs)
    if c.isdigit(): return 0.6
    if c in " ilIj.,:;!|'": return 0.3
    if c in "-()[]ftr": return 0.4
    if c in "mwMW@": return 0.9
    return 0.7 if "A" <= c <= "Z" else 0.55 if "a" <= c <= "z" else 0.6 if ord(c) < 128 else 1.0

def pieces_of(v):
    """A prediction to [[(char, quad)]]: the bridge's {text, boxes} (a piece ends at a char without a box), or a list
    of {text, quad, chars?: [quad per char]} from any other reader."""
    out = []
    if isinstance(v, dict):
        cur = []
        for c, q in zip(v["text"], v["boxes"]):
            if q is None: out.append(cur); cur = []
            else: cur.append((c, q))
        out.append(cur)
    else:
        for it in v:
            t = it["text"]; q = np.array(it["quad"], float).reshape(4, 2)
            if it.get("chars") and len(it["chars"]) == len(t): out.append([(c, np.ravel(b)) for c, b in zip(t, it["chars"])]); continue
            for ln, s in enumerate(lines := t.split("\n")):  # several lines in one box: equal bands
                a, z = ln / len(lines), (ln + 1) / len(lines); L = q[0] + (q[3] - q[0]) * a, q[1] + (q[2] - q[1]) * a, q[1] + (q[2] - q[1]) * z, q[0] + (q[3] - q[0]) * z
                w = np.cumsum([0] + [units(c) for c in s]); w = w / max(w[-1], 1e-6)
                out.append([(c, np.ravel([L[0] + (L[1] - L[0]) * w[k], L[0] + (L[1] - L[0]) * w[k + 1], L[3] + (L[2] - L[3]) * w[k + 1], L[3] + (L[2] - L[3]) * w[k]])) for k, c in enumerate(s)])
    return [p for p in out if p]

def dist(a, b):
    """Edit distance (Myers, one Python integer a column)."""
    if a == b: return 0
    if not a or not b: return len(a) + len(b)
    m = len(a); full = (1 << m) - 1; peq = {}
    for i, c in enumerate(a): peq[c] = peq.get(c, 0) | 1 << i
    pv, mv, s, top = full, 0, m, 1 << (m - 1)
    for c in b:
        eq = peq.get(c, 0); xv = eq | mv; xh = (((eq & pv) + pv) ^ pv) | eq
        ph, mh = mv | ~(xh | pv) & full, pv & xh
        if ph & top: s += 1
        if mh & top: s -= 1
        ph = (ph << 1 | 1) & full; mh = mh << 1 & full; pv, mv = mh | ~(xv | ph) & full, ph & xv
    return s

def align(a, b):
    """Pairs (i, j) of a best alignment, None for a letter lost or added."""
    p = 0
    while p < min(len(a), len(b)) and a[p] == b[p]: p += 1
    q = 0
    while q < min(len(a), len(b)) - p and a[-1 - q] == b[-1 - q]: q += 1
    x, y = a[p:len(a) - q], b[p:len(b) - q]; n, m = len(x), len(y)
    D = [list(range(m + 1))]
    for i in range(1, n + 1):
        r, u = [i], D[-1]; c = x[i - 1]
        for j in range(1, m + 1): r.append(min(u[j - 1] + (c != y[j - 1]), u[j] + 1, r[j - 1] + 1))
        D.append(r)
    out, i, j = [], n, m
    while i or j:
        if i and j and D[i][j] == D[i - 1][j - 1] + (x[i - 1] != y[j - 1]): i -= 1; j -= 1; out.append((p + i, p + j))
        elif i and D[i][j] == D[i - 1][j] + 1: i -= 1; out.append((p + i, None))
        else: j -= 1; out.append((None, p + j))
    return [(k, k) for k in range(p)] + out[::-1] + [(len(a) - q + k, len(b) - q + k) for k in range(q)]

def page_score(T, pred, back=None, skip=(), pt=300 / 72, detail=None):
    """Counts for one page. `back`: 2x3 matrix from the read image to the clean one. `skip`: truth pieces known to be wrong."""
    S = T["segs"]; ign = T["ignore"] + T["pics"] + [[S[k]["x0"][0], S[k]["b"] - S[k]["h"], S[k]["x1"][-1], S[k]["b"] + 0.3 * S[k]["h"]] for k in skip]
    on = [k for k in range(len(S)) if k not in set(skip)]
    A = np.array([[S[k]["x0"][0], S[k]["x1"][-1], S[k]["b"] - 0.32 * S[k]["h"], S[k]["h"]] for k in on]).reshape(-1, 4); I = np.array(ign, float).reshape(-1, 4)
    C, P, conf = Counter(), defaultdict(list), Counter(); got = defaultdict(list); order = []
    for n, pc in enumerate(pieces_of(pred)):
        fill = {k for m in FILL.finditer("".join((fold(c) or " ")[0] for c, _ in pc)) for k in range(*m.span())}; pc = [x for k, x in enumerate(pc) if k not in fill]
        if not pc: continue
        Q = np.array([q for _, q in pc], float).reshape(-1, 4, 2)
        if back is not None: Q = Q @ np.array(back)[:, :2].T + np.array(back)[:, 2]
        cx, cy = Q[..., 0].mean(1), Q[..., 1].mean(1); at = np.full(len(pc), -1)
        if len(A):
            dx = np.maximum(np.maximum(A[:, 0] - cx[:, None], cx[:, None] - A[:, 1]), 0) / A[:, 3]; dy = np.abs(cy[:, None] - A[:, 2]) / A[:, 3]
            d = np.where((dx < 0.6) & (dy < 0.6), dx + dy, 9.0); j = d.argmin(1); ok = d[np.arange(len(pc)), j] < 9; at[ok] = j[ok]
        for k in range(1, len(pc) - 1):
            if at[k] < 0 and at[k - 1] == at[k + 1]: at[k] = at[k - 1]
        sp = True
        for k, (c, _) in enumerate(pc):
            f = fold(U.normalize("NFC", c))
            if not f.strip(): sp = True; continue
            for e in f.strip():
                if at[k] >= 0: got[at[k]].append((n, cx[k], e, sp, Q[k]))
                elif len(I) and ((I[:, 0] - 4 <= cx[k]) & (cx[k] <= I[:, 2] + 4) & (I[:, 1] - 4 <= cy[k]) & (cy[k] <= I[:, 3] + 4)).any(): C["skipped"] += 1
                else:
                    C["invented"] += 1
                    if detail is not None: detail.append((e, float(cx[k]), float(cy[k]), n))
                sp = False
            if at[k] >= 0 and (not order or order[-1] != at[k]): order.append(int(at[k]))
    for r, k in enumerate(on):
        s = S[k]; tt = s["t"]; idx = [q for q, c in enumerate(tt) if c != " "]; t = "".join(tt[q] for q in idx); tsp = [q == 0 or tt[q - 1] == " " for q in idx]
        first = {}; [first.setdefault(o[0], o[1]) for o in got[r]]
        for n in {o[0] for o in got[r]}: first[n] = min(o[1] for o in got[r] if o[0] == n)
        os_ = sorted(got[r], key=lambda o: first[o[0]]); o = "".join(x[2] for x in os_); osp = [q == 0 or x[3] or x[0] != os_[q - 1][0] for q, x in enumerate(os_)]
        al = align(t, o); hb, H = bucket(s["h"]), s["h"]; hit, ins = {}, set(); kind = "cell" if s["cell"] else "line"
        cs = cd = ci = 0; lost = len(o) <= 0.2 * len(t)
        for i, j in al:
            if i is None: ci += 1; ins.add(j); conf["+", script(o[j])] += 1; conf["pair", "", o[j]] += 1; continue
            C["n:" + script(t[i])] += 1
            if j is not None and t[i] == o[j]: hit[i] = j; continue
            C["e:" + script(t[i])] += 1
            if j is None: cd += 1; conf["-line" if lost else "-", script(t[i])] += 1; conf["pair", t[i], "" if not lost else "(line)"] += 1
            else: cs += 1; conf[script(t[i]), script(o[j])] += 1; conf["pair", t[i], o[j]] += 1
        for c in t:
            if script(c) in ("symbol", "punctuation"): conf["seen", c] += 1
        for i in hit:
            if script(t[i]) in ("symbol", "punctuation"): conf["read", t[i]] += 1
        ts, osx = "".join((" " if sp_ and q else "") + c for q, (c, sp_) in enumerate(zip(t, tsp))), "".join((" " if sp_ and q else "") + c for q, (c, sp_) in enumerate(zip(o, osp)))
        C["n"] += len(t); C["err"] += cs + cd + ci; C["sub"] += cs; C["del"] += cd; C["ins"] += ci; C["read"] += len(o)
        for key in ("h:" + hb, "k:" + kind): C["n:" + key] += len(t); C["e:" + key] += cs + cd + ci
        C["nsp"] += len(ts); C["errsp"] += dist(ts, osx); w = ts.split(); C["words"] += len(w); C["werr"] += dist(w, osx.split())
        for i in hit:
            if i and i - 1 in hit and hit[i] == hit[i - 1] + 1:
                a, b = tsp[i], osp[hit[i]]; C["gap"] += 1; C["space"] += a; C["space lost"] += a and not b; C["space added"] += b and not a
        if len(t) >= 2:
            C["lines"] += 1; C["missed"] += lost; C["lines:" + hb] += 1; C["missed:" + hb] += lost
            if lost: C["err missed"] += len(t)
        ex = [s["exact"][q] == "1" for q in idx]; X0, X1 = [s["x0"][q] for q in idx], [s["x1"][q] for q in idx]
        for i, j in hit.items():
            if ex[i]: P["pos"].append(abs(os_[j][1] - (X0[i] + X1[i]) / 2) / H)
        # numbers, on the text with its spaces
        pos = {}; n = -1
        for q, c in enumerate(ts):
            if c != " ": n += 1; pos[q] = n
        for m in NUM.finditer(ts):
            d = sum(c.isdigit() for c in m.group())
            if d < 3: continue
            a, z = pos[m.start()], pos[m.end() - 1]; ok = all(i in hit for i in range(a, z + 1)) and hit[z] - hit[a] == z - a
            if ok:  # no digit added on either side
                l, g = hit[a] - 1, hit[z] + 1; ok = not (l in ins and o[l].isdigit() or g in ins and o[g].isdigit())
            C["num3"] += 1; C["ok3"] += ok
            if d >= 6: C["num6"] += 1; C["ok6"] += ok
            if ok and all(ex[a:z + 1]):
                Q = np.array([os_[j][4] for j in range(hit[a], hit[z] + 1)]); gh = np.hypot(*(Q[:, 3] - Q[:, 0]).T).mean(); pad = max(2 * pt, 0.25 * gh)
                x0, y0, x1, y1 = Q[..., 0].min() - pad, Q[..., 1].min() - pad, Q[..., 0].max() + pad, Q[..., 1].max() + pad; t0, t1, e = X0[a] + 0.05 * H, X1[z] - 0.05 * H, 0.03 * H
                C["cov"] += 1; C["covered"] += x0 <= t0 + e and x1 >= t1 - e and y0 <= s["b"] - 0.7 * H + e and y1 >= s["b"] - e
                P["edge"] += [abs(Q[0, [0, 3], 0].mean() - t0) / H, abs(Q[-1, [1, 2], 0].mean() - t1) / H]; P["over"].append((max(0, t0 - x0) + max(0, x1 - t1)) / 2 / H)
    # reading order: of the pieces that follow one another in the layer, the share that also do in what was read
    rank = {}
    for k in order: rank.setdefault(k, len(rank))
    f = [rank[k] for k in range(len(on)) if k in rank]; C["next"] += max(0, len(f) - 1); C["next ok"] += sum(b == a + 1 for a, b in zip(f, f[1:]))
    return C, dict(P), conf
