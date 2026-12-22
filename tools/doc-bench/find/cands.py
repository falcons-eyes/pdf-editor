"""Every group of digits (or address with an @) that could be a sensitive number, from the text layer: deliberately loose.

  python -I cands.py --side dev|held        → $DATA/out/find/cands-<side>.jsonl; prints counts only

A digit group is digits and mask signs with spaces, dots, dashes, slashes or brackets between them, at least 7 of them.
Groups run over a cell's edge when a dash is there or when every digit has its own box, and over a line's end when the
line stops at a separator and digits start the next line in the same column. No pattern here comes from the app.
"""
import sys, re, collections
sys.path.insert(0, __file__.rsplit("/", 1)[0])
from common import *

side = sys.argv[sys.argv.index("--side") + 1]
MASK = "*＊●○•xX×"
SEP = r"[ ]?[-‐‑‒–—−―~.·,/:)( ][ ]?"
D = rf"[\d{re.escape(MASK)}]"
GROUP = re.compile(rf"[(+]?{D}+(?:(?:{SEP}|\t[-‐‑–—−]|[-‐‑–—−]\t){D}+)*")
BOXED = re.compile(r"(?<!\d)\d(?:[\t ]+[-‐–—]?[\t ]*\d(?!\d)){9,}")
AT = re.compile(r"[^\s@,;:()<>\[\]]{0,40}[ ]?(?:@|\(at\)|\[at\]|＠)[ ]?[^\s@,;()<>\[\]]{0,40}(?:[ ]?\.[ ]?[a-zA-Z]{2,6})*", re.I)
def tokens(g):
    """One number per part: a list, a range or two numbers side by side are taken apart when a part is long enough
    to be a number of its own; otherwise the group stays whole."""
    cuts = [m.span() for m in re.finditer(r"\s*[,/~:·]\s*|\t(?![-‐‑–—−])(?<![-‐‑–—−]\t)", g)]
    for m in re.finditer(r" ?(?=\()|(?<=[)]) ?| ", g):
        l, r = g[:m.start()], g[m.end():]
        if ndig(l) >= 7 and ndig(r) >= 7 and re.search(r"[-.–)]", l) and re.search(r"[-.–)]", r): cuts.append(m.span())
    out, a = [], 0
    for x, y in sorted(cuts):
        if x >= a: out.append((a, x)); a = y
    out.append((a, len(g)))
    out = [(x, y) for x, y in out if ndig(g[x:y]) >= 7]
    for k, (x, y) in enumerate(out):                       # a small number standing before a telephone number
        m = re.match(r"\d{1,6} (?=0\d{1,2}[-.)]\d{3,4}[-.]\d{4}$)", g[x:y])
        if m: out[k] = (x + m.end(), y)
    return out or [(0, len(g))]
ndig = lambda s: sum(c.isdigit() or c in MASK for c in s)

def of_page(P):
    L = lines_of(P); found = []
    def add(line, s, e, how, extra=None):
        cs = line["chars"][s:e]; txt = "".join(c for c, _ in cs)
        i = L.index(line); before = line["text"][max(0, s - 40):s]; after = line["text"][e:e + 24]
        near = [o for o in L if o is not line and o["ang"] == line["ang"] and 0 < line["b"] - o["b"] < 3.2 * line["h"]]
        near.sort(key=lambda o: line["b"] - o["b"]); q = next((q for _, q in cs if q), None)
        above = ""
        if near and q:                                       # what stands over it (a table's label)
            o = near[0]; hit = [k for k, (_, z) in enumerate(o["chars"]) if z and z[2] > q[0] - 20 and z[0] < q[2] + 60]
            if hit: above = o["text"][max(0, hit[0] - 6):hit[-1] + 6]
        qs = [z for c, z in cs if z]
        f = {"text": txt, "how": how, "before": before, "after": after, "above": above[:60], "boxes": boxes(qs)}
        if extra:
            f["text"] += "⏎" + extra["text"]; f["boxes"] += extra["boxes"]
        found.append(f)
    for line in L:
        t = line["text"]; spans = []
        for m in BOXED.finditer(t): spans.append((m.start(), m.end())); add(line, *m.span(), "boxed")
        for m in GROUP.finditer(t):
            s, e = m.span()
            s += len(re.match(r"(?:[xX×][^\dxX×*]+)?", m.group()).group())       # the x of "Fax. 02-…" hides nothing
            if any(a <= s < b for a, b in spans): continue
            g = t[s:e]
            while e > s and not (t[e - 1].isdigit() or t[e - 1] in MASK): e -= 1
            if sum(c.isdigit() for c in g) >= 3 and ndig(g) >= 7:
                for x, y in tokens(t[s:e]):
                    x, y = s + x, s + y
                    if x and t[x - 1].isalpha() and t[x - 1].isascii(): x -= 1       # a passport's letter
                    if sum(c.isdigit() for c in t[x:y]) >= 3 and not (x < s and t[x] in MASK): add(line, x, y, "line")
            # cut short by a separator at the end of its cell, digits under it
            tail = re.match(r"[ ]?[-‐‑–—−.)]?(?=\s*(?:\t|$))", t[e:])
            if tail and 2 <= ndig(g) < 14 and (tail.group().strip() or re.search(r"[-–.]", g)):
                q = line["chars"][s][1] or next((z for _, z in line["chars"][s:e] if z), None)
                for o in L:
                    if o["ang"] != line["ang"] or not 0.5 * line["h"] < o["b"] - line["b"] < 2.2 * line["h"]: continue
                    for n in re.finditer(r"(?:(?<=\t)|^)[-–]?\d[\d\-–. ]*", o["text"]):
                        z = o["chars"][n.start()][1]
                        if z and q and abs(z[0] - q[0]) < 6 * line["h"] and z[0] < q[2] + 2 * line["h"] and 7 <= ndig(g) + ndig(n.group()) <= 16 and not re.fullmatch(r"[\d.,]+", g.strip() + n.group().strip()):
                            qs = [b for _, b in o["chars"][n.start():n.end()] if b]
                            add(line, s, e + len(tail.group()), "wrapped", {"text": n.group().strip(), "boxes": boxes(qs)}); break
        for m in AT.finditer(t):
            a, z = m.span()                                    # a path, a quote or a bracket before the name
            cut = [k for k in range(a, t.find("@", a) if "@" in t[a:z] else a) if t[k] in "/\"'“”‘’<=*|;"]
            if len(m.group()) > 2: add(line, cut[-1] + 1 if cut else a, z, "at")
    return found

if __name__ == "__main__":
    rows, sp = [], split()
    for i in side_ids(side):
        v = index(i)
        for p, P in enumerate(v["pages"]):
            if not P.get("runs"): continue
            for f in of_page(P): rows.append({"doc": i, "group": sp[i]["group"], "page": p, **f})
    for k, r in enumerate(rows): r["n"] = k
    save_jsonl(f"{OUT}/cands-{side}.jsonl", rows)
    print(side, "candidates", len(rows), dict(collections.Counter(r["how"] for r in rows)), "documents", len({r["doc"] for r in rows}), "different", len({(r["group"], r["text"]) for r in rows}))
