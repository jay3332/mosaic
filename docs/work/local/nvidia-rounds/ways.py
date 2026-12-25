"""What ways to count the rounds of loops in loops cost on the card: ways.py [name of a loop…]
Each shader has 2^16 items with 200 rounds of a loop whose number nobody knows when it compiles. Shaders take turns, 60 times, and the card's clock says how long each took."""
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../nvidia-negations"))
from gl import *

HEAD = """#version 310 es
precision highp float; precision highp int;
layout(local_size_x=64) in;
layout(std430,binding=0) readonly buffer A { uint v[]; };
layout(std430,binding=1) buffer B { uint o[]; };
struct mo_Run { uint stop; uint rounds; };
mo_Run run;
bool mo_round(uint site) {
  if (run.stop != 0u) { return false; }
  if (run.rounds >= 1048576u) { run.stop = site + 7u; return false; }
  run.rounds = run.rounds + 1u;
  return true;
}
bool mo_rounds(uint count, uint site) {
  if (run.stop != 0u) { return false; }
  if (run.rounds > (1048576u - count)) { run.stop = site + 7u; return false; }
  run.rounds = run.rounds + count;
  return true;
}
bool mo_sum(uint count, uint site) {
  if (run.stop != 0u) { return false; }
  run.rounds = run.rounds + count;
  if (run.rounds > 1048576u) { run.stop = site + 7u; return false; }
  return true;
}
const int table[16] = int[16](3, 17, 8, 30, 1, 22, 9, 14, 27, 5, 19, 12, 25, 6, 31, 11);
float hash(int x, int y) { uint h = uint(x) * 374761393u + uint(y) * 668265263u; h = (h ^ (h >> 13u)) * 1274126177u; return float(h & 65535u) / 65535.0; }
float noise(float x, float y) {
  float fx = floor(x), fy = floor(y), a = x - fx, b = y - fy; int ix = int(fx), iy = int(fy);
  a = a * a * (3.0 - 2.0 * a); b = b * b * (3.0 - 2.0 * b);
  return mix(mix(hash(ix, iy), hash(ix + 1, iy), a), mix(hash(ix, iy + 1), hash(ix + 1, iy + 1), a), b);
}
"""
# In each loop, OUTER is what a round of the outer loop begins with, `GUARD(n)` and `END` are around a loop with a known number, `INNER` is what its round begins
# with, and AFTER comes after it.
LOOPS = {
    # name: (functions, before, body, rounds of the inner loops together)
    "search": ("", "uint x = seed; int found = 0;",
               "x = x * 1103515245u + 12345u; int wanted = int((x >> 16u) & 31u);\nGUARD for (int i = 0; i < 16; i++) { INNER if (table[i] == wanted) { found += i; break; } } AFTER END", "uint(found)", 16),
    "march to a hit": ("float far(float x, float y, float z) { return length(vec3(fract(x) - 0.5, fract(y) - 0.5, fract(z) - 0.5)) - 0.3; }", "float t = float(seed) * 0.001; float s = 0.0;",
               "float a = 0.05; GUARD for (int i = 0; i < 12; i++) { INNER float d = far(t + a, t * 0.7, a * 1.3); if (d < 0.02) { break; } a += d; } AFTER END s += a; t += 0.37;", "floatBitsToUint(s)", 12),
    "octaves in a function": ("float fbm(float x, float y) { float s = 0.0, size = 0.5, f = 1.0; GUARD for (int i = 0; i < 5; i++) { s += noise(x * f, y * f) * size; size *= 0.5; f *= 2.0; } END return s; }",
               "float t = float(seed) * 0.001;", "t += 0.05 + fbm(t + 1.5, t * 0.7) * 0.1;", "floatBitsToUint(t)", 5),
    "three in a function": ("float three(float x) { float s = 0.0; GUARD for (int i = 0; i < 3; i++) { s = s * 0.7 + fract(x * 1.31 + float(i)); } END return s; }",
               "float t = float(seed) * 0.001;", "t = t * 0.3 + three(t);", "floatBitsToUint(t)", 3),
    "a long search": ("", "uint x = seed; int found = 0;",
               "x = x * 1103515245u + 12345u; int wanted = int((x >> 16u) & 511u);\nGUARD for (int i = 0; i < 100; i++) { INNER if (((i * 37) & 511) == wanted) { found += i; break; } } AFTER END", "uint(found)", 100),
    "march in a function": ("float far(float x, float y, float z) { return length(vec3(fract(x) - 0.5, fract(y) - 0.5, fract(z) - 0.5)) - 0.3; }\nfloat hit(float t) { float a = 0.05; GUARD for (int i = 0; i < 40; i++) { INNER float d = far(t + a, t * 0.7, a * 1.3); if (d < 0.02) { break; } a += d; } AFTER END return a; }",
               "float t = float(seed) * 0.001; float s = 0.0;", "s += hit(t); t += 0.37;", "floatBitsToUint(s)", 40),
    "far matrices": ("", "float m[36]; for (int i = 0; i < 36; i++) { m[i] = 0.1 + float((uint(i) * 7u + seed) & 15u) * 0.01; }",
               "float n[36]; GUARD for (int i = 0; i < 6; i++) { for (int j = 0; j < 6; j++) { float s = 0.0; for (int k = 0; k < 6; k++) { s += m[i * 6 + k] * m[k * 6 + j]; } n[i * 6 + j] = s * 0.9 + 0.01; } } END m = n;",
               "floatBitsToUint(m[5])", 258),
    "matrices": ("", "float m[16]; for (int i = 0; i < 16; i++) { m[i] = 0.1 + float((uint(i) * 7u + seed) & 15u) * 0.02; }",
               "float n[16]; GUARD for (int i = 0; i < 4; i++) { for (int j = 0; j < 4; j++) { float s = 0.0; for (int k = 0; k < 4; k++) { s += m[i * 4 + k] * m[k * 4 + j]; } n[i * 4 + j] = s * 0.9 + 0.01; } } END m = n;",
               "floatBitsToUint(m[5])", 84),
}
# The start of an outer round, the check around an inner loop, the start of an inner round, and after the inner loop.
WAYS = {
    "today": ("mo_round(8u)", "{", "", ""),
    "today again": ("mo_round(8u) ", "{ ", "", ""),
    "today, sum": ("mo_sum(1u, 8u)", "{", "", ""),
    # Loops that always take all of their rounds.
    "round pays, sum": ("mo_sum(1u + COUNTu, 8u)", "{", "", ""),
    "round pays": ("mo_rounds(1u + COUNTu, 8u)", "{", "", ""),
    "only adds": ("mo_rounds(1u, 8u)", "run.rounds = run.rounds + COUNTu; {", "", ""),
    "each adds": ("mo_rounds(1u, 8u)", "EACH {", "", ""),
    "guard": ("mo_rounds(1u, 8u)", "if (mo_rounds(COUNTu, 16u)) {", "", ""),
    # Loops that something can leave.
    "added, sum": ("mo_sum(1u, 8u)", "{", "run.rounds = run.rounds + 1u;", ""),
    "each looks": ("mo_rounds(1u, 8u)", "{", "if (!mo_rounds(1u, 16u)) { break; }", ""),
    "added, check": ("mo_rounds(1u, 8u)", "{", "run.rounds = run.rounds + 1u;", "mo_rounds(0u, 16u);"),
    "added": ("mo_rounds(1u, 8u)", "{", "run.rounds = run.rounds + 1u;", ""),
    "gives back": ("mo_rounds(1u, 8u)", "run.rounds = run.rounds + COUNTu; {", "BACK", ""),
    "own number": ("mo_rounds(1u, 8u)", "{ OWN", "", "run.rounds = run.rounds + uint(min(i + 1, COUNT));"),
}
ALWAYS = ("round pays, sum", "round pays", "only adds", "each adds", "guard")


