"""Which ways to write a comparison are right with the driver that EGL finds, however its result is used:
forms.py es|gl VERSION compute|pixels [extension…], for instance `forms.py es 310_es compute GL_EXT_gpu_shader5` or `forms.py es 300_es pixels`
Prints a line for each way, with how many results of each use are wrong, over six operators and 256 rows of three numbers. CURES chooses some ways, with `;` between them,
and BY=1 also shows the operators."""
import os, random, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gl import *

NAN, OTHER_NAN = 0x7FC00000, 0xFFC12345
VALUES = [NAN, OTHER_NAN] + [bits(x) for x in (1.0, 1.0002, 2.0, 1000.1, 1000.2, 70000.0, 80000.0, 1e-8, 2e-8, 0.0, float("inf"), float("-inf"), -3.5)] + [0x80000000]
R = random.Random(1)
ROWS = [(a, b, R.choice(VALUES)) for a in VALUES for b in VALUES]
OPS = {"<": lambda a, b: a < b, "<=": lambda a, b: a <= b, ">": lambda a, b: a > b, ">=": lambda a, b: a >= b,
       "==": lambda a, b: a == b, "!=": lambda a, b: a != b}

BITS = "bool ordered(float a, float b) { return ((floatBitsToUint(a) & 2147483647u) <= 2139095040u) && ((floatBitsToUint(b) & 2147483647u) <= 2139095040u); }\n"
MOST = "bool ordered(float a, float b) { return max(floatBitsToUint(a) & 2147483647u, floatBitsToUint(b) & 2147483647u) <= 2139095040u; }\n"


def guarded(ordered):
    def text(op):
        body = "return ordered(a, b) && (a %s b);" % op if op != "!=" else "return !(ordered(a, b) && (a == b));"
        return ordered + "bool cmp(float a, float b) { %s }\n" % body, "cmp(a, b)"
    return text


CURES = {
    "a < b": lambda op: ("", "(a %s b)" % op),
    "precise in a function": lambda op: ("bool cmp(float a, float b) { precise bool r = a %s b; return r; }\n" % op, "cmp(a, b)"),
    "precise bool, uint": lambda op: ("bool cmp(float a, float b) { precise bool r = a %s b; return uint(r) != 0u; }\n" % op, "cmp(a, b)"),
    "both bits &&": guarded(BITS),
    "most bits &&": guarded(MOST),
    "uint(x) != 0": lambda op: ("bool cmp(float a, float b) { return uint(a %s b) != 0u; }\n" % op, "cmp(a, b)"),
    "!isnan &&": lambda op: ("bool cmp(float a, float b) { return (!isnan(a) && !isnan(b)) && (a %s b); }\n" % op if op != "!=" else
                             "bool cmp(float a, float b) { return isnan(a) || isnan(b) || (a != b); }\n", "cmp(a, b)"),
}

