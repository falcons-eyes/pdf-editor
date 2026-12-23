#!/usr/bin/env python3
"""The Mendeley test photos label_fix could not decide on, turned the way a person read them off a contact sheet
(3 whose label fits the sheet in no reading are left out: 126, 140, 144). usage: recover_test.py <datasets> <cache>"""
import os, re, sys, cv2, numpy as np
D, C = sys.argv[1:3]; TURNED = {122, 139, 143, 1090, 1101, 1104, 1107, 1108}; BAD = {126, 140, 144}
rd = lambda n: {l.split(",")[0]: l for l in open(f"{D}/mendeley-corners/{n}")}
a, b = rd("manifest.csv"), rd("manifest-fixed.csv"); out = []
for p in sorted(set(a) - set(b)):
    n = int(re.search(r"\((\d+)\)", p).group(1))
    if n // 40 % 10 not in (3, 7) or n in BAD: continue
    q = np.array(a[p].strip().split(",")[1:9], float).reshape(4, 2)
    if n in TURNED: q = np.stack([q[:, 1], cv2.imread(p, cv2.IMREAD_COLOR | cv2.IMREAD_IGNORE_ORIENTATION).shape[0] - q[:, 0]], 1)
    out.append(p + "," + ",".join(f"{v:.1f}" for v in q.ravel()) + "\n")
open(f"{C}/test-mendeley-hard.csv", "w").writelines(out); print(len(out))
