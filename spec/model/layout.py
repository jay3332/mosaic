"""Chapter 11 of the specification, written down as a program. `check_layout.py` compares it with `mosaic_layout` on random trees.

It follows the text rule by rule and isn't fast. It leaves out layers, sticky views and the cells of terminals.
"""

import json
import math
import sys

sys.setrecursionlimit(10000)
INF = float("inf")
ALIGN = {"Start": ("start", "top"), "TopStart": ("start", "top"), "Top": ("middle", "top"), "TopEnd": ("end", "top"),
         "Center": ("middle", "middle"), "BottomStart": ("start", "bottom"), "Bottom": ("middle", "bottom"),
         "End": ("end", "bottom"), "BottomEnd": ("end", "bottom"), "Stretch": ("stretched", "stretched"),
         "Baseline": ("start", "baseline")}
# In a `Grid`, these are only about the height.
UPRIGHT_ONLY = ("Start", "Center", "End", "Baseline", "Stretch")
SLACK = 1 / 64

class View:
    def __init__(v, d, nodes):
        v.d = d
        v.kind = d["kind"]
        for k in ("min_width", "max_width", "min_height", "max_height", "axis", "justify", "align_self", "uses_width", "uses_height"):
            setattr(v, k, d[k])
        v.children = []
        v.gap = 0 if v.kind in ("Scroll", "Layer") and False else max(0, d["gap"])
        v.line_gap = v.gap if d["line_gap"] is None else max(0, d["line_gap"])
        p, b = [max(0, x) for x in d["pad"]], [max(0, x) for x in d["border"]]
        v.inset_x, v.inset_y = p[1] + p[3] + b[1] + b[3], p[0] + p[2] + b[0] + b[2]
        v.lead_x, v.lead_y = p[3] + b[3], p[0] + b[0]
        v.border_x, v.border_y, v.border_top, v.pad_y = b[1] + b[3], b[0] + b[2], b[0], p[0] + p[2]
        v.frame_x = v.border_x if v.kind == "Scroll" else v.inset_x
        v.frame_y = v.border_y if v.kind == "Scroll" else v.inset_y
        v.align = d["align"] or ("Center" if v.kind in ("Row", "Flow") else "Stretch")
        if v.kind == "Scroll": v.align = "Stretch"; v.justify = "Start"
        v.hidden = False
        v.box = (0, 0, 0, 0)
        v.w = None
    def limit_x(v, w, S, NL):
        """S is the space, or NATURAL or LEAST, where percentages are unset."""
        M, m = limit_width(v.max_width, S, NL), limit_width(v.min_width, S, NL)
        if M is not None: w = min(w, M)
        if m is not None: w = max(w, m)
        return max(w, v.frame_x)
    def limit_y(v, h, S=None, lengths=False):
        """S is what percentages are a part of, or None where they aren't used."""
        M, m = limit_height(v, v.max_height, S, lengths), limit_height(v, v.min_height, S, lengths)
        if M is not None: h = min(h, M)
        if m is not None: h = max(h, m)
        return max(h, v.frame_y)

NATURAL, LEAST = "natural", "least"
def limit_width(a, S, NL):
    if not isinstance(a, list): return a
    if a[0] == "%": return None if S in (NATURAL, LEAST) else a[1] * S
    n, l = NL
    return n if S == NATURAL else l if S == LEAST else min(n, max(l, S))
def limit_height(v, a, S=None, lengths=False):
    if not isinstance(a, list): return a
    if lengths: return None
    if a[0] == "%": return None if S is None else a[1] * S
    return H(v)
def a_length(a): return None if isinstance(a, list) else a

def main_axis(v):
    if v.kind in ("Row", "Flow") or (v.kind == "Scroll" and v.axis == "h"): return "h"
    if v.kind in ("Column", "Layer", "Scroll"): return "v"
    if v.kind in ("Box", "Grid"): return "cell"
    return "none"

# Pictures
def ratio(v):
    if v.d["aspect"] > 0: return v.d["aspect"], False
    if v.kind == "Image" and v.d["picture"][0] > 0 and v.d["picture"][1] > 0:
        return v.d["picture"][0] / v.d["picture"][1], True
    if v.kind == "Icon": return 1.0, True
    return None
def wide(v, h):
    r, content = ratio(v)
    return r * max(0, h - v.inset_y) + v.inset_x if content else r * h
