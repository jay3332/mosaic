"""When NVIDIA's compiler for OpenGL (580.159.04) forgets a change of a list: forgotten.py
`xs[p] = b; t = xs; xs[q] = 77; xs[8] = t[r]`, with other forms of the positions, sizes and copies. The right results come from Python."""
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../nvidia-negations"))
from gl import *
HEAD = """#version 310 es
precision highp float; precision highp int;
layout(local_size_x=64) in;
layout(std430,binding=0) readonly buffer A { uint v[]; };
layout(std430,binding=1) buffer B { uint o[]; };
struct L { int at[N]; };
uint stop;
int checked(int i, int n, uint site) { if ((i < 0) || (i >= n)) { if (stop == 0u) { stop = site; } return 0; } return i; }
int least(int i, int n) { return int(min(uint(i), uint(n - 1))); }
void main() {
  stop = 0u;
  uint i = gl_GlobalInvocationID.x;
  int a = int(v[2u * i]); int b = int(v[2u * i + 1u]); int c = (b + (a >> 4));
  L xs; for (int k = 0; k < N; k++) { xs.at[k] = k * 3 + (a & 15); }
  BODY
  uint h = 0u; for (int k = 0; k < N; k++) { h = h * 31u + uint(xs.at[k]); }
  o[i] = h + stop;
}
"""


def truth(n, a, b, last, second=True):
    xs = [k * 3 + (a & 15) for k in range(n)]
    xs[a & 3] = b
    t = xs[:]
    xs[b & 3] = 77
    xs[last] = t[(b + (a >> 4)) & 3]
    h = 0
    for x in xs: h = (h * 31 + x) & 0xFFFFFFFF
    return h


def run(name, n, body, last):
    rows = [((i * 37) & 2047, (i * 7 + i // 16) & 255) for i in range(256)]
    words = [w for row in rows for w in row]
    out = compute(HEAD.replace("N]", f"{n}]").replace("< N", f"< {n}").replace("BODY", body), words, len(rows), len(rows) // 64)
    wrong = sum(out[i] != truth(n, *row, last) for i, row in enumerate(rows))
    print(f"  {name:50} {wrong:3} of 256 wrong", flush=True)


print(context("es"))
P = lambda way: [way.replace("I", x) for x in ("a", "b", "c")]
body = lambda p, last=8: f"xs.at[{p[0]}] = b; L t = xs; xs.at[{p[1]}] = 77; xs.at[{last}] = t.at[{p[2]}];"
run("I & 3", 9, body(P("(I & 3)")), 8)
run("checked(I & 3)", 9, body(P("checked(I & 3, 9, 8u)")), 8)
run("checked, then in a variable", 9, "int p = checked(a & 3, 9, 8u); xs.at[p] = b; L t = xs; int q = checked(b & 3, 9, 16u); xs.at[q] = 77; int r = checked(c & 3, 9, 24u); xs.at[8] = t.at[r];", 8)
run("least(I & 3)", 9, body(P("least(I & 3, 9)")), 8)
run("I % 4 of uint", 9, body(P("int(uint(I) % 4u)")), 8)
run("first checked, second known range", 9, body(["checked(a & 3, 9, 8u)", "(b & 3)", "(c & 3)"]), 8)
run("first known range, second checked", 9, body(["(a & 3)", "checked(b & 3, 9, 8u)", "(c & 3)"]), 8)
run("third checked", 9, body(["(a & 3)", "(b & 3)", "checked(c & 3, 9, 8u)"]), 8)
run("first and third checked", 9, body(["checked(a & 3, 9, 8u)", "(b & 3)", "checked(c & 3, 9, 8u)"]), 8)
run("from a loop: for k { if (k == I) }", 9, "for (int k = 0; k < 4; k++) { if (k == (a & 3)) { xs.at[k] = b; } } L t = xs; for (int k = 0; k < 4; k++) { if (k == (b & 3)) { xs.at[k] = 77; } } xs.at[8] = t.at[c & 3];", 8)
for n in (4, 5, 6, 8, 16, 32):
    run(f"I & 3, a list of {n}", n, body(P("(I & 3)"), n - 1), n - 1)
run("copy after the changes only", 9, "L u = xs; u.at[a & 3] = b; L t = u; u.at[b & 3] = 77; u.at[8] = t.at[c & 3]; xs = u;", 8)
run("read in between", 9, "xs.at[a & 3] = b; L t = xs; int r = t.at[c & 3]; xs.at[b & 3] = 77; xs.at[8] = r;", 8)
run("copied item by item, written out", 9, "xs.at[a & 3] = b; L t; " + "".join(f"t.at[{k}] = xs.at[{k}];" for k in range(9)) + " xs.at[b & 3] = 77; xs.at[8] = t.at[c & 3];", 8)
