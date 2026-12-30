#!/usr/bin/env python3
"""Makes random programs with the log that the executable model of the specification gives for them.

    python3 crates/mosaic_interp/tests/random_programs.py FIRST COUNT [MOST_BYTES] [--heights] > programs.txt
    PROGRAMS=programs.txt cargo test -p mosaic_interp --test random_programs

`random_programs.txt` is made with `0 40 8000`, then `1000632 1`, where a height changes that nobody uses, and then `0 20 8000 --heights`, whose
programs use `self.height` in about half of the places where the others use `self.width`. What a component shows has no say in a height
that it uses, so its root view gets one from its state, with room for all that is in it. Each program is made once as data, and turned both into source and into what
`spec/model/turns.py` runs. Everything random is decided before it runs. `random_programs.rs` compares what the interpreter prints.
"""

import random
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[3] / "spec" / "model"))

from turns import All, Call, Comp, For, If, Impl, Load, Machine, Node, Provide, SceneNode, Slot, Use  # noqa: E402

DEEPEST = 2
SIDES = ("width", "height")
WINDOW = (1280, 100000)
HEIGHT = "height: {}px + 10px * a, "


def least_height(depth):
    """Of a component with so many others inside of each other in it."""
    return 600 * 10**depth


class TooLong(Exception):
    """The model needs minutes for some programs that go on and on without time passing."""


class TooHigh(Exception):
    """What is in a component is higher than that, so it would lie over the view below."""


class Model(Machine):
    """The model finds out by looking at Python code whether something needs a size. Here it is known."""

    def needs_size(self, i, code, seen=()):
        return getattr(code, "sized", False)

    def find(self, frame, name):
        return getattr(frame.inst, name) if name in SIDES else super().find(frame, name)

    def uses_size(self, comp):
        return getattr(comp, "sides", ())

    def layout(self):
        super().layout()

        def high(x):
            return sum(i.size[1] if isinstance(i, SceneNode) else high(i) for i in x.contents)

        if any(high(node) > node.size[1] for w in self.windows for node in self.all_nodes(w)):
            raise TooHigh

    def turn(self, cause):
        self.turns = getattr(self, "turns", 0) + 1
        if self.turns > 3000:
            raise TooLong
        super().turn(cause)


# Expressions: ("n", 3), ("cell", "a"), ("sum", "a", "b", 1). Conditions: ("more", "a", 1).


def cell_text(name):
    if name in SIDES:
        return f"${{{cell_source(name)}}}"
    return {"shared.v": "${shared.v}", "load": "${show(load)}"}.get(name, f"${name}")


def cell_source(name):
    return f"(self.{name} / 1px).round()" if name in SIDES else name


def read(x, name):
    if name == "shared.v":
        return x.use("shared").v
    value = getattr(x, name)
    if name == "load":
        return value if value == "loading" else f"ready {value[1]}"
    return int(value) if name in SIDES else value


def expr_source(e):
    match e:
        case ("n", n):
            return str(n)
        case ("cell", name):
            return cell_source(name)
        case ("sum", a, b, n):
            return f"({cell_source(a)} + {cell_source(b)} + {n}) % 4"
        case ("more", a, n):
            return f"{cell_source(a)} > {n}"


def value(x, e):
    match e:
        case ("n", n):
            return n
        case ("cell", name):
            return read(x, name)
        case ("sum", a, b, n):
            return (read(x, a) + read(x, b) + n) % 4
        case ("more", a, n):
            return read(x, a) > n


def cells_of(e):
    return {"n": lambda: [], "cell": lambda: [e[1]], "sum": lambda: [e[1], e[2]], "more": lambda: [e[1]]}[e[0]]()


