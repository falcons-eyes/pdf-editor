#!/usr/bin/env python3
"""Extract every Nth frame of SmartDoc15 ch1 videos as JPEG and write a manifest CSV:
path,tlx,tly,trx,try,brx,bry,blx,bly (corners clockwise from top-left).
usage: smartdoc_prep.py <videos_root> <gt_root> <out_dir> [step]"""
import os, sys, subprocess, xml.etree.ElementTree as ET, glob
vroot, groot, out = sys.argv[1:4]; step = int(sys.argv[4]) if len(sys.argv) > 4 else 10
os.makedirs(out, exist_ok=True); rows = []
for v in sorted(glob.glob(os.path.join(vroot, "*", "*.avi"))):
    bg = os.path.basename(os.path.dirname(v)); name = os.path.splitext(os.path.basename(v))[0]
    gt = os.path.join(groot, bg + "_gt", name + ".gt.xml")
    if not os.path.exists(gt): gt = os.path.join(groot, bg, name + ".gt.xml")
    if not os.path.exists(gt): print("no gt", v); continue
    frames = {}
    for f in ET.parse(gt).getroot().iter("frame"):
        if f.get("rejected") == "true": continue
        p = {q.get("name"): (float(q.get("x")), float(q.get("y"))) for q in f.iter("point")}
        frames[int(f.get("index"))] = [p["tl"], p["tr"], p["br"], p["bl"]]
    d = os.path.join(out, bg, name); os.makedirs(d, exist_ok=True)
    # select frames 1, 1+step, ... (ffmpeg n is 0-based)
    subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", v, "-vf", f"select=not(mod(n\\,{step}))", "-fps_mode", "vfr", "-q:v", "2", os.path.join(d, "f%05d.jpg")], check=True)
    for i, fp in enumerate(sorted(glob.glob(os.path.join(d, "f*.jpg")))):
        idx = i * step + 1
        if idx in frames:
            q = frames[idx]; rows.append(",".join([fp] + [f"{c:.2f}" for pt in q for c in pt]))
with open(os.path.join(out, "manifest.csv"), "w") as fh: fh.write("\n".join(rows) + "\n")
print(len(rows), "frames")
