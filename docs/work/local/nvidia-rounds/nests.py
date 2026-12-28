"""Kernels with loops in loops, translated before and after the change, on the card: nests.py FOLDER [name…]
In FOLDER are before/NAME.glsl and after/NAME.glsl: the functions of nests.mos as `mosaic` translates them for WebGL 2. For this, an app has a
drawing for each of them that calls it, and `mosaic build APP.mos --target web --develop` writes the shaders into app.js.
Each runs for 2^16 items. Both take turns, 40 times, and the card's clock says how long each took. The compiler's time is without its cache."""
import os, re, sys, time
os.environ["__GL_SHADER_DISK_CACHE"] = "0"
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "../nvidia-negations"))
from gl import *

HEAD = """#version 310 es
precision highp float; precision highp int;
layout(local_size_x=64) in;
layout(std430,binding=0) readonly buffer A { uint v[]; };
layout(std430,binding=1) buffer B { uint o[]; };
"""
MOST = {"pairs": 60}


def shader(path, name):
    text = open(path).read().split("out vec4 mo_color;")[0]
    text = re.sub(r"(run\.rounds >=? )65536u", r"\g<1>1048576u", text)
    made = re.search(r"float (f\d+_" + name + r")\(", text)
    return HEAD + text + f"""
void main() {{
  run.stop = 0u; run.rounds = 0u;
  uint w = floatBitsToUint({made.group(1)}(int(gl_GlobalInvocationID.x), int(v[0])));
  if (run.stop != 0u) {{ o[1] = run.stop; }}
  o[2u + gl_GlobalInvocationID.x] = w;
}}
""" if made else sys.exit(f"{path} has no {name}")


def compiled(text):
    best = 1e9
    for i in range(3):
        begin = time.perf_counter()
        made = program([(0x91B9, text + f"// {i} {begin}\n")])
        best = min(best, time.perf_counter() - begin)
    return made, best * 1000


if __name__ == "__main__":
    folder = sys.argv[1]
    print(context("es"), flush=True)
    names = (C.c_uint * 2)()
    gl("glGenBuffers", None, C.c_int, P)(2, names)
    ITEMS = 1 << 16
    query = C.c_uint()
    gl("glGenQueriesEXT", None, C.c_int, P)(1, C.byref(query))
    print(f"{'':12} {'before, ms':>11} {'after, ms':>11}  after/before   compiled in ms   differing items")
    for name in sys.argv[2:] or sorted(f[:-5] for f in os.listdir(f"{folder}/after") if f.endswith(".glsl")):
        words = [MOST.get(name, 200)]
        for i, size in enumerate([1, ITEMS + 2]):
            gl("glBindBufferBase", None, C.c_uint, C.c_uint, C.c_uint)(0x90D2, i, names[i])
            gl("glBufferData", None, C.c_uint, C.c_ssize_t, P, C.c_uint)(0x90D2, 4 * size, (C.c_uint * size)(*words) if i == 0 else (C.c_uint * size)(), 0x88E1)
        made = {way: compiled(shader(f"{folder}/{way}/{name}.glsl", name)) for way in ("before", "after")}
        times, results = {way: [] for way in made}, {}
        for turn in range(40):
            for way, (made_, _) in made.items():
                gl("glUseProgram", None, C.c_uint)(made_)
                gl("glBeginQueryEXT", None, C.c_uint, C.c_uint)(0x88BF, query.value)
                gl("glDispatchCompute", None, C.c_uint, C.c_uint, C.c_uint)(ITEMS // 64, 1, 1)
                gl("glEndQueryEXT", None, C.c_uint)(0x88BF)
                took = C.c_uint64()
                gl("glGetQueryObjectui64vEXT", None, C.c_uint, C.c_uint, P)(query.value, 0x8866, C.byref(took))
                times[way].append(took.value / 1e6)
                if turn == 0:
                    gl("glMemoryBarrier", None, C.c_uint)(0xFFFFFFFF)
                    at = gl("glMapBufferRange", P, C.c_uint, C.c_ssize_t, C.c_ssize_t, C.c_uint)(0x90D2, 0, 4 * (ITEMS + 2), 1)
                    results[way] = list((C.c_uint * (ITEMS + 2)).from_address(at))
                    gl("glUnmapBuffer", C.c_uint, C.c_uint)(0x90D2)
        before, after = min(times["before"]), min(times["after"])
        off = sum(a != b for a, b in zip(results["before"][2:], results["after"][2:]))
        stops = f", stops {results['before'][1]} {results['after'][1]}" if results["before"][1] or results["after"][1] else ""
        print(f"{name:12} {before:11.4f} {after:11.4f}  {after / before:12.3f}   {made['before'][1]:6.0f} {made['after'][1]:6.0f}   {off}{stops}", flush=True)