class Component:
    """A component as data, and both things that it becomes."""

    def __init__(self, maker, depth):
        self.rng, self.maker, self.depth = maker.rng, maker, depth
        self.inner = Component(maker, depth - 1) if depth else None
        rng = self.rng
        self.name = f"C{depth}"
        self.state = {name: rng.randrange(3) for name in "ab"}
        size = ("sum", maker.side(), "a", 0)
        self.computed = {"c": rng.choice([("sum", "a", "p", 1), ("sum", "b", "p", 0), size])}
        self.sized_c = self.computed["c"] == size
        # Functions call only those after them.
        self.funcs = [None] * 5
        for i in reversed(range(5)):
            self.funcs[i] = (i % 2 == 1, self.body(is_async=i % 2 == 1, after=i))
        self.load = (rng.choice([1, 3]), rng.choice("ab"))
        self.watches = [(self.watched(), self.body(rng.random() < 0.5)) for _ in range(rng.choice([0, 0, 1, 1, 2]))]
        self.mounts = [self.body(rng.random() < 0.5, is_mount=True) for _ in range(rng.choice([0, 0, 1, 2]))]
        self.told = [("set", rng.choice("ab"), ("cell", "v"))] + self.body(False, most=1)
        self.pad = rng.choice([("cell", "a"), ("cell", "b"), ("n", 1)])
        self.view = self.parts()
        self.bye = self.body(False) if rng.random() < 0.3 else None

    def number(self):
        return ("n", self.rng.randrange(4))

    def cell(self, items=()):
        return self.rng.choice([*"aabbpc", *items])

    def watched(self):
        return self.rng.choice([("cell", "a"), ("sum", "p", "b", 0), ("cell", "c"), ("cell", "shared.v"), ("cell", self.maker.side()), ("cell", "load")])

    def expr(self, items=()):
        return self.rng.choice([self.number(), self.number(), ("cell", self.cell(items)), ("sum", self.cell(items), self.cell(items), self.rng.randrange(3))])

    def label(self):
        self.maker.labels += 1
        return f"L{self.maker.labels}"

    # Code

    def body(self, is_async, after=-1, is_mount=False, most=3, items=()):
        return [self.statement(is_async, after, is_mount, items) for _ in range(self.rng.randint(1, most))]

    def statement(self, is_async, after, is_mount, items):
        rng = self.rng
        kinds = ["set"] * 3 + ["print"] * 3 + ["emit", "put", "reload", "if"]
        kinds += ["call"] * (after < 4) + ["spawn"] * (after < 3)
        if is_async:
            kinds += ["sleep"] * 3 + ["both", "defer"] + ["await"] * (after < 3)
        elif is_mount:
            kinds += ["defer"]
        match rng.choice(kinds):
            case "set":
                return ("set", rng.choice("ab"), self.expr(items))
            case "print":
                return ("print", self.label(), rng.sample(["a", "b", "p", "c", "shared.v", self.maker.side(), "load", *items], 2))
            case "emit":
                return ("emit", self.expr(items))
            case "put":
                return ("put", self.expr(items))
            case "reload":
                return ("reload",)
            case "if":
                inner = [self.statement(is_async, after, False, items) for _ in range(rng.randint(1, 2))]
                return ("if", ("more", self.cell(items), rng.randrange(3)), [s for s in inner if s[0] != "defer"] or [("reload",)])
            case "call":
                return ("call", rng.choice([i for i in range(0, 5, 2) if i > after]))
            case "spawn" | "await" as kind:
                return (kind, rng.choice([i for i in range(1, 5, 2) if i > after]))
            case "sleep":
                return ("sleep", rng.randrange(4) * 10)
            case "both":
                return ("both", self.label(), rng.randrange(3) * 10, rng.randrange(3) * 10)
            case "defer":
                return ("defer", self.label(), ("set", rng.choice("ab"), self.number()) if rng.random() < 0.3 else None)

    def facts(self, body, seen=frozenset()):
        """What a body can read and write, with the functions that it calls."""
        reads, writes = [], []
        for s in body:
            match s:
                case ("set", name, e):
                    reads += cells_of(e)
                    writes.append(name)
                case ("print", _, cells):
                    reads += cells
                case ("emit", e) | ("put", e):
                    reads += cells_of(e)
                case ("if", cond, inner):
                    more = self.facts(inner, seen)
                    reads += cells_of(cond) + more[0]
                    writes += more[1]
                case ("call" | "spawn" | "await", i):
                    if i not in seen:
                        more = self.facts(self.funcs[i][1], seen | {i})
                        reads += more[0]
                        writes += more[1]
                case ("defer", _, change) if change:
                    writes.append(change[1])
        return reads, writes

    def needs_size(self, cells):
        return "width" in cells or "height" in cells or self.sized_c and "c" in cells

    def source(self, body, indent):
        lines = []
        for s in body:
            match s:
                case ("set", name, e):
                    lines.append(f"{name} = {expr_source(e)}")
                case ("print", label, cells):
                    lines.append(f'print("{label} {" ".join(map(cell_text, cells))}")')
                case ("emit", e):
                    lines.append(f"told({expr_source(e)})")
                case ("put", e):
                    lines.append(f"shared.put({expr_source(e)})")
                case ("reload",):
                    lines.append("load.reload()")
                case ("if", cond, inner):
                    lines += [f"if {expr_source(cond)} {{", *self.source(inner, "  "), "}"]
                case ("call" | "spawn", i):
                    lines.append(f"f{i}()")
                case ("await", i):
                    lines.append(f"await f{i}()")
                case ("sleep", ms):
                    lines.append(f"await clock.sleep({ms}ms)")
                case ("both", label, one, two):
                    lines.append(f'await (rest("{label} one", {one}ms), rest("{label} two", {two}ms))')
                case ("defer", label, change):
                    lines.append(f'defer print("{label} deferred")')
                    if change:
                        lines.append(f"defer {{ {change[1]} = {expr_source(change[2])} }}")
        return [indent + line for line in lines]

    def now(self, x, s):
        match s:
            case ("set", name, e):
                x.set(**{name: value(x, e)})
            case ("print", label, cells):
                x.log(f"{label} {' '.join(str(read(x, c)) for c in cells)}")
            case ("emit", e):
                x.emit("told", value(x, e))
            case ("put", e):
                x.use("shared").put(value(x, e))
            case ("reload",):
                x.reload("load")
            case ("call", i):
                for s in self.funcs[i][1]:
                    self.now(x, s)
            case ("spawn", i):
                x.spawn(self.later(x, self.funcs[i][1]))
            case ("if", cond, inner):
                if value(x, cond):
                    for s in inner:
                        self.now(x, s)

    def later(self, x, body, is_mount=False):
        """The same for code that can wait."""
        for at, s in enumerate(body):
            match s:
                case ("sleep", ms):
                    yield x.use("clock").sleep(ms)
                case ("both", label, one, two):
                    yield All(self.rest(x, f"{label} one", one), self.rest(x, f"{label} two", two))
                case ("await", i):
                    yield Call(self.later(x, self.funcs[i][1]))
                case ("if", cond, inner):
                    if value(x, cond):
                        yield from self.later(x, inner)
                case ("defer", label, change):

                    def last(label=label, change=change):
                        if change:
                            self.now(x, change)
                        x.log(f"{label} deferred")

                    if is_mount:
                        # Two of them in the program, but in the same order.
                        x.defer_in_mount(last)
                    else:
                        try:
                            yield from self.later(x, body[at + 1 :])
                        finally:
                            last()
                        return
                case _:
                    self.now(x, s)

    def rest(self, x, label, ms):
        yield x.use("clock").sleep(ms)
        x.log(label)

    def code(self, body, is_mount=False):
        """A handler or another body for the model."""
        waits = any(s[0] in ("sleep", "both", "await", "defer") or s[0] == "if" and self.can_wait(s[2]) for s in body)
        if waits:
            return lambda x, *args: self.later(x, body, is_mount)
        return lambda x, *args: [self.now(x, s) for s in body] and None

    def can_wait(self, body):
        return any(s[0] in ("sleep", "both", "await", "defer") or s[0] == "if" and self.can_wait(s[2]) for s in body)

    # Views

    def parts(self, depth=0, items=()):
        rng = self.rng
        shown = rng.sample(["a", "b", "p", "c", "shared.v", self.maker.side(), "load", *items], 3)
        first = ("text", self.label(), shown, self.body(rng.random() < 0.4, items=items), None, None)
        if rng.random() < 0.2:
            first = (*first[:4], self.body(rng.random() < 0.4, items=items), None)
        if rng.random() < 0.2:
            first = (*first[:5], self.body(False, items=items))
        parts = [first]
        for _ in range(rng.choice([0, 1, 1, 2]) if depth else rng.randint(1, 3)):
            kinds = ["slot"] * (depth == 0) + ["leaf"]
            if depth < 2:
                kinds += ["if", "for", "provide", "let"]
            if self.inner:
                kinds += ["use"] * 4
            match rng.choice(kinds):
                case "slot" if ("slot",) not in parts:
                    parts.append(("slot",))
                case "leaf" | "slot":
                    parts.append(("leaf",))
                case "if":
                    cond = self.maker.limit(rng.randrange(1255, 1285), self.depth) if rng.random() < 0.3 else ("more", self.cell(items), rng.randrange(3))
                    parts.append(("if", cond, self.parts(depth + 1, items), self.parts(depth + 1, items) if rng.random() < 0.5 else []))
                case "let":
                    parts.append(("let", self.parts(depth + 1, (*items, f"v{depth}")), f"v{depth}"))
                case "for":
                    name = f"i{depth}"
                    parts.append(("for", self.cell(items), self.cell(items), rng.random() < 0.5, name, self.parts(depth + 1, (*items, name))))
                case "provide":
                    parts.append(("provide", self.parts(depth + 1, items)))
                case "use":
                    children = self.parts(2, items) if rng.random() < 0.5 else None
                    parts.append(("use", self.expr(items), children))
        return parts

    def view_source(self, parts, indent):
        lines = []
        for part in parts:
            match part:
                case ("text", label, cells, click, appear, bye):
                    lines.append(f'Text("{label} {" ".join(map(cell_text, cells))}"{self.maker.height_source}, on click {{')
                    lines += self.source(click, "  ")
                    for event, body in (("appear", appear), ("disappear", bye)):
                        if body:
                            lines += [f"}}, on {event} {{", *self.source(body, "  ")]
                    lines.append("})")
                case ("slot",):
                    lines.append("children")
                case ("leaf",):
                    lines.append("Leaf()")
                case ("if", cond, then, other):
                    lines += [f"if {expr_source(cond)} {{", *self.view_source(then, "  ")]
                    if other:
                        lines += ["} else {", *self.view_source(other, "  ")]
                    lines.append("}")
                case ("let", inner, name):
                    lines += [f"if let {name} = load.value {{", *self.view_source(inner, "  "), "}"]
                case ("for", a, b, has_key, name, inner):
                    key = f" key {name}" if has_key else ""
                    lines += [f"for {name} in numbers({cell_source(a)}, {cell_source(b)}){key} {{", *self.view_source(inner, "  "), "}"]
                case ("provide", inner):
                    lines += ["provide shared = Other() {", *self.view_source(inner, "  "), "}"]
                case ("use", p, children):
                    lines += [f"{self.inner.name}(p: {expr_source(p)}, on told(v) {{", *self.source(self.told, "  ")]
                    lines += ["})"] if children is None else ["}) {", *self.view_source(children, "  "), "}"]
        return [indent + line for line in lines]

    def sized(self, code, cells):
        code.sized = self.needs_size(cells)
        return code

    def view_model(self, parts):
        made = []
        for part in parts:
            match part:
                case ("text", label, cells, click, appear, bye):
                    on = {"click": self.code(click)}
                    if appear:
                        on["appear"] = self.code(appear)
                    if bye:
                        on["disappear"] = self.code(bye)
                    show = lambda x, label=label, cells=cells: f"{label} {' '.join(str(read(x, c)) for c in cells)}"
                    made.append(Node("text", {"text": show, **self.maker.height}, on=on))
                case ("slot",):
                    made.append(Slot(lambda x: x.children))
                case ("leaf",):
                    made.append(Use(self.maker.leaf))
                case ("if", cond, then, other):
                    code = self.sized(lambda x, cond=cond: value(x, cond), cells_of(cond))
                    made.append(If(code, self.view_model(then), self.view_model(other)))
                case ("let", inner, name):
                    made.append(If(Held(name), self.view_model(inner), name=name))
                case ("for", a, b, has_key, name, inner):
                    code = lambda x, a=a, b=b: [(read(x, a) + i) % 5 for i in range(read(x, b) % 4)]
                    made.append(For(self.sized(code, [a, b]), name, self.view_model(inner), key=(lambda i: i) if has_key else None))
                case ("provide", inner):
                    made.append(Provide("shared", Impl(self.maker.shared), self.view_model(inner)))
                case ("use", p, children):
                    props = {"p": self.sized(lambda x, p=p: value(x, p), cells_of(p)), "children": self.view_model(children or [])}
                    told = lambda x, v: self.hear(x, v)
                    made.append(Use(self.inner.model(), props, {"told": told}))
        return made

    def hear(self, x, v):
        x.set(**{self.told[0][1]: v})
        for s in self.told[1:]:
            self.now(x, s)

    def to_source(self):
        lines = [f"component {self.name} {{", "  property p: int", "  property children: View", "  event told?(v: int)", "  consume clock, shared"]
        lines += [f"  state {name} = {n}" for name, n in self.state.items()]
        lines += [f"  computed {name} = {expr_source(e)}" for name, e in self.computed.items()]
        lines += [f"  async computed load = fetch({self.load[1]})"]
        for watched, body in self.watches:
            lines += [f"  watch {'show(load)' if watched == ('cell', 'load') else expr_source(watched)} {{", *self.source(body, "    "), "  }"]
        for body in self.mounts:
            lines += ["  mount {", *self.source(body, "    "), "  }"]
        bye = [", on disappear {", *self.source(self.bye, "    "), "  }"] if self.bye else [""]
        height = HEIGHT.format(least_height(self.depth))
        lines += [f"  Column(width: 100%, {height}pad: 1px * {expr_source(self.pad)}{bye[0]}", *bye[1:-1]]
        lines[-1] += ") {" if len(bye) == 1 else ""
        if len(bye) > 1:
            lines.append("  }) {")
        lines += [*self.view_source(self.view, "    "), "  }"]
        for i, (is_async, body) in enumerate(self.funcs):
            lines += [f"  {'async ' if is_async else ''}func f{i}() {{", *self.source(body, "    "), "  }"]
        lines += ["  async func fetch(n: int) -> int {", f"    await f{self.load[0]}()", "    return n + 1", "  }"]
        lines += ["  async func rest(name: string, time: Duration) {", "    await clock.sleep(time)", "    print(name)", "  }", "}"]
        text = "\n".join(lines)
        return text.replace(height, height * ("self.height" in text))

    def model(self):
        if hasattr(self, "made"):
            return self.made
        reads, writes = self.facts([("spawn", self.load[0])])
        # A computed value is an input itself, but if the call can write what it is made from, the cells that it names count in its place.
        named = []
        for cell in [self.load[1], *reads]:
            made_from = cells_of(self.computed[cell]) if cell in self.computed else []
            named += made_from if set(made_from) & set(writes) else [cell]
        inputs = dict.fromkeys(cell for cell in named if cell not in writes)
        computed = {name: self.sized(lambda x, e=e: value(x, e), cells_of(e)) for name, e in self.computed.items()}

        def fetch(x):
            n = getattr(x, self.load[1])

            def run():
                yield Call(self.later(x, self.funcs[self.load[0]][1]))
                return n + 1

            return run()

        source = self.to_source()
        sides = {side for side in SIDES if f"self.{side}" in source}
        height = {"height": lambda x: least_height(self.depth) + 10 * x.a} if "height" in sides else {}
        self.made = Comp(
            self.name,
            uses=("clock", "shared"),
            props={"p": 0, "children": []},
            state=self.state,
            computed=computed,
            loads={"load": Load(tuple(inputs), self.sized(fetch, inputs))},
            watches=[(self.sized(lambda x, e=e: value(x, e), cells_of(e)), self.code(body)) for e, body in self.watches],
            mounts=[self.code(body, is_mount=True) for body in self.mounts],
            view=[Node("box", {"pad": lambda x: value(x, self.pad), **height}, self.view_model(self.view), {"disappear": self.code(self.bye)} if self.bye else {})],
        )
        self.made.sides = sides
        return self.made