# `mo_compared_glsl` in library.txt, and the same without NVIDIA's part.
SURE = """bool sure(bool x, float a, float b) {
  #ifdef GL_NV_shader_thread_group
  return uint(x) != 0u;
  #else
  return (!isnan(a) && !isnan(b)) && x;
  #endif
}
"""
CURES["library.txt"] = lambda op: (SURE + ("bool cmp(float a, float b) { return sure(a %s b, a, b); }\n" % op if op != "!=" else "bool cmp(float a, float b) { return !sure(a == b, a, b); }\n"), "cmp(a, b)")
CURES["library.txt, isnan"] = lambda op: (SURE.replace("GL_NV_shader_thread_group", "NEVER") + CURES["library.txt"](op)[0][len(SURE):], "cmp(a, b)")
HELP = """bool early(bool x) { if (x) { return false; } return true; }
bool branch(bool x) { if (x) { return false; } else { return true; } }
bool negated(bool x) { return !x; }
bool same(bool x) { return x; }
"""
WORK = "uint m = floatBitsToUint(c) | 1u; uint k = (m & 12u) + 2u; "
# X is the comparison, and Y another one of the same kind, `b < c`.
USES = {
    "X": ("r = X ? 1u : 0u;", lambda x, y: x),
    "!X": ("bool t = !X; r = t ? 1u : 0u;", lambda x, y: not x),
    "X==false": ("bool t = X == false; r = t ? 1u : 0u;", lambda x, y: not x),
    "?0:1": ("r = X ? 0u : 1u;", lambda x, y: not x),
    "?7:3": ("r = X ? 7u : 3u;", lambda x, y: 7 if x else 3),
    "if else": ("if (X) { r = 0u; } else { r = 1u; }", lambda x, y: not x),
    "if !": ("if (!X) { r = 1u; }", lambda x, y: not x),
    "early": ("r = early(X) ? 1u : 0u;", lambda x, y: not x),
    "branch": ("r = branch(X) ? 1u : 0u;", lambda x, y: not x),
    "param": ("r = negated(same(X)) ? 1u : 0u;", lambda x, y: not x),
    "xor 1": ("r = ((uint(X) ^ 1u) != 0u) ? 1u : 0u;", lambda x, y: not x),
    "1-uint": ("r = 1u - uint(X);", lambda x, y: not x),
    "1-float": ("r = uint(1.0 - float(X));", lambda x, y: not x),
    "!(X&&Y)": ("r = !(X && Y) ? 1u : 0u;", lambda x, y: not (x and y)),
    "!(X||Y)": ("r = !(X || Y) ? 1u : 0u;", lambda x, y: not (x or y)),
    "!X||Y": ("r = (!X || Y) ? 1u : 0u;", lambda x, y: (not x) or y),
    "X&&!Y": ("r = (X && !Y) ? 1u : 0u;", lambda x, y: x and not y),
    "stored": ("bool t = X; bool u = !t; if (u) { r = 1u; } if (t) { r += 2u; }", lambda x, y: 2 if x else 1),
    "else if": ("if (X) { r = 1u; } else if (Y) { r = 2u; } else { r = 3u; }", lambda x, y: 1 if x else 2 if y else 3),
    "break": ("for (uint i = 0u; i < 5u; i++) { if (X) { break; } r += 1u; }", lambda x, y: 0 if x else 5),
    "loop": ("for (uint i = 0u; (i < 5u) && X; i++) { r += 1u; }", lambda x, y: 5 if x else 0),
    "loop !": ("for (uint i = 0u; (i < 5u) && !X; i++) { r += 1u; }", lambda x, y: 0 if x else 5),
    "mix": ("vec2 m = mix(vec2(3.0), vec2(5.0), bvec2(X, Y)); r = uint(m.x) * 8u + uint(m.y);", lambda x, y: (5 if x else 3) * 8 + (5 if y else 3)),
    "not()": ("bvec2 m = not(bvec2(X, Y)); r = (m.x ? 1u : 0u) + (m.y ? 2u : 0u);", lambda x, y: (not x) + 2 * (not y)),
    "^^": ("r = (X ^^ Y) ? 1u : 0u;", lambda x, y: x != y),
    "==": ("r = (X == Y) ? 1u : 0u;", lambda x, y: x == y),
    "!!X": ("bool t = !X; bool u = !t; r = u ? 1u : 0u;", lambda x, y: x),
    "!!X 0:1": ("bool t = !X; bool u = !t; r = u ? 0u : 1u;", lambda x, y: not x),
    "if !!": ("bool t = negated(X); if (!t) { r = 1u; } else { r = 2u; }", lambda x, y: 1 if x else 2),
    "!early": ("r = !early(X) ? 1u : 0u;", lambda x, y: x),
    "!(!X&&!Y)": ("r = !(!X && !Y) ? 1u : 0u;", lambda x, y: x or y),
    "!(!X||!Y)": ("r = !(!X || !Y) ? 1u : 0u;", lambda x, y: x and y),
    "only else": ("r = 7u; if (X) { } else { r = 1u; }", lambda x, y: 7 if x else 1),
    "only else +": ("r = 7u; if (X) { } else { r += 1u; }", lambda x, y: 7 if x else 8),
    # Bodies that no compiler makes a choice of, so it has to jump, and turns the condition around for that.
    "jump": (WORK + "if (X) { r = 1u; FIRST } else { r = 2u; SECOND } END", lambda x, y: 1 if x else 2),
    "jump if": (WORK + "r = 2u; if (X) { r = 1u; FIRST } END", lambda x, y: 1 if x else 2),
    "jump else if": (WORK + "if (X) { r = 1u; FIRST } else if (Y) { r = 2u; SECOND } else { r = 3u; } END", lambda x, y: 1 if x else 2 if y else 3),
    "jump &&": (WORK + "if (X && Y) { r = 1u; FIRST } else { r = 2u; SECOND } END", lambda x, y: 1 if x and y else 2),
    "jump ||": (WORK + "if (X || Y) { r = 1u; FIRST } else { r = 2u; SECOND } END", lambda x, y: 1 if x or y else 2),
    "jump !": (WORK + "if (!X) { r = 1u; FIRST } else { r = 2u; SECOND } END", lambda x, y: 2 if x else 1),
    "jump away": (WORK + "for (uint i = 0u; i < k; i++) { if (X) { r = 1u; break; } r = 2u; m = (m * 5u) ^ i; } END", lambda x, y: 1 if x else 2),
}
LOOPS = {"FIRST": "for (uint i = 0u; i < k; i++) { m = (m * 5u) ^ i; }", "SECOND": "for (uint i = 0u; i < k; i++) { m = (m * 3u) + (m >> 7u); }",
         "END": "if (m == 123456789u) { r = 99u; }"}


