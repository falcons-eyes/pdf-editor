#!/usr/bin/env python3
"""Split the labelled photos and cache them small for training.

usage: prep.py <datasets dir> <cache dir>

Splits (no photo, and as far as the datasets tell no document, is in two of them):
- SmartDoc 2015 ch.1: train = backgrounds 01, 02, 04 with documents 001-003 of each kind; val = background 04 with
  documents 004-005; test = backgrounds 03, 05 with documents 004-005. The rest is unused.
- Mendeley corner photos: by blocks of 40 consecutive numbers (neighbouring numbers are often the same sheet),
  7 of 10 blocks train, 1 val, 2 test. Byte-identical photos stay together.
Writes <cache>/{train,val}.npz (384x384 RGB, corners 0..1), <cache>/bg.npy (scenes without the sheet, train only),
<cache>/doc.npy (sheets cut out flat, train only) and <cache>/{val,test}-{smartdoc,mendeley}.csv manifests."""
import collections, hashlib, os, re, sys
from multiprocessing import Pool
import cv2, numpy as np
D, OUT = sys.argv[1], sys.argv[2]
N = 384
cv2.setNumThreads(1)

def rows(p):
    for l in open(p):
        f = l.rstrip("\n").split(",")
        yield f[0], np.array(list(map(float, f[-8:])), np.float32).reshape(4, 2), l
def md5(p): return hashlib.md5(open(p, "rb").read()).hexdigest()

def load(a):
    p, q = a
    im = cv2.imread(p, cv2.IMREAD_COLOR | cv2.IMREAD_IGNORE_ORIENTATION)[:, :, ::-1]
    h, w = im.shape[:2]
    small = cv2.resize(im, (N, N), interpolation=cv2.INTER_AREA)
    flat = cv2.warpPerspective(cv2.resize(im, (1024, 1024), interpolation=cv2.INTER_AREA),
        cv2.getPerspectiveTransform((q / [w, h] * 1024).astype(np.float32), np.float32([[0, 0], [256, 0], [256, 256], [0, 256]])), (256, 256))
    m = 0.03 * max(w, h)
    x0, y0, x1, y1 = q[:, 0].min() - m, q[:, 1].min() - m, q[:, 0].max() + m, q[:, 1].max() + m
    bg = []
    for a0, b0, a1, b1 in ((0, 0, x0, h), (x1, 0, w, h), (0, 0, w, y0), (0, y1, w, h)):
        if a1 - a0 > 0.22 * w and b1 - b0 > 0.22 * h:
            bg.append(cv2.resize(im[int(b0):int(b1), int(a0):int(a1)], (256, 256), interpolation=cv2.INTER_AREA))
    return small, q / [w, h], flat, bg

if __name__ == "__main__":
    os.makedirs(OUT, exist_ok=True)
    split = collections.defaultdict(list)
    for p, q, l in rows(f"{D}/smartdoc15/test-frames/manifest.csv"):
        bg, doc = p.split("/")[-3][-2:], int(p.split("/")[-2][-3:])
        k = "train" if bg in ("01", "02", "04") and doc <= 3 else "val" if bg == "04" and doc > 3 else "test" if bg in ("03", "05") and doc > 3 else None
        if k: split[k, "smartdoc"].append((p, q, l))
    men = list(rows(f"{D}/mendeley-corners/manifest-fixed.csv"))
    with Pool() as pool: hs = pool.map(md5, [m[0] for m in men])
    home = {}
    for (p, q, l), h in sorted(zip(men, hs), key=lambda t: int(re.search(r"\((\d+)\)", t[0][0]).group(1))):
        b = int(re.search(r"\((\d+)\)", os.path.basename(p)).group(1)) // 40 % 10
        k = home.setdefault(h, "test" if b in (3, 7) else "val" if b == 5 else "train")
        split[k, "mendeley"].append((p, q, l))
    print("mendeley: byte-identical extras", len(hs) - len(set(hs)))
    for (k, s), v in sorted(split.items()):
        print(k, s, len(v))
        if k != "train": open(f"{OUT}/{k}-{s}.csv", "w").writelines(l for _, _, l in v)
    for k in ("train", "val"):
        items = split[k, "smartdoc"] + split[k, "mendeley"]
        with Pool() as pool: r = pool.map(load, [(p, q) for p, q, _ in items], chunksize=8)
        np.savez(f"{OUT}/{k}.npz", x=np.stack([a[0] for a in r]), q=np.stack([a[1] for a in r]).astype(np.float32),
                 src=np.array([0] * len(split[k, "smartdoc"]) + [1] * len(split[k, "mendeley"])))
        if k == "train":
            np.save(f"{OUT}/doc.npy", np.stack([a[2] for a in r]))
            b = [x for a in r for x in a[3]]; np.save(f"{OUT}/bg.npy", np.stack(b)); print("scenes", len(b))
