"""What choices between numbers give, with each way to write a comparison: choices.py es|gl VERSION compute|pixels [extension…]
Results are the bits of a float; every NaN counts as the same."""
import math, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from gl import *
from forms import CURES, OPS, VALUES, R

INF = float("inf")
ROWS = [(a, b, R.choice(VALUES)) for a in VALUES for b in VALUES]
lt = lambda a, b: a < b


def div(a, b):
    if a != a or b != b or (a == 0 and b == 0) or (math.isinf(a) and math.isinf(b)):
        return math.nan
    return 1.0 if a == b else None


# `L(a, b)` is `a < b`, `G(a, b)` is `a >= b`, `E(a, b)` is `a == b`, in the way that is tried.
USES = {
    "min": ("float m; if (L(b, a)) { m = b; } else { m = a; } r = m;", lambda a, b, c: b if b < a else a),
    "max": ("float m; if (L(a, b)) { m = b; } else { m = a; } r = m;", lambda a, b, c: b if a < b else a),
    "min ?:": ("r = L(b, a) ? b : a;", lambda a, b, c: b if b < a else a),
    "min other": ("r = L(b, a) ? a : b;", lambda a, b, c: a if b < a else b),
    "clamp": ("float m; if (L(1.5, a)) { m = 1.5; } else { m = a; } float n; if (L(0.5, m)) { n = m; } else { n = 0.5; } r = n;",
              lambda a, b, c: (lambda m: m if 0.5 < m else 0.5)(1.5 if 1.5 < a else a)),
    "abs": ("if (L(a, 0.0)) { r = -a; } else { if (E(a, 0.0)) { r = 0.0; } else { r = a; } }", lambda a, b, c: -a if a < 0 else 0.0 if a == 0 else a),
    "1.0:0.0": ("r = L(a, b) ? 1.0 : 0.0;", lambda a, b, c: float(a < b)),
    "0.0:1.0": ("r = L(a, b) ? 0.0 : 1.0;", lambda a, b, c: float(not a < b)),
    "1-(1:0)": ("r = 1.0 - (L(a, b) ? 1.0 : 0.0);", lambda a, b, c: 1.0 - float(a < b)),
    "2:5": ("r = L(a, b) ? 2.0 : 5.0;", lambda a, b, c: 2.0 if a < b else 5.0),
    "a:c": ("r = L(a, b) ? a : c;", lambda a, b, c: a if a < b else c),
    "c:a": ("r = L(a, b) ? c : a;", lambda a, b, c: c if a < b else a),
    "range": ("r = (G(a, 0.5) && L(a, 1.5)) ? 1.0 : 0.0;", lambda a, b, c: float(0.5 <= a < 1.5)),
    "!range": ("r = (G(a, 0.5) && L(a, 1.5)) ? 0.0 : 1.0;", lambda a, b, c: float(not 0.5 <= a < 1.5)),
    "below": ("r = L(a, 0.5) ? 0.0 : 1.0;", lambda a, b, c: float(not a < 0.5)),
    "is 0": ("r = E(a, 0.0) ? 0.0 : 1.0;", lambda a, b, c: float(not a == 0)),
    "0/0": ("float d = (a - a) / (b - b); r = L(d, c) ? 0.0 : 1.0;", lambda a, b, c: 1.0),
    "inf-inf": ("float d = a - b; r = L(d, c) ? 0.0 : 1.0;", lambda a, b, c: float(not number(bits(a - b)) < c)),
    "sqrt": ("float d = sqrt(a); r = L(d, c) ? 0.0 : 1.0;", lambda a, b, c: None if 0 < a < 1e30 or a == 0 else float(not (a if a == INF else math.nan) < c)),
    "sum": ("float d = (a * 0.5) + c; r = L(d, b) ? 0.0 : 1.0;", lambda a, b, c: float(not number(bits(a * 0.5 + c)) < b)),
}


def prelude_for(cure):
    text = ""
    for name, op in (("L", "<"), ("G", ">="), ("E", "==")):
        before, _ = CURES[cure](op)
        if not before:
            before = "bool cmp(float a, float b) { return a %s b; }\n" % op
        if "bool ordered" in before and "bool ordered" in text:
            before = before[before.index("\n") + 1:]
        if "bool sure" in before and "bool sure" in text:
            before = before[before.index("bool cmp("):]
        text += before.replace("bool cmp(", f"bool {name}(")
    return text


def run(head, stage, cures):
    words = [w for row in ROWS for w in row]
    for cure in cures:
        line = []
        for use, (body, right) in USES.items():
            if stage == "compute":
                text = (head + "precision highp float; precision highp int;\nlayout(local_size_x=1) in;\nlayout(std430,binding=0) readonly buffer A { uint v[]; };\n"
                        "layout(std430,binding=1) writeonly buffer B { uint o[]; };\n" + prelude_for(cure) +
                        "void main() { uint row = gl_WorkGroupID.x; float a = uintBitsToFloat(v[row * 3u]), b = uintBitsToFloat(v[row * 3u + 1u]), c = uintBitsToFloat(v[row * 3u + 2u]);\n"
                        "float r = 0.0;\n" + body + "\no[row] = floatBitsToUint(r); }\n")
            else:
                text = ("precision highp float; precision highp int; precision highp usampler2D;\nuniform usampler2D arguments; out uvec4 result;\n"
                        "uint v(int i) { return texelFetch(arguments, ivec2(i, 0), 0).x; }\n" + prelude_for(cure) +
                        "void main() { int row = int(gl_FragCoord.x); float a = uintBitsToFloat(v(row * 3)), b = uintBitsToFloat(v(row * 3 + 1)), c = uintBitsToFloat(v(row * 3 + 2));\n"
                        "float r = 0.0;\n" + body + "\nresult = uvec4(floatBitsToUint(r)); }\n")
            try:
                found = compute(text, words, len(ROWS), len(ROWS)) if stage == "compute" else pixels(head, text, words, len(ROWS))
            except Refused as why:
                print(f"{cure:22} refused: {str(why).splitlines()[0][:150]}")
                break
            wrong, plain = [], 0
            for row, word in zip(ROWS, found):
                a, b, c = map(number, row)
                want = right(a, b, c)
                if want is None:
                    continue
                got = number(word)
                same = (want != want and got != got) or bits(want) == word
                if not same:
                    wrong.append((a, b, c, want, got))
                    plain += a == a and b == b and c == c
            if wrong:
                line.append(f"{use} {len(wrong)}" + (f" ({plain} without NaN)" if plain else ""))
                if os.environ.get("SHOW"):
                    print("   ", use, wrong[:4])
        else:
            print(f"{cure:22} {'right in all uses' if not line else 'WRONG: ' + ', '.join(line)}", flush=True)


if __name__ == "__main__":
    api, version, stage = sys.argv[1:4]
    print(context(api))
    head = "#version " + version.replace("_", " ") + "\n"
    for extension in sys.argv[4:]:
        head += f"#extension {extension} : enable\n"
    print("==", head.replace("\n", " "), stage)
    run(head, stage, os.environ.get("CURES", "a < b;precise bool, uint;both bits &&;most bits &&;!isnan &&;uint(x) != 0;library.txt").split(";"))
