"""Copies of lists whose original changes while the copy is read, in OpenGL, written in four ways: copies.py [--all]
- plain: `t = x`.
- spare: each list has one more item than anything reads.
- differs: the same, and each copy gets something else in that item. This is what `mosaic_shader` writes for Mesa 23.1.0 to 26.1.4.
- choice: `t = (odd ? x : x)`, by something that no compiler can know.
It counts the wrong ones among 256 runs. The right results come from Python, so no driver is the judge. Without `--all`, it leaves out what is right
in every way. Another driver is chosen from outside, for instance with LIBGL_DRIVERS_PATH. MESA_SHADER_CACHE_DISABLE=true makes Mesa compile again."""
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../nvidia-negations"))
from gl import *


def i32(x):
    return (x + 2**31) % 2**32 - 2**31


HEAD = """#version 310 es
#define WAY %d
precision highp float; precision highp int;
layout(local_size_x=64) in;
layout(std430,binding=0) readonly buffer A { uint v[]; };
layout(std430,binding=1) buffer B { uint o[]; };
#if WAY == 1 || WAY == 2
#define MORE 1
#else
#define MORE 0
#endif
struct L { int at[9 + MORE]; };
struct R { int at[3 + MORE]; };
struct M { R at[3 + MORE]; };
struct P { int a; ivec3 b; };
struct Ps { P at[4 + MORE]; };
struct Vs { ivec4 at[4 + MORE]; };
struct S { int n; L l; };
#define ODD ((gl_GlobalInvocationID.x & 1u) == 0u)
#if WAY == 2
L apart(L x) { x.at[9] = x.at[0]; return x; }
R apart(R x) { x.at[3] = x.at[0]; return x; }
M apart(M x) { for (int i = 0; i < 3; i++) { x.at[i] = apart(x.at[i]); } x.at[3] = x.at[0]; return x; }
S apart(S x) { x.l = apart(x.l); return x; }
#elif WAY == 3
#define apart(x) (ODD ? x : x)
#else
#define apart(x) x
#endif
#define SET(d, t, x) d t = apart(x);
#define ITEM(d, t, x) d t = x;
L same(L x_in) { L x = x_in; return apart(x); }
S hold(L x_in, int n) { L x = x_in; S r; r.n = n; r.l = apart(x); return r; }
S held(S x_in) { S x = x_in; return apart(x); }
M sameM(M x_in) { M x = x_in; return apart(x); }
L swapped(L x_in, int i, int j) { L x = x_in; int t = x.at[i]; x.at[i] = x.at[j]; x.at[j] = t; return apart(x); }
L next(L x_in, int n) { L x = x_in; for (int k = 0; k < 9; k++) { x.at[k] = (x_in.at[(k + 8) % 9] + x_in.at[(k + 1) % 9] + n) & 4095; } return apart(x); }
"""
MAIN = """
void main() {
  uint i = gl_GlobalInvocationID.x;
  int a = int(v[2u * i]); int b = int(v[2u * i + 1u]);
  L xs;
  xs.at[0] = a & 1023; xs.at[1] = 2; xs.at[2] = 5; xs.at[3] = a & 7; xs.at[4] = 4; xs.at[5] = 1; xs.at[6] = b & 15; xs.at[7] = 3; xs.at[8] = 6;
  BODY
  int all_ = 0;
  for (int k = 0; k < 9; k++) { all_ = all_ * 31 + xs.at[k]; }
  o[i] = uint(all_);
}
"""


def once(xs, a, b):
    t = xs[:]
    for k in range(9): xs[1] = i32(xs[1] + t[k])
def times(n, f):
    def g(xs, a, b):
        for r in range(n if n is not None else b & 3): f(xs, a, b)
    return g
def matrix(xs, a, b):
    t = xs[:]
    for x in range(3):
        for y in range(3):
            s = 0
            for k in range(3): s = i32(s + i32(t[x * 3 + k] * t[k * 3 + y]))
            xs[x * 3 + y] = s & 1023
def near(xs, a, b):
    t = xs[:]
    for k in range(9): xs[k] = i32(t[(k + 8) % 9] + t[(k + 1) % 9])
def near_known(xs, a, b):
    t = xs[:]
    for k in range(1, 8): xs[k] = i32(t[k - 1] + t[k + 1])
def turned(xs, a, b):
    t = xs[:]
    for k in range(9): xs[k] = t[8 - k]
def swap(xs, a, b):
    t = xs[:]
    xs[0], xs[1] = t[1], t[0]
def kept(xs, a, b):
    for n in range(b & 3):
        t = xs[:]
        for k in range(9): xs[k] = i32(xs[k] + n)
        if xs[1] & 1 == 0: xs[:] = t
