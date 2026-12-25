"""The uses of forms.py through Vulkan, for shaders in WGSL and HLSL, and the loops of cost.py for cards that aren't there.
vulkan.py write wgsl|hlsl FOLDER      a shader for each way to write a comparison, each use and each operator, and `in.bin`
vulkan.py compare FOLDER OUT.bin      which uses are wrong, from what `vulkan.c` wrote
vulkan.py loops FOLDER                the loops of cost.py in GLSL
Between the first two, every file is compiled into FOLDER/x.spv: WGSL with naga (Mosaic has it) or tint, HLSL with `dxc -spirv -T cs_6_0 -E main [-Gis]`, GLSL with `glslang -V`."""
import json, os, struct, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from forms import OPS, ROWS, USES, number, LOOPS as JUMPS
import cost

NUM = {"wgsl": "fn num(x: f32) -> bool { return (bitcast<u32>(x) & 2147483647u) <= 2139095040u; }\n",
       "hlsl": "bool num(float x) { return (asuint(x) & 2147483647u) <= 2139095040u; }\n"}
WAYS = {"a < b": ("", "a %s b", "a != b"), "the bits of both": (None, "(num(a) && num(b)) && (a %s b)", "!((num(a) && num(b)) && (a == b))")}
CMP = {"wgsl": "fn cmp(a: f32, b: f32) -> bool { return %s; }\n", "hlsl": "bool cmp(float a, float b) { return %s; }\n"}
HELP = {
    "wgsl": """fn early(x: bool) -> bool { if (x) { return false; } return true; }
fn branch(x: bool) -> bool { if (x) { return false; } else { return true; } }
fn negated(x: bool) -> bool { return !x; }
fn same(x: bool) -> bool { return x; }
""",
    "hlsl": """bool early(bool x) { if (x) { return false; } return true; }
bool branch_(bool x) { if (x) { return false; } else { return true; } }
bool negated(bool x) { return !x; }
bool same(bool x) { return x; }
"""}
MAIN = {
    "wgsl": """@group(0) @binding(0) var<storage, read> v: array<u32>;
@group(0) @binding(1) var<storage, read_write> o: array<u32>;
@compute @workgroup_size(1) fn main(@builtin(workgroup_id) id: vec3<u32>) {
let n = id.x; let a = bitcast<f32>(v[n * 3u]); let b = bitcast<f32>(v[n * 3u + 1u]); let c = bitcast<f32>(v[n * 3u + 2u]); var r = 0u;
%s
o[n] = r;
}
""",
    "hlsl": """[[vk::binding(0)]] StructuredBuffer<uint> v;
[[vk::binding(1)]] RWStructuredBuffer<uint> o;
[numthreads(1, 1, 1)] void main(uint3 id : SV_GroupID) {
uint n = id.x; float a = asfloat(v[n * 3u]), b = asfloat(v[n * 3u + 1u]), c = asfloat(v[n * 3u + 2u]); uint r = 0u;
%s
o[n] = r;
}
"""}
# In WGSL, by the names of forms.py. HLSL is close enough to GLSL to be made of the text there.
WORK = "var m = bitcast<u32>(c) | 1u; let k = (m & 12u) + 2u; "
WGSL = {
    "X": "r = select(0u, 1u, X);",
    "!X": "var t = !X; r = select(0u, 1u, t);",
    "X==false": "var t = X == false; r = select(0u, 1u, t);",
    "?0:1": "r = select(1u, 0u, X);",
    "?7:3": "r = select(3u, 7u, X);",
    "early": "r = select(0u, 1u, early(X));",
    "branch": "r = select(0u, 1u, branch(X));",
    "param": "r = select(0u, 1u, negated(same(X)));",
    "xor 1": "r = select(0u, 1u, (u32(X) ^ 1u) != 0u);",
    "1-uint": "r = 1u - u32(X);",
    "1-float": "r = u32(1.0 - f32(X));",
    "!(X&&Y)": "r = select(0u, 1u, !(X && Y));",
    "!(X||Y)": "r = select(0u, 1u, !(X || Y));",
    "!X||Y": "r = select(0u, 1u, !X || Y);",
    "X&&!Y": "r = select(0u, 1u, X && !Y);",
    "stored": "var t = X; var u = !t; if (u) { r = 1u; } if (t) { r += 2u; }",
    "mix": "var m = select(vec2<f32>(3.0), vec2<f32>(5.0), vec2<bool>(X, Y)); r = u32(m.x) * 8u + u32(m.y);",
    "not()": "var m = !vec2<bool>(X, Y); r = select(0u, 1u, m.x) + select(0u, 2u, m.y);",
    "^^": "r = select(0u, 1u, X != Y);",
    "==": "r = select(0u, 1u, X == Y);",
    "!!X": "var t = !X; var u = !t; r = select(0u, 1u, u);",
    "!!X 0:1": "var t = !X; var u = !t; r = select(1u, 0u, u);",
    "if !!": "var t = negated(X); if (!t) { r = 1u; } else { r = 2u; }",
    "!early": "r = select(0u, 1u, !early(X));",
    "!(!X&&!Y)": "r = select(0u, 1u, !(!X && !Y));",
    "!(!X||!Y)": "r = select(0u, 1u, !(!X || !Y));",
}


