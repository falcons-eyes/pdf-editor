"""Check on triage.py: what it set aside although a word for a sensitive number stands beside it (masked, for reading)."""
import sys, re, collections
sys.path.insert(0, __file__.rsplit("/", 1)[0])
from common import *
side = sys.argv[sys.argv.index("--side") + 1]
sys.argv = ["triage.py", "--side", side]
import io, contextlib
with contextlib.redirect_stdout(io.StringIO()): from triage import plain, rows
KEY = re.compile(r"주민|등록번호|외국인|여권|계좌|카드\s*번호|전화|휴대|핸드폰|팩스|연락처|면허|사업자|법인번호|☎|\btel|\bfax|phone|account no|passport", re.I)
m9 = lambda s: re.sub(r"\d", "9", s).replace("\t", "⇥")
seen, n = set(), collections.Counter()
for r in rows:
    w = plain(r)
    if not w: continue
    n[w, r["how"]] += 1
    if not (KEY.search(r["before"][-16:]) or KEY.search(r["above"]) or r["how"] == "boxed"): continue
    k = (r["group"], m9(r["text"])[:14], r["before"][-6:])
    if k in seen: continue
    seen.add(k); print(r["n"], w, r["how"], m9(r["before"][-18:]), "«", re.sub(r"(?<=\d\d)\d", "9", r["text"]).replace("\t", "⇥")[:50], "»", "^", m9(r["above"][:24]))
print(dict(n))
