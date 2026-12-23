#!/usr/bin/env python3
"""Manifest for the Mendeley document-corner dataset: path,x0,y0,...,x3,y3 with corners in convex order."""
import csv, glob, math, os, sys
root, out = sys.argv[1], sys.argv[2]
rows = []
for c in sorted(glob.glob(os.path.join(root, "*.csv"))):
    j = c[:-4] + ".jpg"
    if not os.path.exists(j): continue
    with open(c, newline="") as fh:
        r = next(csv.reader(fh))
    try: v = [float(x) for x in r[:8]]
    except ValueError: continue
    pts = [(v[i], v[i + 1]) for i in range(0, 8, 2)]
    cx, cy = sum(p[0] for p in pts) / 4, sum(p[1] for p in pts) / 4
    pts.sort(key=lambda p: math.atan2(p[1] - cy, p[0] - cx))
    rows.append(",".join([j] + [f"{x:.1f},{y:.1f}" for x, y in pts]))
open(out, "w").write("\n".join(rows) + "\n"); print(len(rows), "photos")