def body(language, use):
    text = USES[use][0]
    if language == "wgsl":
        text = WGSL.get(use, text.replace("uint m = floatBitsToUint(c) | 1u; uint k = (m & 12u) + 2u; ", WORK))
        assert "?" not in text, use
    else:
        for old, new in (("mix(vec2(3.0), vec2(5.0), bvec2(X, Y))", "select(bool2(X, Y), float2(5.0, 5.0), float2(3.0, 3.0))"), ("not(bvec2(X, Y))", "!bool2(X, Y)"),
                         ("bvec2", "bool2"), ("vec2", "float2"), ("^^", "!="), ("floatBitsToUint", "asuint"), ("branch(", "branch_(")):
            text = text.replace(old, new)
    for mark, loop in JUMPS.items():
        text = text.replace(mark, loop)
    if language == "wgsl":
        text = text.replace("uint i = 0u", "var i = 0u")
    return text.replace("X", "\1").replace("Y", "cmp(b, c)").replace("\1", "cmp(a, b)")


if sys.argv[1] == "write":
    language, folder = sys.argv[2:4]
    os.makedirs(folder, exist_ok=True)
    jobs = []
    for way, (before, text, other) in WAYS.items():
        for use in USES:
            for op in OPS:
                with open(f"{folder}/{len(jobs):04}.{language}", "w") as file:
                    file.write((NUM[language] if before is None else before) + CMP[language] % (other if op == "!=" else text % op) + HELP[language] + MAIN[language] % body(language, use))
                jobs.append([way, use, op])
    with open(f"{folder}/in.bin", "wb") as file:
        file.write(b"".join(struct.pack("3I", *row) for row in ROWS))
    with open(f"{folder}/list.json", "w") as file:
        json.dump(jobs, file)
    print(len(jobs), "shaders,", len(ROWS), "rows")
elif sys.argv[1] == "compare":
    with open(f"{sys.argv[2]}/list.json") as file:
        jobs = json.load(file)
    with open(sys.argv[3], "rb") as file:
        data = file.read()
    words = struct.unpack(f"{len(data) // 4}I", data)
    assert len(words) == len(jobs) * len(ROWS), (len(words), len(jobs) * len(ROWS))
    table = {}
    for i, (way, use, op) in enumerate(jobs):
        # `a != b` gets a line of its own, because the compilers in between make another comparison of it.
        uses = table.setdefault(way + (", a != b" if op == "!=" else ""), {})
        for row, r in zip(ROWS, words[i * len(ROWS):]):
            a, b, c = map(number, row)
            if r != int(USES[use][1](OPS[op](a, b), OPS[op](b, c))):
                uses[use] = uses.get(use, 0) + 1
    for way, uses in table.items():
        print(f"{way:26} {'WRONG: ' + ', '.join(f'{use} {n}' for use, n in uses.items()) if uses else 'right in all uses'}")
else:
    os.makedirs(sys.argv[2], exist_ok=True)
    for loop in cost.LOOPS:
        for way in cost.WAYS:
            with open(f"{sys.argv[2]}/{loop.replace(' ', '_')}-{way.replace(' ', '_')}.comp", "w") as file:
                file.write(cost.shader(way, loop).replace("#version 310 es\n#extension GL_EXT_gpu_shader5 : enable\n", "#version 450\n"))
