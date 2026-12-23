"""Choose candidate pages for the OCR bench from the index: born-digital pages whose text layer looks trustworthy.

  python -I tools/doc-bench/ocr/pages.py        writes $DATA/out/ocr/candidates.json; prints how many pages each check dropped

Documents are taken round-robin over near-duplicate groups (at most GROUP a group, DOCS a side), CAND pages each, all in
the order of a hash, so a rerun gives the same list. render.mjs draws them and truth.py checks the drawn page against the
layer and keeps the first two pages a document that pass.
"""
import gzip, hashlib, json, os, re, unicodedata
from collections import Counter, defaultdict

DATA = os.environ.get("DOC_BENCH_DATA", os.path.expanduser("~/datasets/docs-private"))
OUT = f"{DATA}/out/ocr"
DOCS, GROUP, CAND = 300, 8, 3
key = lambda *a: hashlib.sha256("|".join(map(str, a)).encode()).hexdigest()
def known(c):
    o = ord(c)
    return o < 0x250 or 0x370 <= o < 0x400 or 0x2000 <= o < 0x3400 or 0xAC00 <= o < 0xD7B0 or 0x4E00 <= o < 0xA000 or 0xFF00 <= o < 0xFFF0 or 0x1100 <= o < 0x1200 or 0xF900 <= o < 0xFB07

split = json.load(open(f"{DATA}/split.json"))
drop, cands, groups = {"dev": Counter(), "held": Counter()}, {}, {"dev": defaultdict(list), "held": defaultdict(list)}
for i, v in split.items():
    c, good = drop[v["side"]], []
    for n, p in enumerate(json.loads(gzip.open(f"{DATA}/index/{i}.json.gz").read())["pages"]):
        c["pages"] += 1
        if p.get("error"): c["page error"] += 1; continue
        t = re.sub(r"\s", "", p["text"])
        if len(t) < 50: c["under 50 characters"] += 1
        elif n >= 60: c["past page 60 (pictures and hidden text not indexed)"] += 1
        elif p["inv"] > 0.02: c["invisible text"] += 1
        elif p["img"] > 0.5: c["picture over half the page"] += 1
        elif sum(unicodedata.category(x) in ("Co", "Cn", "Cc") or x == "\ufffd" for x in t) > 0.01 * len(t): c["private-use or replacement characters"] += 1
        elif sum(map(known, t)) < 0.98 * len(t): c["characters of other scripts (broken encoding)"] += 1
        else: good.append(n); c["left"] += 1
    if good:
        cands[i] = sorted(good, key=lambda n: key(i, n))[:CAND]; groups[v["side"]][v["group"]].append(i)
out = []
for side, gs in groups.items():
    order = sorted(((k, key(g), i) for g, m in gs.items() for k, i in enumerate(sorted(m, key=key)) if k < GROUP))
    take = [i for _, _, i in order[:DOCS]]
    out += [{"doc": i, "page": n, "side": side, "group": split[i]["group"], "folder": i[:2]} for i in take for n in cands[i]]
    print(side, dict(drop[side]), "| documents", len(take), "groups", len({split[i]["group"] for i in take}))
json.dump(out, open(f"{OUT}/candidates.json", "w"))
print("pages to draw", len(out))
