"""paper-net: a 256x256 photo (RGB 0..1, stretched to square) in, two 128x128 logit maps out: the sheet's area and
its corners. Trained from scratch, no pretrained weights. Only ops tract runs."""
import torch, torch.nn as nn, torch.nn.functional as F

def cbr(i, o, k=3, s=1, g=1): return nn.Sequential(nn.Conv2d(i, o, k, s, k // 2, groups=g, bias=False), nn.BatchNorm2d(o), nn.ReLU(inplace=True))
class IR(nn.Module):
    def __init__(s, i, o, st=1, e=3, k=3):
        super().__init__(); h = i * e; s.res = st == 1 and i == o
        s.f = nn.Sequential(cbr(i, h, 1), cbr(h, h, k, st, h), nn.Conv2d(h, o, 1, bias=False), nn.BatchNorm2d(o))
    def forward(s, x): return x + s.f(x) if s.res else s.f(x)
class Up(nn.Module):
    def __init__(s, i, sk, o):
        super().__init__(); s.a = cbr(i, o, 1); s.b = cbr(sk, o, 1); s.c = nn.Sequential(cbr(o, o, 5, 1, o), cbr(o, o, 1))
    def forward(s, x, y): return s.c(F.interpolate(s.a(x), scale_factor=2.0, mode="nearest") + s.b(y))
class PaperNet(nn.Module):
    def __init__(s, c=(16, 24, 40, 80, 128)):
        super().__init__(); a, b, d, e, f = c
        s.s1 = nn.Sequential(cbr(3, a, 3, 2), IR(a, a, 1, 1))
        s.s2 = nn.Sequential(IR(a, b, 2), IR(b, b))
        s.s3 = nn.Sequential(IR(b, d, 2, 3, 5), IR(d, d), IR(d, d))
        s.s4 = nn.Sequential(IR(d, e, 2), IR(e, e, 1, 3, 5), IR(e, e), IR(e, e, 1, 3, 5))
        s.s5 = nn.Sequential(IR(e, f, 2, 3, 5), IR(f, f, 1, 3, 5), IR(f, f, 1, 3, 5))
        s.ctx = cbr(f, f, 1)
        s.u4, s.u3, s.u2, s.u1 = Up(f, e, 64), Up(64, d, 48), Up(48, b, 32), Up(32, a, 24)
        s.out = nn.Conv2d(24, 2, 1)
    def forward(s, x):
        a = s.s1(x * 2 - 1); b = s.s2(a); d = s.s3(b); e = s.s4(d); f = s.s5(e)
        f = f + s.ctx(f.mean((2, 3), keepdim=True))
        return s.out(s.u1(s.u2(s.u3(s.u4(f, e), d), b), a))
