"""The pages drawn and read for the OCR part: up to 5 pages with a number to cover per document (at random), and 150
pages of other documents without any.   python -I pages.py --side dev|held   → ocr-pages-<side>.json"""
import sys, random, collections
sys.path.insert(0, __file__.rsplit("/", 1)[0])
from common import *
side = sys.argv[sys.argv.index("--side") + 1]; rnd = random.Random(11)
if os.path.exists(f"{OUT}/ocr-pages-{side}.json") and "--new" not in sys.argv: print(side, "pages kept"); sys.exit()   # drawn once
c = {r["n"]: r for r in jsonl(f"{OUT}/cands-{side}.jsonl")}; hit = collections.defaultdict(set)
for r in jsonl(f"{OUT}/truth-{side}.jsonl"):
    if r["kind"] != "none":
        for n in r["seen"]: hit[c[n]["doc"]].add((c[n]["page"], r["cover"]))
out = {}
for d, s in sorted(hit.items()):
    p = sorted({a for a, v in s if v == "yes"}); out[d] = sorted(rnd.sample(p, min(5, len(p))))
none, ids = [], side_ids(side); rnd.shuffle(ids)
for d in ids:
    if len(none) >= 150: break
    v = index(d)["pages"]; ok = [k for k, p in enumerate(v) if len(p.get("text", "")) > 200 and k not in {a for a, _ in hit.get(d, ())}]
    if ok: none.append((d, rnd.choice(ok)))
for d, k in none: out[d] = sorted(set(out.get(d, [])) | {k})
out = {d: p for d, p in out.items() if p}
json.dump(out, open(f"{OUT}/ocr-pages-{side}.json", "w"))
print(side, "pages to read", sum(map(len, out.values())), "documents", len(out))
