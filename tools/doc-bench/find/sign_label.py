"""Hand marks → places in page points.   python -I sign_label.py --side dev|held [--show]
marks-<side>.txt: "page: places"; a place is numbered words joined by + (sign_sheets.py) or @x,y,x2,y2 in fractions of the
page; s = already signed or stamped, ? = may or may not be asked for (never a miss, never false).
→ sign/<side>/truth.json. --show draws the placed boxes given by fraction, for a check by eye."""
import sys, re, math
sys.path.insert(0, __file__.rsplit("/", 1)[0])
from common import *
side = sys.argv[sys.argv.index("--side") + 1]; D = f"{OUT}/sign/{side}"
def load():
    tags = json.load(open(f"{D}/tags.json")); out = {}
    for l in open(f"{OUT}/sign/marks-{side}.txt"):
        if l.startswith("#") or not l.strip(): continue
        k, rest = l.split(":", 1); z = json.load(open(f"{D}/{k}.json")); P = []
        assert k not in out, k
        for m in rest.split():
            maybe, signed = m.endswith("?"), m.rstrip("?").endswith("s"); m = m.rstrip("?s")
            if m[0] == "@": x = [float(v) for v in m[1:].split(",")]; b = [x[0] * z["w"], x[1] * z["h"], x[2] * z["w"], x[3] * z["h"]]; how = "eye"
            else:
                T = [tags[k][int(n)] for n in m.split("+")]; b = [min(t[0] for t in T), min(t[1] for t in T), max(t[2] for t in T), max(t[3] for t in T)]; how = "word"
            P.append({"box": [round(v, 1) for v in b], "signed": signed, "maybe": maybe, "how": how})
        out[k] = P
    return out
if __name__ == "__main__":
    T = load(); rows = json.load(open(f"{OUT}/sign-pages-{side}.json"))
    json.dump([{**r, "k": k, "places": T.get(str(k), [])} for k, r in enumerate(rows)], open(f"{D}/truth.json", "w"))
    A = [p for v in T.values() for p in v]; Y = [p for p in A if not p["maybe"]]
    print(side, "pages", len(rows), "with places", len({k for k, v in T.items() if any(not p["maybe"] for p in v)}), "places", len(Y), "signed", sum(p["signed"] for p in Y), "maybe", len(A) - len(Y))
    if "--show" in sys.argv:
        from PIL import Image, ImageDraw
        C = []
        for k, v in T.items():
            z = json.load(open(f"{D}/{k}.json")); im = Image.open(f"{D}/{k}.png").convert("RGB"); s = im.width / z["w"]; d = ImageDraw.Draw(im)
            for p in v: d.rectangle([c * s for c in p["box"]], outline="orange" if p["maybe"] else "red" if p["signed"] else "blue", width=3)
            if any(p["how"] == "eye" for p in v):
                y0 = max(0, min(p["box"][1] for p in v) * s - 40); y1 = min(im.height, max(p["box"][3] for p in v) * s + 40)
                c = im.crop((0, int(y0), im.width, int(y1))); c.thumbnail((520, 330)); ImageDraw.Draw(c).text((4, 4), "#" + k, fill="magenta"); C.append(c)
        for j in range(0, len(C), 15):
            s = Image.new("RGB", (1600, 1700), "white")
            for i, c in enumerate(C[j:j + 15]): s.paste(c, (i % 3 * 533, i // 3 * 340))
            s.save(f"{D}/check-{j // 15}.png")