def high(v, w):
    r, content = ratio(v)
    return max(0, w - v.inset_x) / r + v.inset_y if content else w / r

def fills_sideways(v):
    if v.uses_width: return True
    if v.kind == "Grid":
        t, a, *_ = v.d["columns"]
        return t != "list" or not a or any(e[0] == "fr" for e in a)
    if v.kind == "Box" and others(v, 0): return False
    if v.kind in ("Row", "Column", "Box", "Flow", "Layer") or (v.kind == "Scroll" and v.axis == "v"):
        for c in v.children:
            X, Y, covers = asks(c, main_axis(v))
            if X[0] == "fr" and not (covers and main_axis(v) != "h"): return True
    return False
def fills_upright(v):
    if v.uses_height: return True
    if v.kind == "Box" and others(v, 1): return False
    if v.kind in ("Row", "Column", "Box", "Layer") or (v.kind == "Scroll" and v.axis == "h"):
        for c in v.children:
            X, Y, covers = asks(c, main_axis(v))
            if Y[0] == "fr" and not (covers and main_axis(v) != "v"): return True
    return False

def others(v, axis):
    """The children of a box that don't fill it along an axis, and so say how large it is."""
    return [c for c in v.children if asks(c, "cell")[axis][0] != "fr"]

def asks(v, main):
    key = "asks_" + main
    if key in v.__dict__: return v.__dict__[key]
    X, Y = v.d["width"], v.d["height"]
    if v.kind == "Icon":
        if X[0] == "px": X = ["px", X[1] + v.inset_x]
        if Y[0] == "px": Y = ["px", Y[1] + v.inset_y]
    own = Y
    if v.d["fill"] > 0:
        if main in ("h", "cell"): X = ["fr", v.d["fill"]]
        if main in ("v", "cell"): Y = ["fr", v.d["fill"]]
    covers = False
    if v.uses_width and X[0] == "auto": X = ["fr", 1]
    if v.kind == "Image" and v.uses_height and not v.d["aspect"] > 0 and Y[0] in ("auto", "hug"): Y = ["fr", 1]
    if ratio(v):
        if X[0] in ("auto", "hug") and own[0] == "px" and (v.kind != "Image" or Y == own) and not v.uses_width:
            X = ["px", wide(v, v.limit_y(own[1], lengths=True))]
        if Y[0] in ("auto", "hug"): Y = ["width"]
    if v.kind == "Icon" and X[0] in ("auto", "hug"): X = ["px", N(v, X, Y, covers, main)]
    if v.kind == "Image" and Y[0] in ("fr", "%"):
        covers = True
        if X[0] in ("auto", "hug") and not v.uses_width: X = ["fr", 1]
    if X[0] == "auto" and fills_sideways(v): X = ["fr", 1]
    if Y[0] == "auto" and fills_upright(v): Y = ["fr", 1]
    v.__dict__[key] = (X, Y, covers)
    return X, Y, covers

def content_widths(v):
    """N and L of the table, with the inset."""
    if "content" in v.__dict__: return v.content
    k, cs = v.kind, v.children
    if v.uses_width:
        v.content = (v.frame_x, v.frame_x)
        return v.content
    m = main_axis(v)
    gaps = v.gap * max(0, len(cs) - 1)
    ns, ls = [counts(c, v)[0] for c in cs], [counts(c, v)[1] for c in cs]
    if k == "Text":
        ws = v.d["words"]
        n, l = sum(ws) + 4 * max(0, len(ws) - 1), (0 if v.d["cut"] else max(ws, default=0))
    elif k == "TextInput": n, l = 160, 0
    elif k == "Row": n, l = sum(ns) + gaps, sum(ls) + gaps
    elif k == "Flow": n, l = sum(ns) + gaps, max(ls, default=0)
    elif k in ("Column", "Box", "Layer") or (k == "Scroll" and v.axis == "v"): n, l = max(ns, default=0), max(ls, default=0)
    elif k == "Scroll":
        n = sum(ns) + gaps if v.axis == "h" else max(ns, default=0)
        v.content = (n + v.inset_x, v.frame_x)
        return v.content
    elif k == "Grid": n, l = grid_content(v)
    elif k == "Custom":
        l = max(ls, default=0)
        r = run(v, 1e9, 1e9)
        n = max(r[0], l) if r[0] < 5e8 else max(ns, default=0)
    elif k in ("Image", "Icon"): n, l = v.d["picture"][0], 0
    else: n = l = 0
    v.content = (n + v.inset_x, v.frame_x if clips(v) else l + v.inset_x)
    return v.content