def changed(xs, a, b):
    xs[a & 7] = b
    t = xs[:]
    xs[b & 7] = 77
    xs[8] = t[(b + (a >> 4)) & 7]
def changed_loop(xs, a, b):
    xs[a & 7] = b
    once(xs, a, b)
def one_of_two(xs, a, b):
    xs[a & 7] = b
    t = xs[:] if a & 8 == 0 else [1, 2, 3, 4, 5, 6, 7, 8, 9]
    xs[b & 7] = 77
    xs[8] = t[(b + (a >> 4)) & 7]
def struct(xs, a, b):
    changed(xs, a, b)
    xs[8] = i32(xs[8] + 3)
def item(xs, a, b):
    for n in range(b & 3):
        t = xs[2]
        for k in range(9): xs[k] = i32(xs[k] + t)
def last_round(xs, a, b):
    keep = [0] * 9
    for n in range(3):
        row = [i32(x + n) for x in xs]
        if n == (a & 1): keep = row
        xs[(b + n) & 7] = n
    xs[8] = keep[(b >> 2) & 7]
def swap_items(xs, a, b):
    i, j = a & 7, b & 7
    xs[i], xs[j] = xs[j], xs[i]
def sort(xs, a, b):
    xs.sort()
def shift(xs, a, b):
    last = xs[a & 7]
    for k in range(9): last, xs[k] = xs[k], last
def rows(xs, a, b):
    i, j = a % 3, b % 3
    r, s = xs[i * 3:i * 3 + 3], xs[j * 3:j * 3 + 3]
    xs[i * 3:i * 3 + 3] = s
    xs[j * 3:j * 3 + 3] = r
def eliminate(xs, a, b):
    for i in range(3):
        r = xs[i * 3:i * 3 + 3]
        for j in range(3):
            for k in range(3): xs[j * 3 + k] = i32(xs[j * 3 + k] * 3 - r[k])
def pairs(xs, a, b):
    ps = [xs[0:2], xs[2:4], xs[4:6], xs[6:8]]
    i, j = a & 3, b & 3
    ps[i], ps[j] = ps[j], ps[i]
    xs[0:8] = [x for p in ps for x in p]
def known(xs, a, b):
    t = xs[:]
    xs[0] = 77
    xs[8] = i32(t[b & 7] + xs[(a >> 4) & 7])
def nested(xs, a, b):
    m = [xs[0:3], xs[3:6], xs[6:9]]
    t = [r[:] for r in m]
    m[a % 3][b % 3] = 77
    xs[:] = m[0] + m[1] + m[2]
    xs[8] = i32(t[(b >> 3) % 3][(a >> 3) % 3] + t[1][b % 3])
def nested_known(xs, a, b):
    m = [xs[0:3], xs[3:6], xs[6:9]]
    t = [r[:] for r in m]
    m[1][2] = 77
    xs[:] = m[0] + m[1] + m[2]
    xs[8] = i32(t[(b >> 3) % 3][(a >> 3) % 3] + t[1][b % 3])
def steps(xs, a, b):
    for n in range(3):
        old = xs[:]
        xs[:] = [(old[(k + 8) % 9] + old[(k + 1) % 9] + n) & 4095 for k in range(9)]
        xs[n] = i32(old[(b + n) & 7] + xs[(a + n) & 7])


