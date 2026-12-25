"""What each way to write a comparison costs on the card: cost.py [name of a loop…]
Every shader runs a loop of 128 rounds for 2^20 items, and the card's own clock says how long that took. Shaders take turns, 40 times, and the least time counts."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gl import *

M = "2147483647u"
WAYS = {
    "plain": ("", "a %s b"),
    "both bits": ("bool num(float x) { return (floatBitsToUint(x) & %s) <= 2139095040u; }\n" % M, "(num(a) && num(b)) && (a %s b)"),
    "most bits": ("", "(max(floatBitsToUint(a) & %s, floatBitsToUint(b) & %s) <= 2139095040u) && (a %%s b)" % (M, M)),
    "after bits": ("bool num(float x) { return (floatBitsToUint(x) & %s) <= 2139095040u; }\n" % M, "(a %s b) && (num(a) && num(b))"),
    "isnan": ("", "(!isnan(a) && !isnan(b)) && (a %s b)"),
    "after isnan": ("", "(a %s b) && (!isnan(a) && !isnan(b))"),
    "uint": ("", "uint(a %s b) != 0u"),
    "precise": (None, "a %s b"),
}
# What a loop does to `x` and `y`, which begin as different numbers for each item. `L` is `<`, `G` is `>=`, `E` is `==`.
LOOPS = {
    "min max": "x = fract(x * 1.37 + y); y = fract(y * 1.91 + 0.123); s = smaller(larger(x, y * 0.5), larger(s, 0.25)) + 0.01;",
    "clamp": "x = x * 1.37 + y; y = y * 0.91 + 0.123; s += larger(0.0, smaller(x, 1.0)); x = larger(-2.0, smaller(x, 2.0));",
    "negated": "x = fract(x * 1.37 + y); y = fract(y * 1.91 + 0.123); if (!L(x, y)) { s += x; } if (!(G(x, 0.5) && L(y, 0.75))) { s = s * 0.5; }",
    "abs": "x = x * 1.37 - y; y = y * 0.91 + 0.123; s += far(x) - far(y); x = L(x, 100.0) ? x : 0.1;",
    "distance": "vec2 q = vec2(far(x) - 0.3, far(y) - 0.4); float o = sqrt(larger(q.x, 0.0) * larger(q.x, 0.0) + larger(q.y, 0.0) * larger(q.y, 0.0)); s = smaller(s, o + smaller(larger(q.x, q.y), 0.0) - 0.1); x += 0.01; y -= 0.01;",
}
HELP = """float smaller(float a, float b) { float r; if (L(b, a)) { r = b; } else { r = a; } return r; }
float larger(float a, float b) { float r; if (L(a, b)) { r = b; } else { r = a; } return r; }
float far(float a) { if (L(a, 0.0)) { return -a; } if (E(a, 0.0)) { return 0.0; } return a; }
"""


def shader(way, loop):
    before, text = WAYS[way]
    ops = "".join("bool %s(float a, float b) { %s }\n" % (name, "precise bool r = a %s b; return uint(r) != 0u;" % op if before is None else "return %s;" % (text % op))
                  for name, op in (("L", "<"), ("G", ">="), ("E", "==")))
    return ("#version 310 es\n#extension GL_EXT_gpu_shader5 : enable\nprecision highp float; precision highp int;\nlayout(local_size_x=256) in;\n"
            "layout(std430,binding=0) readonly buffer A { uint v[]; };\nlayout(std430,binding=1) buffer B { uint o[]; };\n" + (before or "") + ops + HELP +
            "void main() { float x = float(gl_GlobalInvocationID.x & 1023u) * 0.001 + uintBitsToFloat(v[0]), y = float(gl_GlobalInvocationID.x >> 10u) * 0.001 + uintBitsToFloat(v[0]), s = 0.5;\n"
            "for (int i = 0; i < 128; i++) { " + LOOPS[loop] + " }\nif (s == 123.456) { o[0] = floatBitsToUint(s); } if (gl_GlobalInvocationID.x == 77u) { o[1] = floatBitsToUint(s); } }\n")


if __name__ == "__main__":
    print(context("es"))
    names = (C.c_uint * 2)()
    gl("glGenBuffers", None, C.c_int, P)(2, names)
    for i, words in enumerate([[0], [0, 0]]):
        gl("glBindBufferBase", None, C.c_uint, C.c_uint, C.c_uint)(0x90D2, i, names[i])
        gl("glBufferData", None, C.c_uint, C.c_ssize_t, P, C.c_uint)(0x90D2, 4 * len(words), (C.c_uint * len(words))(*words), 0x88E4)
    query = C.c_uint()
    gl("glGenQueriesEXT", None, C.c_int, P)(1, C.byref(query))
    for loop in sys.argv[1:] or LOOPS:
        made = {way: program([(0x91B9, shader(way, loop))]) for way in WAYS}
        least, value = {}, {}
        for turn in range(40):
            for way, name in made.items():
                gl("glUseProgram", None, C.c_uint)(name)
                gl("glBeginQueryEXT", None, C.c_uint, C.c_uint)(0x88BF, query.value)
                gl("glDispatchCompute", None, C.c_uint, C.c_uint, C.c_uint)(4096, 1, 1)
                gl("glEndQueryEXT", None, C.c_uint)(0x88BF)
                time = C.c_uint64()
                gl("glGetQueryObjectui64vEXT", None, C.c_uint, C.c_uint, P)(query.value, 0x8866, C.byref(time))
                least[way] = min(least.get(way, 1e18), time.value)
        for way, name in made.items():
            gl("glUseProgram", None, C.c_uint)(name)
            gl("glDispatchCompute", None, C.c_uint, C.c_uint, C.c_uint)(4096, 1, 1)
            gl("glMemoryBarrier", None, C.c_uint)(0xFFFFFFFF)
            at = gl("glMapBufferRange", P, C.c_uint, C.c_ssize_t, C.c_ssize_t, C.c_uint)(0x90D2, 0, 8, 1)
            value[way] = number((C.c_uint * 2).from_address(at)[1])
            gl("glUnmapBuffer", C.c_uint, C.c_uint)(0x90D2)
        print(f"{loop:10}", "  ".join(f"{way} {time / 1e6:.3f}" + ("" if value[way] == value["plain"] else "*") for way, time in least.items()), "ms", flush=True)
