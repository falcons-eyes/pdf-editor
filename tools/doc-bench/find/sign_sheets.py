"""Contact sheets for labelling signing places by eye: six pages a sheet, loosely matched words numbered in red, edges
ruled every tenth.   python -I sign_sheets.py --side dev|held   → $DATA/out/find/sign/<side>/sheet-*.png, tags.json
The numbers are only handles for naming a position; a place with no word beside it is given by its tenths."""
import sys, re
sys.path.insert(0, __file__.rsplit("/", 1)[0])
from common import *
from PIL import Image, ImageDraw, ImageFont
side = sys.argv[sys.argv.index("--side") + 1]; dir_ = f"{OUT}/sign/{side}"
TAG = re.compile(r"[(（\[]\s*(?:서\s*명|인|날\s*인|印|직\s*인|도\s*장|서명\s*[/또는, ·]*\s*(?:인|날인)|인\s*또는\s*서명|sign\w*|seal)\s*[)）\]]|㊞|印|(?<![가-힣])인(?![가-힣])|서\s*명\s*란?|날\s*인|직\s*인|signature|signed|\bby\s*:|성\s*명|(?<![가-힣])이\s*름|대\s*표\s*이\s*사|대\s*표\s*자?(?![가-힣])|신\s*청\s*인|위\s*임\s*인|동\s*의\s*인|_{5,}", re.I)
def scan_lines(doc, k, w, h):
    v = json.load(open(f"{OUT}/ocr/vision/{doc}-{k}.json")); s = min(300 / 72, 4096 / max(w, h)); L, cur = [], []
    for c, q in zip(v["text"], v["boxes"]):
        if c in "\n\t": L.append(cur); cur = []; continue
        cur.append((c, (min(q[0::2]) / s, min(q[1::2]) / s, max(q[0::2]) / s, max(q[1::2]) / s) if q else None))
    return [{"chars": x, "text": "".join(c for c, _ in x)} for x in L + [cur] if x]
def main():
    rows = json.load(open(f"{OUT}/sign-pages-{side}.json")); tags = {}; font = ImageFont.truetype("/System/Library/Fonts/Helvetica.ttc", 15); big = ImageFont.truetype("/System/Library/Fonts/Helvetica.ttc", 24)
    cache = {}; thumbs = []
    for k, r in enumerate(rows):
        if not os.path.exists(f"{dir_}/{k}.png"): continue
        size = json.load(open(f"{dir_}/{k}.json")); w, h = size["w"], size["h"]; im = Image.open(f"{dir_}/{k}.png").convert("RGB")
        if r["doc"] not in cache: cache = {r["doc"]: index(r["doc"])}
        P = cache[r["doc"]]["pages"][r["page"]]; out = []
        try: L = scan_lines(r["doc"], r["page"], w, h) if r["blank"] else lines_of(P)
        except FileNotFoundError: L = []
        for l in L:
            for m in TAG.finditer(l["text"]):
                a = l["text"].rfind("\t", 0, m.start()) + 1; z = l["text"].find("\t", m.end()); cell = l["text"][a:z if z >= 0 else None]
                if len(re.sub(r"\s", "", cell)) > 38: continue
                q = [b for _, b in l["chars"][m.start():m.end()] if b]
                if q: out.append([round(v, 1) for v in (min(b[0] for b in q), min(b[1] for b in q), max(b[2] for b in q), max(b[3] for b in q))] + [m.group()])
        out.sort(key=lambda t: (round(t[1] / 6), t[0])); out = out[:60]; tags[k] = out
        im.thumbnail((740, 1040)); s = im.width / w; page = Image.new("RGB", (760, 1062), "white"); page.paste(im, (18, 18)); d = ImageDraw.Draw(page)
        for t in range(11):
            x, y = 18 + im.width * t / 10, 18 + im.height * t / 10
            d.line([(x, 8), (x, 18)], fill="blue"); d.line([(8, y), (18, y)], fill="blue")
        d.rectangle([18, 18, 18 + im.width, 18 + im.height], outline="gray")
        for n, t in enumerate(out):
            x, y = 18 + t[0] * s, 18 + t[1] * s; d.rectangle([x, y, 18 + t[2] * s, 18 + t[3] * s], outline="red"); lab = str(n); d.text((x - 8 * len(lab) - 1, y - 6), lab, fill="red", font=font)
        d.text((22, 20), f"#{k}", fill="blue", font=big); thumbs.append((k, bool(out), page))
    json.dump(tags, open(f"{dir_}/tags.json", "w"), ensure_ascii=False)
    thumbs.sort(key=lambda t: not t[1]); n = sum(t[1] for t in thumbs); sheets = [thumbs[i:i + 6] for i in range(0, n, 6)]; plain = thumbs[n:]
    for j, g in enumerate(sheets):
        s = Image.new("RGB", (2280, 2124), "white")
        for i, (_, _, p) in enumerate(g): s.paste(p, (i % 3 * 760, i // 3 * 1062))
        s.resize((1656, 1542)).save(f"{dir_}/sheet-{j:02d}.png")
    for j in range(0, len(plain), 24):
        s = Image.new("RGB", (8 * 380, 3 * 531), "white")
        for i, (_, _, p) in enumerate(plain[j:j + 24]): s.paste(p.resize((380, 531)), (i % 8 * 380, i // 8 * 531))
        s.resize((1824, 956)).save(f"{dir_}/plain-{j // 24:02d}.png")
    print(side, "pages", len(thumbs), "with words", n, "sheets", len(sheets), "tags", sum(map(len, tags.values())))
if __name__ == "__main__": main()
