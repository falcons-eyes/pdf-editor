"""Shared by the sensitive-number and signing-place parts: the index as lines of characters with positions.

The lines are rebuilt here from the runs' geometry, not taken from the app's joined text, so that a number the app
joins wrongly is still seen whole.
"""
import gzip, json, os, unicodedata
from collections import defaultdict

DATA = os.environ.get("DOC_BENCH_DATA", os.path.expanduser("~/datasets/docs-private"))
OUT = f"{DATA}/out/find"
HERE = os.path.dirname(os.path.abspath(__file__))
RESULTS = os.environ.get("DOC_BENCH_RESULTS") or os.path.normpath(f"{HERE}/../results")

def split(): return json.load(open(f"{DATA}/split.json"))
def side_ids(side): return sorted(i for i, v in split().items() if v["side"] == side)
def index(i): return json.loads(gzip.open(f"{DATA}/index/{i}.json.gz").read())
def jsonl(path):
    with open(path) as f: return [json.loads(x) for x in f if x.strip()]
def save_jsonl(path, rows):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w") as f:
        for r in rows: f.write(json.dumps(r, ensure_ascii=False) + "\n")

def lines_of(page):
    """[{ chars: [(c, quad)], text }]: characters along each drawn line; a gap adds a space, a wide one a tab.
    quad is x0, y0, x1, y1 as seen on the page (letters' body: from 0.8 of the size above the baseline to 0.1 below)."""
    runs = page.get("runs") or []
    raw, chars = page.get("text", "").encode("utf-16-le", "surrogatepass"), defaultdict(list)
    text = [raw[k:k + 2].decode("utf-16-le", "replace") for k in range(0, len(raw), 2)]   # the map counts UTF-16 units
    for k, m in enumerate(page.get("map") or []):
        if m: chars[m[0]].append((m[1], text[k]))
    rows = defaultdict(list)
    for r, (ox, oy, dx, dy, ux, uy, h, cum, *_) in enumerate(runs):
        if h <= 0 or r not in chars: continue
        ang = (round(dx), round(dy))
        a, b = ox * dx + oy * dy, -ox * dy + oy * dx            # along the line, across it
        cs = []
        for k, c in sorted(chars[r]):
            if k + 1 >= len(cum) or not c.strip(): continue
            s, e = cum[k], cum[k + 1]
            pts = [(ox + dx * d + ux * v * h, oy + dy * d + uy * v * h) for d in (s, e) for v in (-0.1, 0.8)]
            xs, ys = [p[0] for p in pts], [p[1] for p in pts]
            for n in unicodedata.normalize("NFKC", c)[:1] or c: cs.append((a + s, a + e, n, (min(xs), min(ys), max(xs), max(ys))))
        if cs: rows[ang].append((b, h, cs))
    out = []
    for ang, rs in rows.items():
        rs.sort(key=lambda t: t[0]); group = []
        def over(r):   # letters of two lines set too close stand on one another: two lines
            a0, a1 = r[2][0][0], r[2][-1][1]
            return any(min(a1, g[2][-1][1]) - max(a0, g[2][0][0]) > 0.25 * r[1] and not (g[2][0][2] == r[2][0][2] and abs(g[2][0][0] - a0) < 0.12 * r[1]) for g in group)
        def flush():
            if not group: return
            cs, h = sorted((c for g in group for c in g[2]), key=lambda c: c[0]), max(g[1] for g in group)
            line, last = [], None
            for a, e, c, q in cs:
                if last is not None:
                    if abs(a - last[0]) < 0.04 * h and line and line[-1][0] == c: continue   # drawn twice (bold)
                    gap = a - last[1]
                    if gap > 1.4 * h: line.append(("\t", None))
                    elif gap > 0.18 * h: line.append((" ", None))
                line.append((c, q)); last = (a, e)
            out.append({"chars": line, "text": "".join(c for c, _ in line), "h": h, "b": group[0][0], "ang": ang})
        left = rs
        while left:
            rest = []
            for r in left:
                if group and r[0] - group[-1][0] > 0.4 * min(r[1], group[-1][1]): flush(); group = []
                if group and over(r): rest.append(r)
                else: group.append(r)
            flush(); group = []; left = rest
    return out
def boxes(quads):
    """Characters' boxes joined along a line, one box per line."""
    out = []
    for q in quads:
        if out and abs((out[-1][1] + out[-1][3]) - (q[1] + q[3])) < (q[3] - q[1]) and q[0] - out[-1][2] < 4 * (q[3] - q[1]):
            p = out[-1]; out[-1] = (min(p[0], q[0]), min(p[1], q[1]), max(p[2], q[2]), max(p[3], q[3]))
        else: out.append(tuple(q))
    return [[round(v, 2) for v in b] for b in out]
