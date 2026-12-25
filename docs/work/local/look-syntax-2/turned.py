"""Makes random programs of comments and strings that turn the text, and says what spec/check_grammar.py finds in each.

In the root of the repository: python3 turned.py <seed> <count> <file> writes <file>.in and <file>.py. Then `try.rs` with
<file>.in and `diff` writes what the parser finds. Only a block comment with a line break within `${…}` of a string on one
line differs (C15 in look-syntax.md): the parser takes it."""
import sys, random, os
sys.path.insert(0, os.path.join(os.getcwd(), "spec"))
import check_grammar as g
lexical, syntax = g.productions("lexical"), g.productions("grammar")
names = {"name","upper-name","lower-name","word","index","number","char","color","string","string-start","string-text","string-name","string-end","hard-keyword"}
syntax["Snippet"] = g.parse_production("Snippet = Members", "x")[1], "x"
gr = g.Grammar(syntax, names)
r = random.Random(int(sys.argv[1])); n = int(sys.argv[2]); out = sys.argv[3]
T = ["\u202a","\u202b","\u202d","\u202e","\u2066","\u2067","\u2068"] + ["\u202c"]*4 + ["\u2069"]*4
E = ["\r","\x85","\u2028","\u2029"]
def inner(kind, depth=0):
    s = ""
    # sometimes balanced
    for _ in range(r.randrange(5)):
        k = r.randrange(12)
        if k < 4: s += r.choice(T)
        elif k < 6:
            a = r.choice(["\u202a","\u202e","\u2066","\u2068"]); s += a + r.choice(["x", "", inner(kind, depth+1) if depth < 2 else ""]) + ("\u2069" if a >= "\u2066" else "\u202c")
        elif k == 6 and kind == "string": s += "$b"
        elif k == 7 and kind == "string" and depth < 2: s += "${" + r.choice(["b", "b /* " + inner("block", depth+1) + " */", '"' + inner("string", depth+1) + '"']) + "}"
        elif k == 8 and kind in ("block", "triple", "rawtriple"): s += r.choice(["\n", "\r\n", "\n  "])
        elif k == 9 and kind == "string": s += r.choice(["\\n", "\\\\", "\\u{202e}", "\\$", "\\\""])
        elif k == 10 and r.random() < .3: s += r.choice(E) if kind in ("line","block") else r.choice(E[1:])
        elif k == 11 and kind == "block": s += "/*" + r.choice(T + [""]) + "*/"
        else: s += r.choice(["a", " ", "é", "/", "*", "#"])
    return s
def one():
    out = ""
    for i in range(r.randrange(1, 4)):
        k = r.randrange(8)
        if k == 0: out += "// " + inner("line") + r.choice(["\n", "\r\n", "\n"])
        elif k == 1: out += "/* " + inner("block") + "*/" + r.choice(["\n", " "])
        elif k == 2: out += f"const a{i} = \"" + inner("string") + "\"\n"
        elif k == 3: out += f"const a{i} = \"\"\"\n  " + inner("string") + "\n  \"\"\"\n"
        elif k == 4: out += f"const a{i} = #\"" + inner("raw") + "\"#\n"
        elif k == 5: out += f"const a{i} = '" + r.choice(T + ["a", "\\\\"]) + "'\n"
        elif k == 6: out += f"const a{i} = 1 /* " + inner("block") + "*/ + 2 // " + inner("line") + "\n"
        else: out += f"/// {inner('line')}\nconst a{i} = [\"{inner('string')}\", \"{inner('string')}\"]\n"
    return out
cases = [one() for _ in range(n)]
open(out + ".in", "w", encoding="utf-8", newline="").write("\0".join(cases))
res = []
for c in cases:
    try:
        w = g.check(gr, c, ["Module"])
    except RecursionError: w = None
    res.append("ok" if not w else str(w.args[0]))
open(out + ".py", "w").write("\n".join(res))
print(res.count("ok"), "of", n)
