"""Candidates that can only be a date, an amount, a time, a decimal or a row of small numbers are set aside;
the rest is what a person reads.   python -I triage.py --side dev|held   → read-<side>.jsonl, counts only
Applied unchanged to both sides. `seen` counts how often the same text occurs in the same document group."""
import sys, re, collections
sys.path.insert(0, __file__.rsplit("/", 1)[0])
from common import *
side = sys.argv[sys.argv.index("--side") + 1]

DATE = r"(?:(?:19|20)\d\d\s?[-./–]\s?[01]?\d\s?[-./–]\s?[0-3]?\d\.?|(?:19|20)\d\d(?:0[1-9]|1[0-2])(?:0[1-9]|[12]\d|3[01])|\d\d[-./][01]\d[-./][0-3]\d\.?|(?:19|20)\d\d\s?[-./–~]\s?(?:19|20)\d\d|(?:19|20)\d\d\s?[-./]\s?[01]?\d\.?|[01]?\d[-./][0-3]?\d[-./](?:19|20)?\d\d|[01]?\d[./-][0-3]?\d)"
SMALL = r"(?:[-+]?\d{1,3}(?:\s?,\s?\d{3})+(?:\.\d+)?|[-+]?\d+\.\d+|\d{1,2}:\d\d(?::\d\d)?(?:\.\d+)?|(?:19|20)\d\d|\d{1,3})"
ONLY = re.compile(rf"^[(\s]*(?:{DATE}|{SMALL})(?:[\s,~()/⏎:–-]+(?:{DATE}|{SMALL}))*[)\s.]*$")
def plain(r):
    """What cannot be a sensitive number whatever is written beside it, or None."""
    t, g = r["text"].strip(), re.sub(r"\D", "", r["text"])
    if r["how"] == "at" or re.search(r"\+\s*$", r["before"]): return None
    if r["how"] == "boxed" and re.search(r"[-‐–—]", t) and 10 <= len(g) <= 16: return None
    if re.search(r"[*＊●○•xX×]", t): return None if re.search(r"[*＊●○•xX×]{3,}|\d[xX*]{2}", t) else "sign"
    if re.fullmatch(rf"\(?{DATE}(?:\s*[~–-]\s*{DATE})?\)?", t): return "date"
    if re.fullmatch(r"\(?[-+]?\d{1,3}(?:\s?,\s?\d{3})+(?:\.\d+)?\)?", t): return "amount"
    if re.fullmatch(r"[-+(]?\d+\.\d+\)?", t): return "decimal"
    phoneish = re.match(r"^\(?0\d{1,2}[)\s.-]", t) or re.match(r"^\(?\+?82", t) or re.match(r"^1[5-8]\d\d\D", t)
    if not phoneish and ONLY.match(t) and not re.fullmatch(r"\d{2,6}(?:\s?[-–]\s?\d{2,7}){1,4}", t): return "small"
    if len(g) > 12 and re.search(r"☎", r["before"]): return None        # lines printed over one another
    if len(g) > 20 or (len(g) > 16 and not re.search(r"-", t)): return "long"
    return None
rows, why, group = jsonl(f"{OUT}/cands-{side}.jsonl"), collections.Counter(), {}
for r in rows:
    w = plain(r)
    if w: why[w] += 1; continue
    k = (r["group"], r["how"] == "wrapped", r["text"])
    if k in group: group[k]["seen"].append(r["n"])
    else: group[k] = {**r, "seen": [r["n"]]}
out = list(group.values())
save_jsonl(f"{OUT}/read-{side}.jsonl", out)
print(side, "set aside", dict(why), "to read", len(out), dict(collections.Counter(r["how"] for r in out)), "documents", len({r["doc"] for r in out}))