class Held:
    """`load.value`, which binds a name. It is never 0, because that is `False` in Python."""

    sized = False

    def __init__(self, name):
        self.name = name

    def __call__(self, x):
        return getattr(x, "load.value")


class Maker:
    def __init__(self, seed, heights=False):
        self.rng, self.labels = random.Random(seed), 0
        # Of its own, so that a program is otherwise the same with and without.
        self.sides = random.Random(f"heights {seed}") if heights else None
        self.height, self.height_source = ({"height": 10}, ", height: 10px") if heights else ({}, "")
        self.shared = Comp("shared", state={"v": 0}, funcs={"put": lambda x, v: x.set(v=v)})
        shown = lambda x: f"leaf {x.use('shared').v}"
        bye = lambda x: x.use("shared").put(1)
        self.leaf = Comp("Leaf", uses=("shared",), view=[Node("text", {"text": shown, **self.height}, on={"disappear": bye})])
        self.top = Component(self, DEEPEST)
        self.steps = []
        for _ in range(6):
            what = self.rng.random()
            self.steps.append(("click", self.rng.randrange(20)) if what < 0.6 else ("advance", self.rng.randrange(30)))

    def side(self):
        """The side of the size that is used next."""
        return self.sides.choice(SIDES) if self.sides else "width"

    def limit(self, width, depth):
        if self.side() == "width":
            return ("more", "width", width)
        return ("more", "height", least_height(depth) + self.sides.randrange(-5, 35))

    def source(self):
        comps, comp = [], self.top
        while comp:
            comps.append(comp.to_source())
            comp = comp.inner
        library = LIBRARY.replace('"leaf ${shared.v}"', f'"leaf ${{shared.v}}"{self.height_source}')
        lines = ["import std.test.{Found, TestClock}", "", library, *comps, f"component App {{ {self.top.name}(p: 0) }}", 'test "random" {', "  let clock = TestClock()"]
        lines += [f"  let view = render App() with {{ clock }} at ({WINDOW[0]}px, {WINDOW[1]}px)", "  print(view.text)"]
        for what, n in self.steps:
            lines.append(f"  click(view.find_all(.button), {n})" if what == "click" else f"  clock.advance({n}ms)")
            lines += ['  print("--")', "  print(view.text)"]
        return "\n".join([*lines, "}"])

    def log(self):
        m = Model({"shared": self.shared})
        m.window.set(WINDOW[0])
        m.window_height.set(WINDOW[1])
        m.open(Comp("App", view=[Use(self.top.model(), {"p": 0})]), provide={"clock": m.clock.impl()})
        m.run()

        def nodes():
            return [n for w in m.windows for n in m.all_nodes(w)]

        def look():
            if not m.stopped:
                m.trace.extend(n.values["text"] for n in nodes() if n.decl.kind == "text")

        look()
        for what, n in self.steps:
            if m.stopped:
                break
            if what == "click":
                able = [n for n in nodes() if "click" in n.decl.on]
                if able:
                    m.event(able[n % len(able)], "click")
                    m.run()
            else:
                m.clock.advance(n)
            if not m.stopped:
                m.trace.append("--")
            look()
        if not m.stopped:
            m.end()
        return m.trace


