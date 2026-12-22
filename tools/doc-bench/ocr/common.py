"""Shared by the OCR bench: paths, the characters that count as the same, the truth of a page."""
import json, os, re, unicodedata as U
import numpy as np

DATA = os.environ.get("DOC_BENCH_DATA", os.path.expanduser("~/datasets/docs-private"))
OUT = f"{DATA}/out/ocr"
REPO = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "../../.."))
RESULTS = os.environ.get("DOC_BENCH_RESULTS") or f"{REPO}/tools/doc-bench/results"

# characters that look the same in print count as the same (dashes, quotes, middle dots, full-width forms, ㈜ and (주));
# ㎡, ① and hanja are kept as they are: reading them as something else is an error
SAME = {}
for to, chars in {"·": "\u00b7\u318d\u2022\u30fb\uff65\u2027\u2219\u22c5\u119e\u0387\u2024\uf0b7\u25aa\u0178", "-": "\u2010\u2011\u2012\u2013\u2014\u2015\u2212\u2500\u30fc\u3161\uff0d\u00ad",
                  "'": "\u2018\u2019\u201a\u201b\u2032\u00b4`", '"': "\u201c\u201d\u201e\u201f\u2033", "~": "\u223c\u301c\uff5e\u02dc", ":": "\u2236\ufe55", "...": "\u2026\u22ef",
                  "○": "\u25cb\u25ef\u3007\u26aa\u25e6\u274d\u2218", "|": "\u2502\u2503\uff5c", "=": "\u2550\uff1d", "●": "\u25cf\u26ab", "□": "\u25a1\u2610\u2b1c\uf06f", "■": "\u25a0", "<": "\u3008\u2329", ">": "\u3009\u232a", "/": "\u2215\u2044", "(주)": "\u321c", "Δ": "\u2206", "μ": "\u00b5"}.items():
    for c in chars: SAME[c] = to
def fold(c):
    """One character to the string it is scored as ('' when it draws nothing)."""
    if c in SAME: return SAME[c]
    o = ord(c)
    if 0xFF01 <= o <= 0xFFEE or 0xFB00 <= o <= 0xFB06 or 0x2160 <= o <= 0x217F or 0xF900 <= o <= 0xFAFF:
        return "".join(SAME.get(x, x) for x in U.normalize("NFKC", c))
    if c.isspace() or U.category(c) == "Zs": return " "
    if U.category(c) in ("Cf", "Cc", "Mn", "Co"): return ""  # private use: nobody can say what it should read as
    return c

# rulers and leaders (____, ....., -----) are not text: three or more in a row are left out on both sides
FILL = re.compile(r"[._\-·=~*]{3,}")

def script(c):
    o = ord(c)
    if "0" <= c <= "9": return "digit"
    if 0xAC00 <= o < 0xD7B0 or 0x3131 <= o < 0x3190 or 0x1100 <= o < 0x1200: return "hangul"
    if 0x4E00 <= o < 0xA000 or 0x3400 <= o < 0x4DC0: return "hanja"
    if c.isalpha() and o < 0x250: return "latin"
    if c in ".,:;'\"-~·/()[]%&*+=<>!?@#$^_|\\{}": return "punctuation"
    return "symbol"

HEIGHTS = [(25, "under 6 pt"), (33.4, "6 to 8 pt"), (41.7, "8 to 10 pt"), (50, "10 to 12 pt"), (75, "12 to 18 pt"), (1e9, "over 18 pt")]
def bucket(h): return next(n for m, n in HEIGHTS if h < m)

def load_truth(pid): return json.load(open(f"{OUT}/truth/{pid}.json"))
def sample(side, quick=False):
    s = [p for p in json.load(open(f"{OUT}/sample.json")) if p["side"] == side]
    return s[::6] if quick else s
