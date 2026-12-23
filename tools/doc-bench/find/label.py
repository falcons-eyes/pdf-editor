"""First labels by the written guideline (GUIDELINE.md); a person's decisions, by candidate number, overrule them.

  python -I label.py --side dev|held     read-<side>.jsonl + marks-<side>.json → truth-<side>.jsonl
  python -I label.py --side dev|held --left   what no rule marks as a number to cover, masked, for reading

Label: kind (or "none"), cover: "yes" (should be offered), "no", "any" (a placeholder, or cut short: neither a miss
nor a false find).
"""
import sys, re, collections
sys.path.insert(0, __file__.rsplit("/", 1)[0])
from common import *
AREA = {"02", "031", "032", "033", "041", "042", "043", "044", "051", "052", "053", "054", "055", "061", "062", "063", "064", "070", "080", "0502", "0503", "0504", "0505", "0506", "0507", "0508"}
CELL = {"010", "011", "016", "017", "018", "019"}
REP = re.compile(r"1(?:5(?:22|33|44|51|66|77|88|99)|6(?:00|11|44|61|66|68|70|77|88|99)|8(?:00|11|33|55|77|99))$")
TEL = re.compile(r"전\s*화|연\s*락|휴\s*대|핸드폰|팩\s*스|\btel|\bfax|\bphone|mobile|☎|☏|📞|콜\s*센터|고객\s*센터|문의|^T\W|\bT[.:]|\bF[.:]|\bM[.:]|\bH\.?P", re.I)
CITE = re.compile(r"\bpp?\.?\s*$|\bpages?\s*$|\bvol|\bno\.|[:(]\s*$.*\d|arxiv|doi|isbn|issn|journal|proceed|systems,", re.I)
BANK = re.compile(r"은\s*행|계\s*좌|예금주|입\s*금|송\s*금|국민|신한|우리|하나|기업|농협|뱅크|account|\bbank", re.I)
BIZ = re.compile(r"사\s*업\s*자|등\s*록\s*번\s*호|business", re.I)
RES = re.compile(r"주\s*민|resident", re.I)
ALIEN = re.compile(r"외\s*국\s*인\s*등\s*록|alien", re.I)
CORP = re.compile(r"법\s*인\s*(?:\(?\s*주민\s*\)?\s*)?(?:등\s*록|번\s*호)|corporat", re.I)
DRIVE = re.compile(r"운\s*전|면\s*허|driver", re.I)
PASS = re.compile(r"여\s*권|passport", re.I)
CARD = re.compile(r"카\s*드|card", re.I)
MASK = re.compile(r"[*＊●○•xX×]{2,}")

def groups(t): return [g for g in re.split(r"\D+", t) if g]
def fake(g):
    """A placeholder: one digit over and over, or counting up."""
    tail = g[-8:] if len(g) > 8 else g
    return len(set(tail)) <= 1 or tail in "01234567890123456789" or tail[-7:] in "01234567890123456789" or len(set(g[-7:])) == 1 or g[3:] in ("12345678", "00000000", "11112222", "12341234", "11111111")