def run(head, stage, cures, uses):
    words = [w for row in ROWS for w in row]
    for name in cures:
        line, total = [], 0
        for use in uses:
            wrong, plain, bad_ops = 0, 0, {}
            for op, right in OPS.items():
                prelude, call = CURES[name](op)

                # `Y` compares b with c in the same way.
                y = "cmp(b, c)" if call.startswith("cmp") else "(b %s c)" % op
                body = USES[use][0]
                for mark, loop in LOOPS.items():
                    body = body.replace(mark, loop)
                body = body.replace("X", "\1").replace("Y", y).replace("\1", call)
                if stage == "compute":
                    text = (head + "precision highp float; precision highp int;\nlayout(local_size_x=1) in;\nlayout(std430,binding=0) readonly buffer A { uint v[]; };\n"
                            "layout(std430,binding=1) writeonly buffer B { uint o[]; };\n" + HELP + prelude +
                            "void main() { uint n = gl_WorkGroupID.x; float a = uintBitsToFloat(v[n * 3u]), b = uintBitsToFloat(v[n * 3u + 1u]), c = uintBitsToFloat(v[n * 3u + 2u]);\n"
                            "uint r = 0u;\n" + body + "\no[n] = r; }\n")
                else:
                    text = ("precision highp float; precision highp int; precision highp usampler2D;\nuniform usampler2D arguments; out uvec4 result;\n"
                            "uint v(int i) { return texelFetch(arguments, ivec2(i, 0), 0).x; }\n" + HELP + prelude +
                            "void main() { int n = int(gl_FragCoord.x); float a = uintBitsToFloat(v(n * 3)), b = uintBitsToFloat(v(n * 3 + 1)), c = uintBitsToFloat(v(n * 3 + 2));\n"
                            "uint r = 0u;\n" + body + "\nresult = uvec4(r); }\n")
                try:
                    found = compute(text, words, len(ROWS), len(ROWS)) if stage == "compute" else pixels(head, text, words, len(ROWS))
                except Refused as why:
                    print(f"{name:22} refused: {str(why).splitlines()[0][:150]}")
                    return
                for row, r in zip(ROWS, found):
                    a, b, c = map(number, row)
                    if r != int(USES[use][1](right(a, b), right(b, c))):
                        wrong += 1
                        bad_ops.setdefault(op, [0, 0])[0] += 1
                        bad_ops[op][1] += a == a and b == b and c == c
                        plain += a == a and b == b and c == c
            total += wrong
            if wrong:
                line.append(f"{use} {wrong}" + (f" ({plain} without NaN)" if plain else "") + (" [" + " ".join(f"{op}:{n}" + (f"/{p}" if p else "") for op, (n, p) in bad_ops.items()) + "]" if os.environ.get("BY") else ""))
        print(f"{name:22} {'right in all uses' if not line else 'WRONG: ' + ', '.join(line)}", flush=True)


if __name__ == "__main__":
    api, version = sys.argv[1], sys.argv[2]
    stage = sys.argv[3]
    print(context(api))
    head = "#version " + version.replace("_", " ") + "\n"
    for extension in sys.argv[4:]:
        head += f"#extension {extension} : enable\n"
    print("==", head.replace("\n", " "), stage)
    run(head, stage, os.environ.get("CURES", ";".join(CURES)).split(";"), list(USES))