def shader(loop, way):
    functions, before, body, value, count = LOOPS[loop]
    outer, guard, inner, after = WAYS[way]
    text = (functions + "\nvoid main() {\n  run.stop = 0u; run.rounds = 0u;\n  uint seed = gl_GlobalInvocationID.x + v[0]; int most = int(v[1]);\n  " + before +
            "\n  for (int r = 0; r < most; r++) {\n    if (!OUTER) { break; }\n    " + body + "\n  }\n  uint w = " + value + ";\n  if (run.stop != 0u) { o[0] = run.stop; }\n"
            "  if (w == 123456789u) { o[1] = w; }\n  if (gl_GlobalInvocationID.x == 77u) { o[2] = w; o[3] = run.rounds; }\n}\n")
    for name, what in (("OUTER", outer), ("GUARD", guard), ("INNER", inner), ("AFTER", after), ("END", "}")):
        text = text.replace(name, what)
    if "BACK" in text:
        text = text.replace("BACK", "").replace("break; }", "run.rounds = run.rounds - uint(COUNT - 1 - i); break; }").replace("if (!mo_rounds(1u, 8u)) { run.rounds = run.rounds - uint(COUNT - 1 - i); break; }", "if (!mo_rounds(1u, 8u)) { break; }")
    if "EACH" in text:
        import re
        text = re.sub(r"(?<=EACH \{)(.*)", lambda m: re.sub(r"for \(int (\w) = 0; \w < (\d+);", r"run.rounds = run.rounds + \2u; for (int \1 = 0; \1 < \2;", m.group(1)), text, flags=re.S).replace("EACH", "")
    if "OWN" in text:
        text = text.replace("OWN", "").replace("for (int i = 0; i <", "int i = 0; for (; i <")
    return HEAD + text.replace("COUNT", str(count))


