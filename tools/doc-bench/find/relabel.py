"""A second, blind labelling of a random sample: prints masked windows without the first label, then compares.

  python -I relabel.py --side dev|held --show            60 likely + 40 other rows, digits after the third masked
  python -I relabel.py --side dev|held --check <file>    lines "<row> <kind>/<cover>" against the first labels
"""
import sys, re, random, collections
sys.path.insert(0, __file__.rsplit("/", 1)[0])
from common import *
side = sys.argv[sys.argv.index("--side") + 1]
rows = jsonl(f"{OUT}/truth-{side}.jsonl"); rnd = random.Random(23)
likely = [r for r in rows if r["kind"] != "none"]; rest = [r for r in rows if r["kind"] == "none"]
kinds = collections.defaultdict(list)
for r in likely: kinds[r["kind"]].append(r)
pick = [r for k in sorted(kinds) for r in rnd.sample(kinds[k], min(len(kinds[k]), 9))]
pick += rnd.sample([r for r in rest if r["how"] != "at" and re.search(r"-|\)|^\d+$", r["text"])], 40)
rnd.shuffle(pick)
m9 = lambda s: re.sub(r"\d", "9", s).replace("\t", "⇥")
if "--show" in sys.argv:
    for k, r in enumerate(pick):
        t = re.sub(r"(?<=\d\d\d)\d", "9", r["text"]).replace("\t", "⇥") if r["how"] != "at" else re.sub(r"[a-z]", "a", m9(r["text"]))
        print(k, m9(r["before"][-22:]), f"«{t}»", m9(r["after"][:10]), "^", m9(r["above"][:20]))
else:
    a = {int(x.split()[0]): x.split()[1].split("/") for x in open(sys.argv[-1]) if x.strip()}
    kind = sum(a[k][0] == r["kind"] for k, r in enumerate(pick)); both = sum(a[k] == [r["kind"], r["cover"]] for k, r in enumerate(pick))
    n = len(pick); pa = collections.Counter(v[0] for v in a.values()); pb = collections.Counter(r["kind"] for r in pick)
    pe = sum(pa[k] * pb[k] for k in pa) / n / n
    print(side, "rows", n, "same kind", kind, "same kind and cover", both, "kappa(kind)", round((kind / n - pe) / (1 - pe), 3))
    for k, r in enumerate(pick):
        if a[k] != [r["kind"], r["cover"]]: print(k, "first", r["kind"], r["cover"], "second", *a[k])
