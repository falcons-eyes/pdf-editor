"""Scores what run.mjs found against the labels; aggregates → results/find-<side>.json, each miss and false find →
$DATA/out/find/errors-<side>-<condition>.jsonl (private).   python -I score.py --side dev|held [--quiet]

A number is found when the boxes of the app's matches cover at least 85 % of it (points over the letters' body, the top
and bottom fifth left out: OCR boxes are a little lower or higher). The kind the app gives is scored apart. A false find is a
match with less than 30 % of its own boxes over anything labelled, except "no" (already masked). Placeholders and cut-short
numbers ("any") are neither. Intervals: 95 %, bootstrap over document groups.
"""
import sys, re, collections
sys.path.insert(0, __file__.rsplit("/", 1)[0])
from common import *
import numpy as np
KINDS = ["rrn", "frn", "card", "passport", "account", "mobile", "phone", "email", "bizno", "corp", "driver"]
APP = KINDS[:9]

def points(b, nx=16, ny=3, inset=0.2):
    x0, y0, x1, y1 = b; tall = (y1 - y0) > 1.5 * (x1 - x0)
    ix, iy = (inset * (x1 - x0), 0) if tall else (0, inset * (y1 - y0))
    if tall: nx, ny = ny, nx
    xs, ys = np.linspace(x0 + ix, x1 - ix, nx + 2)[1:-1], np.linspace(y0 + iy, y1 - iy, ny + 2)[1:-1]
    return np.array([(x, y) for x in xs for y in ys])
def hidden(ps, boxes): # which points lie in one of the boxes
    h = np.zeros(len(ps), bool)
    for x0, y0, x1, y1 in boxes: h |= (ps[:, 0] >= x0) & (ps[:, 0] <= x1) & (ps[:, 1] >= y0) & (ps[:, 1] <= y1)
    return h
def cover(tb, ab):
    """Share of the boxes tb (by width) under the boxes ab."""
    w = [max(1e-6, max(b[2] - b[0], b[3] - b[1])) for b in tb]
    return sum(k * hidden(points(b), ab).mean() for k, b in zip(w, tb)) / sum(w)

def truth_real(side):
    c = {r["n"]: r for r in jsonl(f"{OUT}/cands-{side}.jsonl")}; T = collections.defaultdict(list)
    for r in jsonl(f"{OUT}/truth-{side}.jsonl"):
        if r["kind"] == "none": continue
        for n in r["seen"]: T[c[n]["doc"], c[n]["page"]].append({"kind": r["kind"], "cover": r["cover"], "boxes": c[n]["boxes"], "n": n, "form": r["how"], "text": c[n]["text"]})
    return T
def score(T, found, gof, which):
    """rows of truth and of matches, per document"""
    tr, fp, pages, failed = [], [], collections.Counter(), 0
    for d in found:
        if "error" in d: failed += 1; continue
        M = collections.defaultdict(list)
        for m in d[which]: M[m["page"]].append(m)
        for p in d["read"]:
            pages[d["doc"]] += 1; ts, ms = T.get((d["doc"], p), []), M[p]
            for t in ts:
                if t["cover"] != "yes": continue
                near = [m for m in ms if cover(t["boxes"], m["boxes"]) > 0.1]
                share = cover(t["boxes"], [b for m in near for b in m["boxes"]]) if near else 0
                tr.append({**t, "doc": d["doc"], "page": p, "share": share, "as": max(near, key=lambda m: cover(t["boxes"], m["boxes"]))["kind"] if near else None})
            for m in ms:
                on = [t for t in ts if t["cover"] != "no"]
                if cover(m["boxes"], [b for t in on for b in t["boxes"]]) < 0.3 and not any(cover(t["boxes"], m["boxes"]) > 0.5 for t in on): fp.append({**m, "doc": d["doc"], "page": p})
    return tr, fp, pages, failed
def boot(vals, reps=1000):
    """vals: {group: (numerator, denominator)} → 95 % interval of the ratio of sums"""
    a = np.array(list(vals.values()), float)
    if len(a) < 2 or a[:, 1].sum() == 0: return None
    rng = np.random.default_rng(5); k = rng.integers(0, len(a), (reps, len(a))); s = a[k].sum(1); ok = s[:, 1] > 0
    return [round(float(x), 4) for x in np.percentile(s[ok, 0] / s[ok, 1], [2.5, 97.5])]