if __name__ == "__main__":
    print(context("es"), flush=True)
    names = (C.c_uint * 2)()
    gl("glGenBuffers", None, C.c_int, P)(2, names)
    for i, words in enumerate([[0, 200], [0] * 4]):
        gl("glBindBufferBase", None, C.c_uint, C.c_uint, C.c_uint)(0x90D2, i, names[i])
        gl("glBufferData", None, C.c_uint, C.c_ssize_t, P, C.c_uint)(0x90D2, 4 * len(words), (C.c_uint * len(words))(*words), 0x88E4)
    query = C.c_uint()
    gl("glGenQueriesEXT", None, C.c_int, P)(1, C.byref(query))
    for loop in sys.argv[1:] or LOOPS:
        leaves = "break;" in "".join(LOOPS[loop][:3])
        ways = [w for w in WAYS if (w not in ALWAYS) == leaves or w.startswith("today")]
        made = {way: program([(0x91B9, shader(loop, way))]) for way in ways}
        times = {way: [] for way in ways}
        for turn in range(60):
            for way, name in made.items():
                gl("glUseProgram", None, C.c_uint)(name)
                gl("glBeginQueryEXT", None, C.c_uint, C.c_uint)(0x88BF, query.value)
                gl("glDispatchCompute", None, C.c_uint, C.c_uint, C.c_uint)(1024, 1, 1)
                gl("glEndQueryEXT", None, C.c_uint)(0x88BF)
                time = C.c_uint64()
                gl("glGetQueryObjectui64vEXT", None, C.c_uint, C.c_uint, P)(query.value, 0x8866, C.byref(time))
                times[way].append(time.value)
        print(loop)
        for way, name in made.items():
            gl("glUseProgram", None, C.c_uint)(name)
            gl("glDispatchCompute", None, C.c_uint, C.c_uint, C.c_uint)(1024, 1, 1)
            gl("glMemoryBarrier", None, C.c_uint)(0xFFFFFFFF)
            at = gl("glMapBufferRange", P, C.c_uint, C.c_ssize_t, C.c_ssize_t, C.c_uint)(0x90D2, 0, 16, 1)
            stop, _, value, rounds = (C.c_uint * 4).from_address(at)
            gl("glUnmapBuffer", C.c_uint, C.c_uint)(0x90D2)
            all_ = sorted(times[way])
            print(f"  {way:16} least {all_[0] / 1e6:.4f}  middle {all_[len(all_) // 2] / 1e6:.4f} ms   x{all_[0] / min(times['today']):.3f}   value {value:08x} rounds {rounds} stop {stop}", flush=True)