def clips(v): return v.d["clip"] and v.kind not in ("Image", "Icon")

def NL(v, X, Y, covers, main):
    if v.uses_width: return content_widths(v)
    if covers: return v.inset_x, v.inset_x
    n, l = content_widths(v)
    if v.kind == "Image" and ratio(v) and Y[0] == "px": n = wide(v, v.limit_y(Y[1], lengths=True))
    gives = X[0] == "%" or (X[0] == "fr" and main != "h") or a_length(v.max_width) is None
    picture = v.kind in ("Image", "Icon")
    if picture and not gives: l = n
    if Y[0] == "width":
        def lim(a):
            if a_length(v.max_height) is not None: a = min(a, wide(v, v.max_height))
            return max(a, wide(v, max(a_length(v.min_height) or 0, v.frame_y)))
        n = lim(n)
        if not (picture and gives): l = lim(l)
    return n, l
def N(v, *a): return content_widths(v)[0]

def counts(c, p):
    main = main_axis(p)
    X, Y, covers = asks(c, main)
    n, l = NL(c, X, Y, covers, main)
    w = (X[1], X[1]) if X[0] == "px" else (n, l)
    if p.kind == "Box" and X[0] == "fr" and others(p, 0): w = (0, 0)
    a, b = c.limit_x(w[0], NATURAL, (n, l)), c.limit_x(w[1], LEAST, (n, l))
    if p.kind == "Box" and not (X[0] == "fr" and others(p, 0)): b = cell_least(c, X, b, l)
    if p.kind == "Scroll" and c.min_width is None:
        if (p.axis == "h" and X[0] == "fr") or (p.axis == "b" and X[0] not in ("px", "%")): a = n
    return a, b
def cell_least(c, X, b, l):
    if X[0] != "px" and (c.min_width is not None or c.kind in ("Image", "Icon")): return max(least_set(c, l), c.frame_x)
    return b
def least_content(c): return NL(c, *asks(c, "cell"), "cell")[1]
def least_set(c, l): return limit_width(c.min_width, LEAST, (l, l)) or 0

def bends(c, p): return asks(c, main_axis(p))[1][0] in ("auto", "hug", "fr")
def passes_height_on(v):
    return v.kind in ("Row", "Column", "Box", "Layer", "Scroll") or (v.kind == "Grid" and any(e[0] == "fr" for e in v.d["rows"]))
def holds_scroll(v):
    if v.uses_height or v.kind == "Scroll" and v.axis in ("v", "b"): return True
    return passes_height_on(v) and any(holds_scroll(c) and bends(c, v) for c in v.children)
def cut_short(v):
    if holds_scroll(v) or clips(v) or v.d["one_line"] is not None: return True
    if passes_height_on(v):
        return any(cut_short(c) and bends(c, v) and (main_axis(v) == "v" or upright(c, v) == "stretched") for c in v.children)
    return False

def share(S, items):
    """items: dicts b e m M g shrinks"""
    for i in items:
        i["b0"] = i["b"]
        i["b"], i["m"] = max(i["b"], i["e"]), max(i["m"], i["e"])
        i["s"] = clamp(i, i["b"])
    T = sum(i["s"] for i in items)
    if abs(T - S) < 1e-9: return [i["s"] for i in items]
    grow = T < S
    for i in items:
        i["w"] = i["g"] if grow else i["b"] - i["e"]
        i["frozen"] = (i["g"] == 0 or i["b"] > i["s"]) if grow else (not i["shrinks"] or i["b"] < i["s"])
    def left(): return S - sum(i["s"] if i["frozen"] else i["b"] for i in items)
    F = F0 = left()
    while any(not i["frozen"] for i in items):
        free = [i for i in items if not i["frozen"]]
        W = sum(i["w"] for i in free)
        R = F0 * W if grow and W < 1 and abs(F0 * W) < abs(F) else F
        for i in free:
            i["t"] = i["b"] + R * i["w"] / W if W else i["b"]
            i["s"] = clamp(i, i["t"])
        D = sum(i["s"] - i["t"] for i in free)
        for i in free:
            if abs(D) < 1e-7 or (D > 0 and i["s"] > i["t"]) or (D < 0 and i["s"] < i["t"]): i["frozen"] = True
        F = left()
    return [i["s"] for i in items]
