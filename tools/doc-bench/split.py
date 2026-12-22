"""Split the documents into development and held-out, near-duplicates always on one side.

  python -I tools/doc-bench/split.py        needs $DATA/manifest.json and $DATA/index/ (index.mjs)

Two documents are near-duplicates when their files are identical, their text shares half of its 6-character shingles
(MinHash estimate; one contained in the other counts at 0.7), or their names are the same but for digits, dates and
copy marks. Groups are chained (A~B, B~C: one group). Within each folder, whole groups go to held-out until it has
about 40 % of the folder's groups, in the order of a hash of the group, so a rerun gives the same split. A split
that exists is never changed: new documents are added to it. Prints counts only.
"""
import gzip, hashlib, json, os, re, sys, unicodedata
from collections import Counter, defaultdict
import numpy as np

DATA = os.environ.get("DOC_BENCH_DATA", os.path.expanduser("~/datasets/docs-private"))
man = [d for d in json.load(open(f"{DATA}/manifest.json")) if not d.get("error")]
by_sha, docs = {}, []
for d in man:
    if d["sha"] not in by_sha:
        by_sha[d["sha"]] = d["id"]; docs.append(d)

rng = np.random.default_rng(7)
A, B, P = rng.integers(1, 2**31 - 1, 128, dtype=np.uint64), rng.integers(0, 2**31 - 1, 128, dtype=np.uint64), np.uint64(2**31 - 1)
def shingles(t):
    t = re.sub(r"[\W\d_]+", "", t)[:60000]
    return np.unique(np.array([int.from_bytes(hashlib.blake2b(t[i:i + 6].encode(), digest_size=4).digest(), "little") % (2**31 - 1) for i in range(len(t) - 5)], dtype=np.uint64)) if len(t) >= 100 else None
def stem(name):
    s = unicodedata.normalize("NFC", os.path.basename(name)).rsplit(".", 1)[0].lower()
    s = re.sub(r"copy|복사본|사본|final|최종|수정본?|서명본?|signed|v?\d+|[\W_]+", "", s)
    return s if len(s) >= 5 else None

sig, size, stems = {}, {}, defaultdict(list)
for d in docs:
    v = json.loads(gzip.open(f"{DATA}/index/{d['id']}.json.gz").read())
    s = shingles("".join(p.get("text", "") for p in v["pages"]))
    if s is not None:
        sig[d["id"]] = np.min((A[:, None] * s[None, :] + B[:, None]) % P, axis=1); size[d["id"]] = len(s)
    if stem(d["name"]): stems[stem(d["name"])].append(d["id"])

up = {d["id"]: d["id"] for d in docs}
def root(x):
    while up[x] != x: up[x] = up[up[x]]; x = up[x]
    return x
def join(a, b): up[max(root(a), root(b))] = min(root(a), root(b))
ids = sorted(sig); M = np.stack([sig[i] for i in ids]); n = np.array([size[i] for i in ids], float)
for i in range(len(ids)):
    j = (M[i + 1:] == M[i]).mean(1); lo, hi = np.minimum(n[i + 1:], n[i]), np.maximum(n[i + 1:], n[i])
    inter = j / (1 + j) * (n[i + 1:] + n[i])
    for k in np.nonzero((j >= 0.5) | ((inter / lo >= 0.7) & (j >= 0.08)))[0]: join(ids[i], ids[i + 1 + k])
for g in stems.values():
    for x in g[1:]: join(g[0], x)

groups = defaultdict(list)
for d in docs: groups[root(d["id"])].append(d["id"])
folder = {d["id"]: d["folder"] for d in docs}
path = f"{DATA}/split.json"
old = json.load(open(path)) if os.path.exists(path) else {}
out, per = dict(old), defaultdict(list)
for g, m in groups.items():
    had = {old[x]["side"] for x in m if x in old}
    if had: side = "held" if had == {"held"} else "dev"
    else:
        per[Counter(folder[x] for x in m).most_common(1)[0][0]].append((hashlib.sha256(g.encode()).hexdigest(), m)); continue
    for x in m: out.setdefault(x, {"side": side, "group": g})
for f, gs in per.items():
    gs.sort(); cut = round(0.4 * len(gs))
    for k, (_, m) in enumerate(gs):
        for x in m: out[x] = {"side": "held" if k < cut else "dev", "group": root(x)}
json.dump(out, open(path, "w"), indent=0)
print("documents", len(man), "unique files", len(docs), "groups", len(groups), "largest groups", sorted(map(len, groups.values()))[-6:])
c = Counter((folder[i], v["side"]) for i, v in out.items())
for f in sorted(set(folder.values())): print(f, "dev", c[f, "dev"], "held", c[f, "held"])
