#!/usr/bin/env python3
"""usage: export.py <weights.pt> <paper.onnx>. Input "x" [1,3,256,256] RGB 0..1; output [1,2,128,128] 0..1: area, corners."""
import sys, numpy as np, onnx, onnxruntime, torch
from net import PaperNet
class Out(torch.nn.Module):
    def __init__(s, n): super().__init__(); s.n = n
    def forward(s, x): return torch.sigmoid(s.n(x))
n = PaperNet(); n.load_state_dict(torch.load(sys.argv[1], map_location="cpu")); m = Out(n).eval(); x = torch.rand(1, 3, 256, 256)
torch.onnx.export(m, x, sys.argv[2], input_names=["x"], output_names=["y"], opset_version=17, do_constant_folding=True, dynamo=False)
g = onnx.load(sys.argv[2]); g.doc_string = ""
for v in g.graph.node: v.doc_string = ""
onnx.checker.check_model(g); onnx.save(g, sys.argv[2])
d = np.abs(onnxruntime.InferenceSession(sys.argv[2]).run(None, {"x": x.numpy()})[0] - m(x).detach().numpy()).max()
print("ops", sorted({v.op_type for v in g.graph.node}), "difference from torch", d); assert d < 1e-4