def clamp(i, s): return max(min(s, i["M"]), i["m"])

def line_item(c, S, scroll):
    X, Y, covers = asks(c, "h")
    n, l = NL(c, X, Y, covers, "h")
    M = INF if c.max_width is None else limit_width(c.max_width, S, (n, l))
    if c.kind in ("Image", "Text") and c.max_width is None and not scroll and X[0] not in ("px", "%"): M = S
    t = X[0]
    m = 0 if t in ("px", "%") or c.kind in ("Image", "Icon") else min(l, M)
    if scroll and t == "fr": m = n
    if c.min_width is not None: m = limit_width(c.min_width, S, (n, l))
    b = X[1] if t == "px" else X[1] * S if t == "%" else 0 if t == "fr" and not (scroll and c.min_width is not None) else n
    return dict(b=b, e=c.frame_x, m=m, M=M, g=X[1] if t == "fr" else 0, shrinks=t not in ("px", "%") and not scroll)

def side(c, p):
    align = c.align_self or p.align
    return "stretched" if p.kind == "Grid" and align in UPRIGHT_ONLY else ALIGN[align][0]
def width_alone(c, S, stretched, main):
    X, Y, covers = asks(c, main)
    n, l = NL(c, X, Y, covers, main)
    if X[0] == "px": w = X[1]
    elif X[0] == "%": w = X[1] * S
    elif X[0] == "fr" or (X[0] == "auto" and stretched): w = S
    elif c.kind == "Text": w = min(n, S)
    else: w = min(n, max(l, S))
    return c.limit_x(w, S, (n, l))

def give_width(v, w):
    v.w = w
    v.__dict__.pop("height", None)
    S = max(0, w - v.inset_x)
    k = v.kind
    if k == "Row" or (k == "Scroll" and v.axis == "h"):
        ws = share(S - v.gap * max(0, len(v.children) - 1), [line_item(c, S, k == "Scroll") for c in v.children])
        for c, x in zip(v.children, ws): give_width(c, x)
    elif k == "Flow":
        items = [line_item(c, S, False) for c in v.children]
        v.lines, i = [], 0
        while i < len(items):
            j, used = i, 0
            while j < len(items):
                it = items[j]
                a = max(min(max(it["b"], it["e"]), it["M"]), max(it["m"], it["e"]))
                if j > i and used + v.gap + a > S + SLACK: break
                used = a if j == i else used + v.gap + a
                j += 1
            for c, x in zip(v.children[i:j], share(S - v.gap * (j - i - 1), items[i:j])): give_width(c, x)
            v.lines.append(v.children[i:j])
            i = j
    elif k == "Grid":
        cols, _ = grid_columns(v, S)
        for c in v.children: give_width(c, width_alone(c, span(cols, c.col, c.cols, v.gap), side(c, v) == "stretched", "cell"))
        v.cols_sizes = cols
    elif k in ("Column", "Box", "Layer", "Scroll"):
        for c in v.children:
            st = side(c, v) == "stretched"
            x = width_alone(c, S, st, main_axis(v))
            X, Y, covers = asks(c, main_axis(v))
            if k == "Scroll" and v.axis == "b" and X[0] not in ("px", "%"):
                n, l = NL(c, X, Y, covers, "v")
                if c.min_width is None: x = max(x, n)
                elif c.kind in ("Image", "Icon") and X[0] != "fr" and not (X[0] == "auto" and st): x = c.limit_x(n, S, (n, l))
            give_width(c, x)

# Heights
def H(v):
    if "height" in v.__dict__: return v.height
    p = v.parent
    Y, covers = asks(v, main_axis(p) if p else "v")[1:]
    if Y[0] == "width": h = high(v, v.w)
    elif covers or v.uses_height: h = v.frame_y
    else: h = natural_height(v) + v.inset_y
    v.height = h
    return h
