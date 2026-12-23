"""The synthetic scan of every sampled page: a fixed-seed imitation, not a real scanner.

  python -I tools/doc-bench/ocr/scan.py [--jobs 6]     clean/*.png -> scan/*.jpg, with the turn back in scan/<page>.json

150 to 200 dpi, a skew up to 1.2 degrees, slight blur, grey paper and weaker ink, noise, JPEG 55 to 80; then drawn at
300 dpi again, as the app draws a scanned page before reading it.
"""
import hashlib, json, os, sys
from multiprocessing import Pool
import cv2, numpy as np
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from common import OUT
cv2.setNumThreads(1)

def one(p):
    i = p["id"]; g = np.random.default_rng(int(hashlib.sha256(("scan" + i).encode()).hexdigest()[:12], 16))
    img = cv2.imread(f"{OUT}/clean/{i}.png"); h, w = img.shape[:2]; s = json.load(open(f"{OUT}/clean/{i}.json"))["s"] * 72
    k = g.uniform(150, 200) / s
    M = cv2.getRotationMatrix2D((w / 2, h / 2), g.uniform(-1.2, 1.2), 1)
    a = cv2.warpAffine(img, M, (w, h), flags=cv2.INTER_LINEAR, borderValue=(255, 255, 255))
    a = cv2.resize(a, (round(w * k), round(h * k)), interpolation=cv2.INTER_AREA).astype(np.float32)
    a = cv2.GaussianBlur(a, (0, 0), g.uniform(0.4, 0.8)); black, white = g.uniform(20, 55), g.uniform(232, 250)
    a = black + a * (white - black) / 255
    n = g.normal(0, g.uniform(3, 7), a.shape[:2]).astype(np.float32); a += n[..., None]
    j = cv2.imencode(".jpg", np.clip(a, 0, 255).astype(np.uint8), [cv2.IMWRITE_JPEG_QUALITY, int(g.integers(55, 81))])[1]
    b = cv2.resize(cv2.imdecode(j, 1), (w, h), interpolation=cv2.INTER_LINEAR)
    cv2.imwrite(f"{OUT}/scan/{i}.jpg", b, [cv2.IMWRITE_JPEG_QUALITY, 95])
    json.dump(cv2.invertAffineTransform(M).tolist(), open(f"{OUT}/scan/{i}.json", "w"))

if __name__ == "__main__":
    os.makedirs(f"{OUT}/scan", exist_ok=True); S = json.load(open(f"{OUT}/sample.json"))
    with Pool(int(sys.argv[sys.argv.index("--jobs") + 1]) if "--jobs" in sys.argv else 6) as p: p.map(one, S, chunksize=4)
    print("scans", len(S))
