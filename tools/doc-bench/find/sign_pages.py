"""Pages for the signing-place labels, picked without the app's detector.   python -I sign_pages.py --side dev|held
last: the last page of every document in 01, 02, 07. words: pages with a loosely matched word for signing (01, 02, 07: up to
2 more a document; other folders: 1). scan: pages without text in 01–05 and 07 (2 a document). random: 40 pages of any kind.
→ sign-pages-<side>.json (kept once made); counts only"""
import sys, re, random, collections
sys.path.insert(0, __file__.rsplit("/", 1)[0])
from common import *
LOOSE = re.compile(r"서\s*명|날\s*인|직\s*인|[(（\[]\s*인\s*[)）\]]|㊞|(?:^|\s)인(?:\s|$)|印|signature|\bsigned\b|\bsign here|sign\s*:|\bby\s*:|seal\b|성\s*명|대\s*표\s*(?:이\s*사|자)|신\s*청\s*인|위\s*임\s*인|동\s*의\s*인", re.I | re.M)
STRONG = re.compile(r"[(（\[]\s*인\s*[)）\]]|㊞|서\s*명\s*(?:란|[:：)）]|또는)|날\s*인\s*[)）:：]|signature\s*[:_]|\bby\s*:|authorized sign", re.I)
if __name__ == "__main__":
    side = sys.argv[sys.argv.index("--side") + 1]; path = f"{OUT}/sign-pages-{side}.json"
    if os.path.exists(path): print(side, "pages kept"); sys.exit()
    rnd, out, every, seen = random.Random(31), [], [], set()
    sp = split()
    ids = side_ids(side); rnd.shuffle(ids); others = 0; per = collections.Counter()
    for d in ids:
        P = [p for p in index(d)["pages"]]; f = d[:2]
        if not P: continue
        def add(k, why):
            if (d, k) not in seen: seen.add((d, k)); out.append({"doc": d, "page": k, "why": why})
        if per[sp[d]["group"]] >= 3: continue                      # near-duplicates: three documents of a family at most
        per[sp[d]["group"]] += 1
        text = [p.get("text", "") for p in P]
        for k in range(min(len(P), 400)): every.append((d, k))
        if f in ("01", "02", "07"): add(len(P) - 1 if len(P) <= 400 else 399, "last")
        hit = [k for k, t in enumerate(text) if (LOOSE if f in ("01", "02", "07") else STRONG).search(t)]
        if f in ("01", "02", "07"):
            for k in rnd.sample(hit, min(2, len(hit))): add(k, "words")
        elif hit and others < 45: others += 1; add(rnd.choice(hit), "words")
        blank = [k for k, t in enumerate(text) if not t.strip() and "error" not in P[k]]
        if f in ("01", "02", "03", "04", "05", "07"):
            for k in rnd.sample(blank, min(2, len(blank))): add(k, "scan")
    for d, k in rnd.sample([e for e in every if e not in seen], 40): out.append({"doc": d, "page": k, "why": "random"})
    for r in out: r["blank"] = not index(r["doc"])["pages"][r["page"]].get("text", "").strip()
    json.dump(out, open(path, "w"))
    print(side, len(out), dict(collections.Counter(r["why"] for r in out)), "documents", len({r["doc"] for r in out}))