def natural_height(v):
    k, cs = v.kind, v.children
    S = max(0, v.w - v.inset_x)
    if k in ("Text", "TextInput"):
        ws = v.d["words"]
        n, used = (1 if ws else 0), 0
        for i, a in enumerate(ws):
            x = a if i == 0 else used + 4 + a
            if not v.d["cut"] and i and x > S + SLACK: n, used = n + 1, a
            else: used = x
        return n * v.d["lh"]
    if k == "Image":
        r = ratio(v)
        return S / r[0] if r and r[1] else v.d["picture"][1]
    if k == "Row" or (k == "Scroll" and v.axis == "h"): return line_height(v, cs, None)[0]
    if k == "Flow": return sum(line_height(v, l, None)[0] for l in v.lines) + v.line_gap * max(0, len(v.lines) - 1)
    if k in ("Column", "Layer", "Scroll"): return sum(own(c) for c in cs) + v.gap * max(0, len(cs) - 1)
    if k == "Box":
        told = others(v, 1)
        return max((c.limit_y(0) if told and asks(c, "cell")[1][0] == "fr" else own(c) for c in cs), default=0)
    if k == "Grid":
        return grid_rows(v, None)[1]
    if k == "Custom":
        h = run(v, S, 1e9)[1]
        v.unbounded = h >= 5e8
        return max((own(c) for c in cs if not c.hidden), default=0) if v.unbounded else h
    if k == "Icon": return v.d["picture"][1]
    return 0
def own(c, S=None):
    Y = asks(c, main_axis(c.parent))[1]
    return c.limit_y(Y[1] if Y[0] == "px" else H(c), S)
def upright(c, p):
    Y = asks(c, main_axis(p))[1]
    if Y[0] == "fr": return "stretched"
    if Y[0] == "auto" and holds_scroll(c) and c.align_self is None and c.max_height is None: return "stretched"
    a = ALIGN[c.align_self or p.align][1]
    if a == "stretched" and Y[0] != "auto": return "top"
    if a == "baseline" and Y[0] == "%": return "top"
    return a
def given_by_itself(c): return asks(c, main_axis(c.parent))[1][0] in ("px", "width")
def own_baseline(c):
    arrange(c, own(c), given_by_itself(c))
    return baseline(c)
def line_height(p, cs, S):
    A = B = -INF
    h = 0
    for c in cs:
        Y = asks(c, main_axis(p))[1]
        if upright(c, p) == "baseline":
            b = own_baseline(c)
            A, B = max(A, b), max(B, own(c, S) - b)
        else:
            h = max(h, c.limit_y(Y[1] * S, S) if Y[0] == "%" and S is not None else own(c, S))
    return max(h, A + B), A
def spread(j, f, k):
    if f <= 0 or k == 0 or j == "Start": return 0, 0
    return {"Center": (f / 2, 0), "End": (f, 0), "Between": (0, f / (k - 1) if k > 1 else 0),
            "Around": (f / (2 * k), f / k), "Evenly": (f / (k + 1), f / (k + 1))}[j]

def baseline(v):
    bottom = v.border_top + max(v.h - v.border_y, v.pad_y)
    if v.kind in ("Text", "TextInput") and v.d["words"]:
        line = v.lead_y + v.d["ascent"]
        if v.kind == "Text": return line
        if v.d["one_line"] is not None: return min(line, bottom)
        return line + (v.h - natural_height(v) - v.inset_y) / 2
    if v.kind in ("Text", "TextInput"): return v.h
    if v.kind == "Scroll" and not v.children: return bottom
    if not v.children or v.kind == "Custom": return v.h
    first = v.children
    if v.kind == "Flow": first = v.lines[0]
    if v.kind == "Grid": first = [c for c in v.children if c.row == 0]
    c = v.children[0]
    if v.kind in ("Row", "Flow", "Grid") or (v.kind == "Scroll" and v.axis == "h"):
        c = next((c for c in first if upright(c, v) == "baseline"), c)
    b = c.box[1] + baseline(c)
    if v.kind == "Scroll": b = max(min(b, bottom), v.border_top)
    return b