LIBRARY = """service shared {
  state v: int = 0
  func put(n: int) { v = n }
}
service Other for shared {
  state v: int = 0
  func put(n: int) { v = n }
}
component Leaf {
  consume shared
  Text("leaf ${shared.v}", on disappear => shared.put(1))
}
func numbers(from: int, count: int) -> List<int> {
  var all: List<int> = []
  for i in 0..<(count % 4) { all.push((from + i) % 5) }
  return all
}
func show(load: Load<int, never>) -> string = match load {
  case .ready(n) => "ready $n"
  case _ => "loading"
}
func click(found: List<Found>, at: int) {
  if found.count > 0 { found[at % found.count].click() }
}"""


def main():
    numbers = [int(arg) for arg in sys.argv[1:] if arg != "--heights"]
    first, count, most = (*numbers, 10**9)[:3]
    heights = "--heights" in sys.argv
    for seed in range(first, first + count):
        made = Maker(seed, heights)
        try:
            log = "\n".join(made.log())
        except (TooLong, TooHigh) as problem:
            print(f"{seed}: {type(problem).__name__}", file=sys.stderr)
            continue
        text = f"=== {seed}{' --heights' * heights}\n{made.source()}\n/* log\n{log}\n*/"
        if len(text) < most:
            print(text)


if __name__ == "__main__":
    main()