TO_M = "M m; for (int k = 0; k < 9; k++) { m.at[k / 3].at[k % 3] = xs.at[k]; }"
FROM_M = "for (int k = 0; k < 9; k++) { xs.at[k] = m.at[k / 3].at[k % 3]; }"
TO_P = "Ps p; for (int k = 0; k < 4; k++) { p.at[k] = P(xs.at[2 * k], ivec3(xs.at[2 * k + 1], 0, 1)); }"
FROM_P = "for (int k = 0; k < 4; k++) { xs.at[2 * k] = p.at[k].a; xs.at[2 * k + 1] = p.at[k].b.x; }"
TO_V = "Vs p; for (int k = 0; k < 4; k++) { p.at[k] = ivec4(xs.at[2 * k], xs.at[2 * k + 1], 0, 1); }"
FROM_V = "for (int k = 0; k < 4; k++) { xs.at[2 * k] = p.at[k].x; xs.at[2 * k + 1] = p.at[k].y; }"
ONCE = "SET(L, t, xs) for (int k = 0; k < 9; k++) { xs.at[1] = xs.at[1] + t.at[k]; }"
MATRIX = "SET(L, t, xs) for (int x = 0; x < 3; x++) { for (int y = 0; y < 3; y++) { int s = 0; for (int k = 0; k < 3; k++) { s += t.at[x * 3 + k] * t.at[k * 3 + y]; } xs.at[x * 3 + y] = s & 1023; } }"
SOME, KNOWN = "for (int n = 0; n < (b & 3); n++) { ", "for (int n = 0; n < 3; n++) { "
READ = "xs.at[b & 7] = 77; xs.at[8] = t.at[(b + (a >> 4)) & 7];"
TAKE = " M t = apart(m); m.at[a % 3].at[b % 3] = 77; "
TAKE_KNOWN = " M t = apart(m); m.at[1].at[2] = 77; "
GIVE = " xs.at[8] = t.at[(b >> 3) % 3].at[(a >> 3) % 3] + t.at[1].at[b % 3];"
ALL = {
    "for j in xs, once": (ONCE, once),
    "for j in xs, in a loop": (SOME + ONCE + " }", times(None, once)),
    "for j in xs, in a known loop": (KNOWN + ONCE + " }", times(3, once)),
    "matrix times matrix, once": (MATRIX, matrix),
    "matrix times matrix, in a loop": (SOME + MATRIX + " }", times(None, matrix)),
    "neighbours, in a loop": (SOME + "SET(L, t, xs) for (int k = 0; k < 9; k++) { xs.at[k] = t.at[(k + 8) % 9] + t.at[(k + 1) % 9]; } }", times(None, near)),
    "neighbours, known places": (SOME + "SET(L, t, xs) for (int k = 1; k < 8; k++) { xs.at[k] = t.at[k - 1] + t.at[k + 1]; } }", times(None, near_known)),
    "turned around, in a loop": (SOME + "SET(L, t, xs) for (int k = 0; k < 9; k++) { xs.at[k] = t.at[8 - k]; } }", times(None, turned)),
    "two known items, in a loop": (SOME + "SET(L, t, xs) xs.at[0] = t.at[1]; xs.at[1] = t.at[0]; }", times(None, swap)),
    "kept and given back": (SOME + "SET(L, t, xs) for (int k = 0; k < 9; k++) { xs.at[k] = xs.at[k] + n; } if ((xs.at[1] & 1) == 0) { SET(, xs, t) } }", kept),
    "changed, copied, changed": ("xs.at[a & 7] = b; SET(L, t, xs) " + READ, changed),
    "changed, copied, changed in a loop": ("xs.at[a & 7] = b; " + ONCE, changed_loop),
    "given back by a function": ("xs.at[a & 7] = b; SET(L, t, same(xs)) " + READ, changed),
    "one of two": ("xs.at[a & 7] = b; L t; if ((a & 8) == 0) { SET(, t, xs) } else { for (int k = 0; k < 9; k++) { t.at[k] = k + 1; } } " + READ, one_of_two),
    "in a struct": ("xs.at[a & 7] = b; S s; s.n = 3; SET(, s.l, xs) xs.at[b & 7] = 77; xs.at[8] = s.l.at[(b + (a >> 4)) & 7] + s.n;", struct),
    "of a round before": ("L keep; " + KNOWN + "L row; for (int k = 0; k < 9; k++) { row.at[k] = xs.at[k] + n; } if (n == (a & 1)) { SET(, keep, row) } xs.at[(b + n) & 7] = n; } xs.at[8] = keep.at[(b >> 2) & 7];", last_round),
    "item: kept in a loop": (SOME + "ITEM(int, t, xs.at[2]) for (int k = 0; k < 9; k++) { xs.at[k] = xs.at[k] + t; } }", item),
    "item: two swapped": ("ITEM(int, t, xs.at[a & 7]) xs.at[a & 7] = xs.at[b & 7]; xs.at[b & 7] = t;", swap_items),
    "item: two swapped by a function": ("xs = swapped(xs, a & 7, b & 7);", swap_items),
    "item: sorted": ("for (int n = 0; n < 8; n++) { for (int k = 0; k < 8 - n; k++) { if (xs.at[k] > xs.at[k + 1]) { ITEM(int, t, xs.at[k]) xs.at[k] = xs.at[k + 1]; xs.at[k + 1] = t; } } }", sort),
    "item: all moved on": ("ITEM(int, last, xs.at[a & 7]) for (int k = 0; k < 9; k++) { ITEM(int, now, xs.at[k]) xs.at[k] = last; last = now; }", shift),
    "row: two swapped": (TO_M + " { int i = a % 3; int j = b % 3; SET(R, r, m.at[i]) m.at[i] = m.at[j]; m.at[j] = r; } " + FROM_M, rows),
    "row: taken off all": (TO_M + " for (int i = 0; i < 3; i++) { SET(R, r, m.at[i]) for (int j = 0; j < 3; j++) { for (int k = 0; k < 3; k++) { m.at[j].at[k] = m.at[j].at[k] * 3 - r.at[k]; } } } " + FROM_M, eliminate),
    "vector: two swapped": (TO_V + " { ITEM(ivec4, t, p.at[a & 3]) p.at[a & 3] = p.at[b & 3]; p.at[b & 3] = t; } " + FROM_V, pairs),
    "struct: two swapped": (TO_P + " { ITEM(P, t, p.at[a & 3]) p.at[a & 3] = p.at[b & 3]; p.at[b & 3] = t; } " + FROM_P, pairs),
    "in a struct of a function": ("xs.at[a & 7] = b; S s = hold(xs, 3); xs.at[b & 7] = 77; xs.at[8] = s.l.at[(b + (a >> 4)) & 7] + s.n;", struct),
    "a struct given back": ("xs.at[a & 7] = b; S s; s.n = 3; s.l = apart(xs); S r = held(s); s.l.at[b & 7] = 78; xs.at[b & 7] = 77; xs.at[8] = r.l.at[(b + (a >> 4)) & 7] + r.n;", struct),
    "a struct copied": ("xs.at[a & 7] = b; S s; s.n = 3; s.l = apart(xs); S r = apart(s); s.l.at[b & 7] = 78; xs.at[b & 7] = 77; xs.at[8] = r.l.at[(b + (a >> 4)) & 7] + r.n;", struct),
    "by hand, known change": ("L t; for (int k = 0; k < 9; k++) { t.at[k] = xs.at[k]; } xs.at[0] = 77; xs.at[8] = t.at[b & 7] + xs.at[(a >> 4) & 7];", known),
    "whole, known change": ("SET(L, t, xs) xs.at[0] = 77; xs.at[8] = t.at[b & 7] + xs.at[(a >> 4) & 7];", known),
    "by hand": ("xs.at[a & 7] = b; L t; for (int k = 0; k < 9; k++) { t.at[k] = xs.at[k]; } " + READ, changed),
    "by hand with a name": ("xs.at[a & 7] = b; L t; for (int k = 0; k < 9; k++) { int x = xs.at[k]; t.at[k] = x; } " + READ, changed),
    "nested": (TO_M + TAKE + FROM_M + GIVE, nested),
    "nested, known change": (TO_M + TAKE_KNOWN + FROM_M + GIVE, nested_known),
    "nested, by hand": (TO_M + " M t; for (int i = 0; i < 3; i++) { for (int j = 0; j < 3; j++) { t.at[i].at[j] = m.at[i].at[j]; } } m.at[a % 3].at[b % 3] = 77; " + FROM_M + GIVE, nested),
    "nested, row by row": (TO_M + " M t; for (int i = 0; i < 3; i++) { t.at[i] = apart(m.at[i]); } m.at[a % 3].at[b % 3] = 77; " + FROM_M + GIVE, nested),
    "nested, of a function": (TO_M + " M t = sameM(m); m.at[a % 3].at[b % 3] = 77; " + FROM_M + GIVE, nested),
    "steps of a function": ("for (int n = 0; n < 3; n++) { SET(L, old, xs) xs = apart(next(xs, n)); xs.at[n] = old.at[(b + n) & 7] + xs.at[(a + n) & 7]; }", steps),
    "steps, plain result": ("for (int n = 0; n < 3; n++) { SET(L, old, xs) xs = next(xs, n); xs.at[n] = old.at[(b + n) & 7] + xs.at[(a + n) & 7]; }", steps),
}

if __name__ == "__main__":
    print(context("es"), flush=True)
    rows_ = [((i * 37) & 2047, (i * 7 + i // 16) & 255) for i in range(256)]
    words = [w for row in rows_ for w in row]
    print(f"  wrong of {len(rows_):<28}   plain  spare differs choice")
    for name, (body, f) in ALL.items():
        right = []
        for a, b in rows_:
            xs = [a & 1023, 2, 5, a & 7, 4, 1, b & 15, 3, 6]
            f(xs, a, b)
            all_ = 0
            for x in xs: all_ = (all_ * 31 + x) & 0xFFFFFFFF
            right.append(all_)
        wrong = []
        for way in range(4):
            found = compute(HEAD.replace("%d", str(way), 1) + MAIN.replace("BODY", body), words, len(rows_), len(rows_) // 64)
            wrong.append(sum(a != b for a, b in zip(found, right)))
        if any(wrong) or "--all" in sys.argv:
            print(f"  {name:36}" + "".join(f"{n:7}" for n in wrong), flush=True)