def arrange(v, h, given):
    v.h = h
    k, cs = v.kind, v.children
    W, S = max(0, v.w - v.inset_x), max(0, h - v.inset_y)
    if k == "Scroll": given = True
    def put(c, x, y, ch, g):
        c.box = (v.lead_x + x, v.lead_y + y, c.w, ch)
        arrange(c, ch, g)
    if k in ("Row", "Flow") or (k == "Scroll" and v.axis == "h"):
        top = 0
        for line in (v.lines if k == "Flow" else [cs]):
            lh, A = line_height(v, line, S if given else None)
            if k != "Flow": lh = S
            a, d = spread(v.justify, W - sum(c.w for c in line) - v.gap * max(0, len(line) - 1), len(line))
            x = a
            for c in line:
                Y, place = asks(c, "h")[1], upright(c, v)
                part_of = S if given else None
                if place == "stretched": ch, g = c.limit_y(lh, part_of), True
                elif Y[0] == "%" and given: ch, g = c.limit_y(Y[1] * S, S), True
                else: ch, g = own(c, part_of), given_by_itself(c)
                if place == "baseline": y = A - own_baseline(c)
                else:
                    free = max(0, lh - ch) if k == "Scroll" else lh - ch
                    y = {"middle": free / 2, "bottom": free}.get(place, 0)
                put(c, x, y, ch, g)
                x += c.w + v.gap + d
            top0 = top
            for c in line: c.box = (c.box[0], c.box[1] + top0, c.box[2], c.box[3])
            top += lh + v.line_gap
    elif k in ("Column", "Layer", "Scroll"):
        items = []
        for c in cs:
            Y, _ = asks(c, "v")[1:]
            part_of = S if given else None
            M = limit_height(c, c.max_height, part_of)
            if M is None: M = INF
            short = cut_short(c) and k != "Scroll"
            q = 0 if short or c.kind == "Icon" else min(H(c), M)
            if short and c.d["one_line"] is not None and not c.uses_height: q = min(c.d["one_line"] + c.inset_y, M)
            t = Y[0]
            if t == "px": b, m, g, s = Y[1], 0, 0, False
            elif t == "%" and given: b, m, g, s = Y[1] * S, 0, 0, False
            elif t in ("%", "width"): b, m, g, s = H(c), 0, 0, False
            elif t in ("auto", "hug"): b, m, g, s = H(c), q, 0, short
            else: b, m, g, s = 0 if given else H(c), q, Y[1], k != "Scroll"
            least = limit_height(c, c.min_height, part_of)
            if t == "fr" and k == "Scroll" and least is not None: b = H(c)
            if least is not None: m = least
            items.append(dict(b=b, e=c.frame_y, m=m, M=M, g=g, shrinks=s))
        gaps = v.gap * max(0, len(cs) - 1)
        hs = share(S - gaps, items)
        a, d = spread(v.justify, S - gaps - sum(hs), len(cs))
        y = a
        for c, ch in zip(cs, hs):
            free = max(0, W - c.w) if k == "Scroll" else W - c.w
            x = {"middle": free / 2, "end": free}.get(side(c, v), 0)
            put(c, x, y, ch, given or given_by_itself(c))
            y += ch + v.gap + d
    elif k == "Box":
        for c in cs: cell(c, v, (0, 0, W, S), 0, put)
    elif k == "Grid":
        rows, _ = grid_rows(v, S)
        free, more = S - all_of(rows, v.line_gap), range(len(v.d["rows"]), len(rows))
        if free > 0 and v.align == "Stretch":
            for r in more: rows[r] += free / len(more)
        cols = v.cols_sizes
        for c in cs:
            at = (sum(cols[:c.col]) + v.gap * c.col, sum(rows[:c.row]) + v.line_gap * c.row,
                  span(cols, c.col, c.cols, v.gap), span(rows, c.row, c.rows, v.line_gap))
            cell(c, v, at, v.moves[c], put)
    elif k == "Custom":
        own_height = natural_height(v) + v.inset_y
        run(v, W, S if h != own_height or v.unbounded else 1e9)
        for c in cs:
            if not c.hidden: arrange(c, c.box[3], c.given)

def cell(c, p, at, move, put):
    Y, place = asks(c, "cell")[1], upright(c, p)
    if Y[0] == "%": ch, g = c.limit_y(Y[1] * at[3], at[3]), True
    elif place == "stretched": ch, g = c.limit_y(at[3], at[3]), True
    else: ch, g = own(c, at[3]), given_by_itself(c)
    a, b = side(c, p), ALIGN[c.align_self or p.align][1]
    if p.kind == "Box" and (c.align_self or p.align) in ("Start", "End"): b = "middle"
    x = {"middle": (at[2] - c.w) / 2, "end": at[2] - c.w}.get(a, 0)
    y = 0 if place == "stretched" and Y[0] == "auto" else {"middle": (at[3] - ch) / 2, "bottom": at[3] - ch}.get(b, 0)
    put(c, at[0] + x, at[1] + y + move, ch, g)