def day(s): return len(s) == 6 and 1 <= int(s[2:4]) <= 12 and 1 <= int(s[4:]) <= 31
def label(r):
    if r["how"] == "boxed": r = {**r, "text": re.sub(r"[\s]+", "", r["text"])}
    t, how = r["text"], r["how"]; near = r["before"] + " " + r["above"]; line = r["before"]; g = groups(t); d = "".join(g)
    if how == "at":
        a = re.sub(r"\s*\((?:at)\)\s*|\s*\[(?:at)\]\s*|＠", "@", t, flags=re.I)
        a = re.sub(r"\s+", "", a)
        if MASK.search(t): return "email", "no"
        m = re.search(r"[\w.+%-]+@[\w-]+(?:\.[\w-]+)*\.[A-Za-z]{2,}", a)
        if not m: return "none", "no"
        return "email", "any" if re.search(r"@(?:example|test|email|domain|company)\.", a, re.I) else "yes"
    if MASK.search(t):
        return ("rrn" if RES.search(near) else "phone" if g and g[0] in AREA | CELL else "none"), "no"
    hide = "any" if fake(d) else "yes"
    if re.search(r"\+\s*$", line) and TEL.search(line) and 9 <= len(d) <= 14: return "phone", hide
    plus = re.match(r"^\(?\+\s?(\d{1,3})", t)
    if plus and 9 <= len(d) <= 14 and re.search(r"[- .)(]|\d{9}", t[2:]):
        k = d[2:].lstrip("0") if d.startswith("82") else ""
        return ("mobile" if k.startswith("1") and len(k) in (9, 10) else "phone"), hide
    z = g[1:] if g and g[0] in ("82", "0082") and len(g) > 1 else None
    if z and len(z) == 3 and len(z[2]) == 4 and len(z[1]) in (3, 4): return ("mobile" if z[0].lstrip("0") in {c[1:] for c in CELL} else "phone"), hide
    clean = re.sub(r"\s*([-‐‑–—−.)·/])\s*", r"\1", t.strip().lstrip("("))
    clean = re.sub(r"\s*\(\d?$", "", clean)
    m = re.match(r"^(0(?:2|50\d|\d\d)|82|\d{2,4})[-‐‑–—−.) ·/]?(\d{3,4})[-‐‑–—−. ·/]?(\d{4})$", clean)
    if m and (not re.search(r"\d\.\d+\.\d", t) or TEL.search(near) or m.group(1) in CELL | AREA):
        a = m.group(1)
        if a in CELL and (re.search(r"\D", clean) or TEL.search(near) or len(d) == 11): return "mobile", hide
        if a in AREA and (re.search(r"\D", clean) or TEL.search(near)): return "phone", hide
    if len(g) == 2 and len(g[0]) == 4 and len(g[1]) == 4 and REP.match(g[0]) and "–" not in t and not CITE.search(line): return "phone", hide
    if TEL.search(line[-14:]) and 7 <= len(d) <= 11 and (d[0] == "0" and len(d) > 8 or [len(x) for x in g] in ([4, 4], [3, 4], [8])): return "phone", hide
    if re.fullmatch(r"\(?1?[ -]?[2-9]\d\d\)?[ .–-]{1,2}\d{3}[ .–-]\d{4}", t) and (t[0] == "(" or TEL.search(line[-14:]) or re.search(r"\[\(?$", line)): return "phone", hide   # North America
    if len(g) == 2 and len(g[0]) == 6 and len(g[1]) == 7:
        if CORP.search(line[-24:]): return "corp", hide
        if ALIEN.search(line): return "frn", hide
        if RES.search(near) and day(g[0]): return ("rrn" if g[1][0] in "1234" else "frn" if g[1][0] in "5678" else "corp"), hide
        if day(g[0]) and g[1][0] in "12345678" and not CORP.search(near): return ("rrn" if g[1][0] in "1234" else "frn"), hide
        return "corp", hide
    if len(d) > 12 and re.search(r"☎", line): return "phone", "any"          # lines printed over one another
    if len(d) == 13 and (RES.search(line) or CORP.search(line)): return ("corp" if CORP.search(line) else "rrn"), hide
    if [len(x) for x in g] == [3, 2, 5] and not (BANK.search(line[-20:]) and not BIZ.search(line)): return "bizno", hide
    if len(d) == 10 and re.search(r"사\s*업\s*자", line): return "bizno", hide
    if [len(x) for x in g] == [2, 2, 6, 2] and DRIVE.search(near): return "driver", hide
    if re.fullmatch(r"[A-Z]\d{3}[A-Z0-9]\d{4}", t) and PASS.search(near): return "passport", hide
    if len(d) in (15, 16) and (len(g) == 4 and all(len(x) == 4 for x in g) or CARD.search(line)): return "card", hide
    if 10 <= len(d) <= 16 and BANK.search(line[-24:]) and not re.search(r"사업자|승인|접수|거래번호|법인", line[-16:]) and not re.search(r"[.,:/~]", t): return "account", hide
    return "none", "no"

if __name__ == "__main__":
    side = sys.argv[sys.argv.index("--side") + 1]
    path = f"{OUT}/marks-{side}.json"
    marks = json.load(open(path)) if os.path.exists(path) else {}
    rows = jsonl(f"{OUT}/read-{side}.jsonl")
    for r in rows:
        r["kind"], r["cover"] = label(r); r["by"] = "rule"
        key = f"{r['group']}|{r['text']}"
        if key in marks: r["kind"], r["cover"] = marks[key]; r["by"] = "read"
    save_jsonl(f"{OUT}/truth-{side}.jsonl", rows)
    c = collections.Counter((r["kind"], r["cover"]) for r in rows)
    print(side, {f"{k}/{v}": n for (k, v), n in sorted(c.items(), key=lambda x: -x[1])})