def table(tr, fp, pages, gof, app=APP):
    out = {}; npages = sum(pages.values())
    for k in KINDS + ["all"]:
        rows = [t for t in tr if t["kind"] == k or k == "all" and t["kind"] in app]; fs = [f for f in fp if f["kind"] == k or k == "all"]
        if not rows and not fs: continue
        g = collections.defaultdict(lambda: [0, 0]); dd = collections.defaultdict(list); hit = right = part = 0
        for t in rows:
            h = t["share"] >= 0.85; hit += int(h); right += int(h and t["as"] == t["kind"]); part += int(0.1 < t["share"] < 0.85)
            g[gof[t["doc"]]][0] += int(h); g[gof[t["doc"]]][1] += 1; dd[t["doc"]].append(h)
        gp = collections.defaultdict(lambda: [0, 0])
        for d, n in pages.items(): gp[gof[d]][1] += n
        for f in fs: gp[gof[f["doc"]]][0] += 1
        o = {"numbers": len(rows), "documents": len(dd), "groups": len(g), "found": hit, "right_kind": right, "partly_covered": part,
             "false": len(fs), "false_documents": len({f["doc"] for f in fs}), "false_per_100_pages": round(100 * len(fs) / max(1, npages), 3), "false_per_100_pages_ci": [round(100 * x, 3) for x in boot(gp) or []]}
        if rows: o.update(recall=round(hit / len(rows), 4), recall_ci=boot(g), recall_document_mean=round(float(np.mean([np.mean(v) for v in dd.values()])), 4))
        out[k] = o
    return out
if __name__ == "__main__":
    side = sys.argv[sys.argv.index("--side") + 1]; sp = split(); res = {}
    path = f"{RESULTS}/find-{side}.json"
    if os.path.exists(path): res = json.load(open(path))
    real = truth_real(side)
    for cond in ["text", "vision", "paddle"]:
        for name, T in [(f"{side}-{cond}", real), (f"synth-{side}-{cond}", None)]:
            f = f"{OUT}/found-{name}.json"
            if not os.path.exists(f): continue
            found = json.load(open(f))
            if T is None:
                T = collections.defaultdict(list)
                for r in jsonl(f"{OUT}/synth-{side}.jsonl"): T[r["doc"], r["page"]].append(r)
                gof = {d["doc"]: d["doc"] for d in found}
            else: gof = {i: v["group"] for i, v in sp.items()}
            o = {}
            for which in ["default", "bizno", "corp"]:
                if not any(which in d for d in found): continue   # reads kept from before that set
                tr, fp, pages, failed = score(T, found, gof, which)
                o[which] = {"documents": len(pages), "pages": sum(pages.values()), "failed_documents": failed, "kinds": table(tr, fp, pages, gof, APP + ["corp"] if which == "corp" else APP)}
                if which == "bizno": save_jsonl(f"{OUT}/errors-{name}.jsonl", [{"miss": 1, **t} for t in tr if t["share"] < 0.85 or t["as"] != t["kind"]] + [{"false": 1, **x} for x in fp])
            if name.startswith("synth"):
                forms = collections.defaultdict(lambda: [0, 0])
                tr, *_ = score(T, found, gof, "bizno")
                for t in tr: forms[f"{t['kind']}: {t['form']}"][0] += int(t["share"] >= 0.85); forms[f"{t['kind']}: {t['form']}"][1] += 1
                o["forms_found_of"] = dict(sorted(forms.items()))
            res[("synthetic " if name.startswith("synth") else "") + cond] = o
    os.makedirs(RESULTS, exist_ok=True); json.dump(res, open(path, "w"), indent=1, ensure_ascii=False)
    if "--quiet" not in sys.argv:
        for c, o in res.items():
            b = o["bizno"]; print(f"\n{side} · {c}: {b['documents']} documents, {b['pages']} pages, failed {b['failed_documents']}  (all kinds on)")
            print(f"{'kind':9}{'numbers':>8}{'docs':>6}{'found':>7}{'recall':>8} {'95 %':<16}{'doc mean':>9}{'right kind':>11}{'part':>5}{'false':>7}{'/100 p':>8}")
            for k, v in b["kinds"].items():
                ci = "–".join(f"{x:.2f}" for x in v.get("recall_ci") or []); print(f"{k:9}{v['numbers']:>8}{v['documents']:>6}{v['found']:>7}{v.get('recall', float('nan')):>8.3f} {ci:<16}{v.get('recall_document_mean', float('nan')):>9.3f}{v['right_kind']:>11}{v['partly_covered']:>5}{v['false']:>7}{v['false_per_100_pages']:>8.2f}")