# Grid
def span(sizes, first, count, gap): return sum(sizes[first:first + count]) + gap * (count - 1)
def all_of(sizes, gap): return sum(sizes) + gap * max(0, len(sizes) - 1)
def fits(v): return v.d["columns"][0] in ("fit", "fill")
def fill_cells(v, k):
    taken, row, col = set(), 0, 0
    for c in v.children:
        s = k if c.d["column_span"] == "all" else max(1, c.d["column_span"])
        s = (k if s > 1 else 1) if fits(v) else min(s, k)
        r = max(1, c.d["row_span"])
        while True:
            if k - col < s: row, col = row + 1, 0; continue
            hit = [x for x in range(col, col + s) if (row, x) in taken]
            if not hit: break
            col = hit[-1] + 1
        c.row, c.col, c.rows, c.cols = row, col, r, s
        taken |= {(y, x) for y in range(row, row + r) for x in range(col, col + s)}
        col += s
def widen(sizes, hugs, needs, gap):
    """needs: (first, count, (given, least, natural))"""
    settled = [False] * len(sizes)
    for f, n, need in needs:
        if n == 1 and hugs[f]: sizes[f] = max(sizes[f], need[2]); settled[f] = True
    for s in range(2, 1 + max((n for _, n, _ in needs), default=0)):
        group = [x for x in needs if x[1] == s and any(hugs[x[0]:x[0] + s])]
        for step in range(3):
            extra = [0] * len(sizes)
            for f, n, need in group:
                r = need[step] - span(sizes, f, n, gap)
                if r <= 0: continue
                ts = [t for t in range(f, f + n) if hugs[t] and not settled[t]] or [t for t in range(f, f + n) if hugs[t]]
                for t in ts: extra[t] = max(extra[t], r / len(ts))
            for t in range(len(sizes)): sizes[t] += extra[t]
        for f, n, _ in group:
            for t in range(f, f + n): settled[t] = True
def size_tracks(tracks, needs, gap, S):
    """The size of each track, and that of all of them for the content alone. Without S, those with a weight are 0."""
    sizes = [e[1] if e[0] == "px" else 0 for e in tracks]
    hugs = [e[0] not in ("px", "fr") for e in tracks]
    weights = [e[1] if e[0] == "fr" else 0 for e in tracks]
    def weighs(first, count): return any(e[0] == "fr" for e in tracks[first:first + count])
    widen(sizes, hugs, [x for x in needs if not weighs(x[0], x[1])], gap)
    W = sum(weights)
    u = max([0] + [(x[2][2] - span(sizes, x[0], x[1], gap)) / max(sum(weights[x[0]:x[0] + x[1]]), 1) for x in needs if weighs(x[0], x[1])])
    content = all_of(sizes, gap) + u * W
    if S is not None:
        f = max(0, S - all_of(sizes, gap))
        sizes = [f * w / max(W, 1) if e[0] == "fr" else s for s, w, e in zip(sizes, weights, tracks)]
    return sizes, content
def grid_columns(v, S):
    t, a, *most = v.d["columns"]
    if t == "count": tracks = [["fr", 1]] * max(a, 1)
    elif t == "list": tracks = a or [["fr", 1]]
    else:
        k = 1
        if S is not None:
            m = min(max(a, 1), max(S, 1))
            k = max(1, math.floor((S + v.gap + SLACK) / (m + v.gap)))
            if most[0] > 0: k = min(k, most[0])
        tracks = [["fr", 1]] * k
    fill_cells(v, len(tracks))
    if t == "fill": tracks = tracks[:max((c.col + c.cols for c in v.children), default=1)]
    needs = []
    for c in v.children:
        X = asks(c, "cell")[0]
        n, l = counts(c, v)
        needs.append((c.col, c.cols, (l if X[0] == "px" else max(least_set(c, least_content(c)), c.frame_x), l, n)))
    return size_tracks(tracks, needs, v.gap, S)
def grid_content(v):
    sizes, content = grid_columns(v, None)
    L = all_of(sizes, v.gap)
    if fits(v): L = max([L] + [cell_least(c, asks(c, "cell")[0], counts(c, v)[1], least_content(c)) for c in v.children])
    return content, L
def grid_rows(v, S):
    n = max((c.row + c.rows for c in v.children), default=0)
    tracks = v.d["rows"] + [["hug"]] * (n - len(v.d["rows"]))
    base = {c: own_baseline(c) for c in v.children if upright(c, v) == "baseline"}
    v.moves = {c: max(b for d, b in base.items() if d.row == c.row) - base[c] if c in base else 0 for c in v.children}
    needs = []
    for c in v.children:
        Y = asks(c, "cell")[1]
        a = own(c) + v.moves[c]
        needs.append((c.row, c.rows, (a if Y[0] == "px" else max(limit_height(c, c.min_height) or 0, c.frame_y) + v.moves[c], a, a)))
    return size_tracks(tracks, needs, v.line_gap, S)

# Programs
def run(v, W, S):
    cs = v.children
    for c in cs: c.hidden = True
    def natural(c): return counts(c, v)[0]
    def measure(c, w=None):
        give_width(c, c.limit_x(natural(c) if w is None else w, NATURAL, NL(c, *asks(c, "none"), "none")))
        return c.w, own(c)
    def place(c, x, y, w=None, h=None):
        a, b = measure(c, w)
        if h is not None: b = c.limit_y(h)
        c.hidden, c.box, c.given = False, (v.lead_x + x, v.lead_y + y, a, b), h is not None or given_by_itself(c)
        return a, b
    p = v.d["program"]
    if p == "Whole":
        if cs: place(cs[0], 0, 0, W, S)
        out = (W, S)
    elif p == "Masonry":
        col = (W - 12) / 3
        hs = [0, 0, 0]
        for c in cs:
            i = hs.index(min(hs))
            hs[i] += place(c, (col + 6) * i, hs[i], col)[1] + 6
        out = (W, max(max(hs) - 6, 0))
    elif p == "Overlap":
        x = end = h = 0
        for c in cs:
            a, b = place(c, x, 0)
            end, x, h = x + a, x + a * 0.75, max(h, b)
        out = (end, h)
    elif p == "Stack":
        a0 = b0 = 0
        for c in cs:
            a, b = place(c, 0, b0, min(W, natural(c) + 7))
            a0, b0 = max(a0, a), b0 + b
        out = (a0, b0)
    else:
        at = 0
        for c in cs[::2]:
            w = min(natural(c), W)
            place(c, at, at, w, measure(c, w)[1] + 3)
            at += 5
        out = (min(W, 200), at + 40)
    for c in cs:
        if c.hidden: c.box = (0, 0, 0, 0)
    return max(0, out[0]), max(0, out[1])

def check(line):
    d = json.loads(line)
    vs = [View(n, d) for n in d["nodes"]]
    root = View(dict(d["nodes"][0], kind="Column", width=["px", d["window"][0]], height=["px", d["window"][1]], min_width=None, max_width=None,
                min_height=None, max_height=None, uses_width=False, uses_height=False, fill=0, aspect=0, pad=[0] * 4, border=[0] * 4, gap=0, line_gap=None, align=None, align_self=None, justify="Start"), d)
    root.children, vs[0].parent, root.parent = [vs[0]], root, None
    for v in vs:
        v.children = [vs[c] for c in v.d["children"]]
        for c in v.children: c.parent = v
    root.kind = "Column"
    give_width(root, d["window"][0])
    arrange(root, d["window"][1], True)
    def inside(v): return [v] + [x for c in v.children for x in inside(c)]
    def walk(v, W):
        x, y, w, h = v.box
        if d["rtl"] and not v.hidden: x = W - x - w
        r = v.d["rect"]
        if v.hidden != v.d["hidden"]: return [(v, "hidden")]
        if v.hidden: return [(c, (0, 0, 0, 0), c.d["rect"]) for c in inside(v) if any(c.d["rect"])]
        bad = [(v, (x, y, w, h), r)] if any(abs(a - b) > 0.02 for a, b in zip((x, y, w, h), r)) else []
        for c in v.children: bad += walk(c, w)
        return bad
    return d, vs, walk(vs[0], d["window"][0])
