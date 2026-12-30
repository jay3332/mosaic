#!/usr/bin/env python3
"""Random programs, and what the specification's model says that they do: `python3 order.py [number] [seed] [size]` writes them to standard output. order.json is what it
writes without arguments; with a size of 20000 the programs are larger. It writes one after the other, so look whether the last line ends in `]]`
before you keep the file: on a slow computer, a hundred take four minutes. Before that, the scenarios of the specification run on the model that is here.

A program is a list of components, of which one can use those behind it. Everything in it is a number. `order.page.js` runs the same programs on the runtime, and
compares every effect: what is made, removed, watched, mounted, awaited, dropped, and which values are seen on the way.

Most programs have a list in a service, which all components see. Some of these stand for one item each, whose position is `p0`, and are only shown while there is one.
What they watch and load has no value when the item has gone: that is put off until the views are updated.
"""

import json
import math
import random
import sys
from itertools import count
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[4] / "spec" / "model"))
sys.dont_write_bytecode = True

from turns import All, Call, Cell, Comp, For, If, Instance, Join, Load, Machine, Node, Provide, SceneNode, Slot, Stop, Use, identical  # noqa: E402

# --------------------------------------------------------------------------------------------------------------------
# Making programs
# --------------------------------------------------------------------------------------------------------------------


class Maker:
    def __init__(self, seed):
        self.r, self.names, self.uses = random.Random(seed), 0, 0

    def chance(self, p):
        return self.r.random() < p

    def name(self, word):
        self.names += 1
        return f"{word}{self.names}"

    def expression(self, most=5):
        """[modulus, constant, name, factor, …]"""
        names = self.r.sample(self.cells, min(len(self.cells), self.r.choice([1, 1, 1, 2, 2, 3])))
        return [self.r.randint(2, most), self.r.randint(0, 3), *(x for n in names for x in (n, self.r.randint(1, 3)))]

    def item(self, at):
        """A value that is only there while the shared list has an item at this position: the item, or a division by the number of items."""
        return ["at", at, self.shared] if self.chance(0.7) else ["/", self.expression(9), self.shared[0]]

    def is_there(self, at):
        return ["has", at, self.shared]

    def shorten(self):
        """Something to click that takes one from the shared number, from which the list is made. After 0 it is the largest."""
        m = self.shared[0][0]
        return ["node", self.name("n"), {"click": [["set", "g", [m, m - 1, "g", 1]], *self.action()]}, []]

    def action(self, waits=False, depth=0):
        out = [["log", self.name("e"), self.expression(9)]] if self.chance(0.8) else []
        for _ in range(self.r.choice([0, 1, 1, 2])):
            out.append(self.r.choices([
                lambda: ["set", self.r.choice([*self.comp["own"], *["g"] * self.comp["shared"]]), self.expression()],
                lambda: ["emit", self.r.randrange(2)],
                lambda: ["count", self.r.choice(self.comp["own"]), self.r.randint(2, 6)],
                lambda: ["start", self.action(True, 1)] if depth == 0 else ["log", self.name("e"), self.expression(9)],
            ], [4, 2, 2, 1])[0]())
        if waits:
            for _ in range(self.r.choice([1, 1, 1, 2])):
                out.insert(self.r.randint(0, len(out)), self.waiting(depth))
            if self.chance(0.5):
                out = [["defer", self.action(False, 1)], *out]
        elif self.chance(0.15) and depth == 0:
            return self.action(True, 1)
        return out

    def waiting(self, depth):
        kind = self.r.choice(["wait"] * 5 + ["call", "both", "both", "join", "join"] * (depth < 3))
        if kind == "wait":
            return ["wait", self.r.choice([0, 5, 10, 10, 25])]
        if kind == "both":
            return ["both", self.action(True, depth + 1), self.action(self.chance(0.7), depth + 1)]
        # `join` gives a task a name, of which each instance has two, and waits for the one with the other name if there is one.
        return [kind, self.action(True, depth + 1), *([self.r.randrange(2)] if kind == "join" else [])]

    def views(self, depth, slot):
        n = self.r.choice([1, 1, 2, 2, 3] if depth else [2, 3, 3, 4])
        return [self.view(depth, slot) for _ in range(n)]

    def view(self, depth, slot):
        kinds = ["text", "node"] if depth > 3 or self.uses > 12 else ["text", "node", "node", "if", "if", "if", "for", "for", "use", "use", "use", "provide"] + ["slot"] * 3 * slot
        kind = self.r.choice(kinds)
        if kind == "text":
            return ["text", self.expression(9)]
        if kind == "node":
            on = {e: self.action() for e, p in [("click", 0.35), ("appear", 0.15), ("disappear", 0.35)] if self.chance(p)}
            return ["node", self.name("n"), on, self.views(depth + 1, slot) if self.chance(0.4) and depth < 3 else []]
        if kind == "if":
            return ["if", self.expression(), self.views(depth + 1, slot), self.views(depth + 1, slot) if self.chance(0.5) else []]
        if kind == "for":
            items, name = [self.expression(6), self.r.randint(1, 3), self.r.randint(2, 7)], self.name("i")
            kept = self.cells
            self.cells = [*self.cells, name]
            body = self.views(depth + 1, slot)
            self.cells = kept
            return ["for", items, name, self.chance(0.7), body]
        if kind == "provide":
            return ["provide", self.expression(), self.views(depth + 1, slot)]
        if kind == "slot":
            return ["slot", self.expression() if self.chance(0.3) else None]
        later = self.count - self.index - 1
        if not later:
            return ["text", self.expression(9)]
        self.uses += 1
        which = self.r.randrange(self.index + 1, self.count)
        inside = [[self.action(), self.action()], self.views(depth + 1, slot) if self.chance(0.6) else None]
        if which not in self.items:
            return ["use", which, [self.expression(), self.expression()], *inside]
        if self.chance(0.6):
            name = self.name("i")
            return ["for", [self.shared[0], 1, 0], name, self.chance(0.7), [["use", which, [[9, 0, name, 1], self.expression()], *inside]]]
        at = [9, self.r.randrange(2)]
        return ["if", self.is_there(at), [["use", which, [at, self.expression()], *inside]], []]

    def looks_at_item(self, c):
        """What a component does with its item."""
        at = [9, 0, "p0", 1]
        if self.chance(0.6):
            c["computed"] = self.item(at)
        for _ in range(self.r.choice([0, 1, 1])):
            value = [9, 0, "d0", 1] if c["computed"] and self.chance(0.5) else self.item(at)
            c["watches"].insert(self.r.randint(0, len(c["watches"])), [value, self.action()])
        if c["load"] and self.chance(0.8):
            if c["computed"] and self.chance(0.7):
                # An input without a value, which the function may not need.
                value = ["if", self.is_there(at), [5, 1, "d0", 2], [4, 1, "p1", 1]]
                c["load"] = [["d0", *self.r.choice([[], ["p1"]])], c["load"][1], value, False]
            else:
                c["load"] = [["p0", "g"], c["load"][1], self.item(at), True]
        if self.chance(0.6):
            c["view"].insert(self.r.randint(0, len(c["view"])), ["text", [9, 0, "d0", 1] if c["computed"] and self.chance(0.5) else self.item(at)])

    def chooses(self, c):
        """The program remembers a position. One `watch` looks at the item there, and another one mends the position while there are items."""
        at = [9, 0, "s0", 1]
        c["state"][0] = 0
        watches = [[self.item(at), self.action()], [self.is_there(at), [["set", "s0", [2, 0]], *self.action()]]]
        c["watches"] += watches if self.chance(0.7) else watches[::-1]

    def program(self):
        self.count, comps = self.r.randint(2, 4), []
        # The shared list, whose length depends on the shared number, and the components that stand for one of its items.
        self.shared = self.chance(0.75) and [[self.r.randint(3, 5), 0, "g", 1], self.r.randint(1, 3), self.r.randint(4, 7)]
        self.items = {k for k in range(1, self.count) if self.shared and self.chance(0.6)}
        for self.index in range(self.count):
            self.uses = 0
            own = [f"s{k}" for k in range(self.r.randint(1, 3))]
            loads = self.r.choice([0, 0, 1])
            if self.index in self.items:
                loads = self.r.choice([0, 1, 1])
            given = ["p0", "p1", *own, *(["g"] if self.shared else [])]
            self.cells = [*given, *(["l0"] if loads else []), *(["c"] if self.chance(0.4) else [])]
            self.comp = c = {"own": own, "context": "c" in self.cells, "shared": bool(self.shared), "computed": None}
            c["state"] = [self.r.randint(0, 3) for _ in own]
            c["watches"] = [[self.expression(), self.action()] for _ in range(self.r.choice([0, 0, 1, 1, 2]))]
            c["mounts"] = [self.action(self.chance(0.4)) for _ in range(self.r.choice([0, 0, 1]))]
            c["load"] = None
            if loads:
                every, self.cells = self.cells, given
                value = self.expression(4)
                self.cells = every
                c["load"] = [value[2::2], self.r.choice([None, 5, 15]), value, False]
            c["view"] = self.views(0, self.index > 0)
            if self.index in self.items:
                self.looks_at_item(c)
            elif self.shared and not self.index and self.chance(0.4):
                self.chooses(c)
            if self.shared and not self.index:
                c["view"].insert(self.r.randint(0, len(c["view"])), self.shorten())
            comps.append(c)
        return comps


# --------------------------------------------------------------------------------------------------------------------
# Running them on the model
# --------------------------------------------------------------------------------------------------------------------


ticks = count(1)


def set_cell(cell, value):
    if not identical(cell.value, value):
        cell.version += 1
        cell.changed = next(ticks)
    cell.value = value


Cell.set = set_cell


class TooMuch(Exception):
    """The program is too large to be of use."""


class Model(Machine):
    """There are two differences to turns.py:

    - After each turn of a timer comes a frame.
    - View code is out of date when a cell that it reads has changed since the last pass came to the instance. In turns.py it isn't if it has seen the new value
      later in that pass, because a handler has changed the cell just before. Whoever notes for each instance what has changed can't know that. The difference
      can only be seen when a second handler changes the cell once more, in the next pass, before the code runs.
    """

    made = turns = 0
    limits = 400, 1000

    def make(self, decl, frame, scope):
        self.made += 1
        if self.made > self.limits[0]:
            raise TooMuch
        return super().make(decl, frame, scope)

    def turn(self, cause):
        self.turns += 1
        if self.turns > self.limits[1]:
            raise TooMuch
        super().turn(cause)

    def wake(self, clock, time):
        clock.time = self.time = max(clock.time, time)
        for op in sorted((t for t in self.timers if t.due <= clock.time), key=lambda t: (t.due, t.number)):
            if op in self.timers:
                self.timers.remove(op)
                self.turn(lambda: self.resume(op.task, op.sets))
                self.run()

    def out_of_date(self, i):
        noted = getattr(i, "noted", 0)

        def is_newer(cell):
            self.version(cell)  # computes it anew if it has to be
            return getattr(cell, "changed", 0) > noted

        return [r for r in self.view_code(i) if (r.waits.known if r.waits else any(map(is_newer, r.reads)))]

    def update(self, x):
        for r in getattr(x, "reactions", []):
            if r.due:
                r.due = False
                r.apply(self.evaluate(r))
        if isinstance(x, Instance):
            due = self.out_of_date(x)
            for r in self.view_code(x):
                r.due = r in due
            x.noted = next(ticks)
        for item in list(x.contents):
            self.update(item)

    def set_cells(self, frame, cells):
        super().set_cells(frame, cells)
        for name in cells:
            frame.cells[name].changed = 0

    def unfinished(self):
        return bool(self.ending or self.ready) or any(
            any(map(self.watch_is_due, i.watches)) or any(self.load_is_due(i, name) for name in i.comp.loads) or self.out_of_date(i) for i in self.instances()
        )


def number(value):
    if isinstance(value, tuple):
        return value[1] + 1
    return 0 if value == "loading" else value


def of(e):
    """An expression as code."""
    if e[0] == "at":
        at, items = of(e[1]), listed(e[2])
        return lambda x: item(items(x), at(x))
    if e[0] == "has":
        at, items = of(e[1]), listed(e[2])
        return lambda x: int(at(x) < len(items(x)))
    if e[0] == "/":
        a, b = of(e[1]), of(e[2])
        return lambda x: divide(a(x), b(x))
    if e[0] == "if":
        test, a, b = map(of, e[1:])
        return lambda x: a(x) if test(x) else b(x)
    m, k, *rest = e
    return lambda x: (k + sum(number(cell(x, n)) * f for n, f in zip(rest[::2], rest[1::2]))) % m


def cell(x, name):
    return x.use("store").g if name == "g" else getattr(x, name)


def put(x, name, value):
    if name == "g":
        x.use("store").put(value)
    else:
        x.set(**{name: value})


def item(items, at):
    if at >= len(items):
        raise Stop("list.index")
    return items[at]


def divide(a, b):
    if not b:
        raise Stop("int.divide_by_zero")
    return a // b


def waits(action):
    return any(op[0] in ("wait", "defer", "call", "both", "join") for op in action)


def step(x, op):
    if op[0] == "log":
        x.log(f"{op[1]}={of(op[2])(x)}")
    elif op[0] == "set":
        put(x, op[1], of(op[2])(x))
    elif op[0] == "count":
        if getattr(x, op[1]) < op[2]:
            x.set(**{op[1]: getattr(x, op[1]) + 1})
    elif op[0] == "emit":
        x.emit(op[1])
    elif op[0] == "start":
        x.spawn(steps(x, op[1]))


def steps(x, action):
    if action and action[0][0] == "defer":
        try:
            yield from steps(x, action[1:])
        finally:
            for op in action[0][1]:
                step(x, op)
        return
    for op in action:
        if op[0] == "wait":
            yield x.use("clock").sleep(op[1])
        elif op[0] == "call":
            yield Call(steps(x, op[1]))
        elif op[0] == "both":
            yield All(steps(x, op[1]), steps(x, op[2]))
        elif op[0] == "join":
            named = x._frame.inst.__dict__.setdefault("named", {})
            t = x.spawn(steps(x, op[1]))
            if 1 - op[2] in named:
                yield Join(named[1 - op[2]])
                x.log("joined")
            named[op[2]] = t
        else:
            step(x, op)


def code(action):
    if waits(action):
        return lambda x, *a: steps(x, action)

    def body(x, *a):
        for op in action:
            step(x, op)

    return body


def mounted(action):
    """A `mount`, whose `defer`s run when the instance is removed."""
    if action and action[0][0] == "defer":
        def body(x):
            x.defer_in_mount(lambda: [step(x, op) for op in action[0][1]])
            yield from steps(x, action[1:])
        return body
    return code(action)


def listed(e):
    """A list, and only its positions if the last number is 0."""
    n, by, m = e
    n = of(n)
    return lambda x: (lambda k: [(k + i * by) % m if m else i for i in range(k)])(n(x))


def build(comps):
    made = [None] * len(comps)

    def view(v):
        kind = v[0]
        if kind == "text":
            return Node("text", {"text": of(v[1])})
        if kind == "node":
            return Node("node", {"name": v[1]}, [view(c) for c in v[3]], {k: code(a) for k, a in v[2].items()})
        if kind == "if":
            return If(of(v[1]), [view(c) for c in v[2]], [view(c) for c in v[3]])
        if kind == "for":
            return For(listed(v[1]), v[2], [view(c) for c in v[4]], (lambda i: i) if v[3] else None)
        if kind == "provide":
            return Provide("c", of(v[1]), [view(c) for c in v[2]])
        if kind == "slot":
            shown = v[1] and of(v[1])
            return Slot(lambda x: x.children if not shown or shown(x) else None)
        props = {f"p{i}": of(e) for i, e in enumerate(v[2])}
        if v[4]:
            props["children"] = [view(c) for c in v[4]]
        return Use(made[v[1]], props, dict(enumerate(map(code, v[3]))))

    for index in reversed(range(len(comps))):
        c = comps[index]
        load = {}
        if c["load"]:
            inputs, ms, e, is_argument = c["load"]

            def call(x, ms=ms, e=e, index=index, is_argument=is_argument):
                value = is_argument and of(e)(x)
                x.log(f"load{index}")
                value = value if is_argument else of(e)(x)
                return value if ms is None else later(x, ms, value, index)

            load = {"l0": Load(tuple("store.g" if name == "g" else name for name in inputs), call, of(e) if is_argument else None)}
        made[index] = Comp(
            f"C{index}", props={"p0": 0, "p1": 0, "children": None}, state=dict(zip(c["own"], c["state"])), loads=load,
            computed={"d0": of(c["computed"])} if c["computed"] else {}, watches=[(of(e), code(a)) for e, a in c["watches"]], mounts=[mounted(a) for a in c["mounts"]],
            view=[Node("node", {"name": f"C{index}"}, [view(v) for v in c["view"]])], uses=(*["c"] * c["context"], *["store"] * c["shared"]),
        )
    return made


def later(x, ms, value, index):
    try:
        yield x.use("clock").sleep(ms)
        return value
    finally:
        x.log(f"loaded{index}")


def picture(m):
    def of_node(x):
        for item in x.contents:
            if isinstance(item, SceneNode):
                yield str(item.values["text"]) if item.decl.kind == "text" else "(" + " ".join([item.values["name"], *of_node(item)]) + ")"
            else:
                yield from of_node(item)

    return " ".join(p for w in m.windows for p in of_node(w))


def run(seed, size=math.inf):
    r, comps = random.Random(seed * 7 + 1), Maker(seed).program()
    if len(json.dumps(comps, separators=(",", ":"))) > size:
        raise TooMuch
    m = Model({"c": 0, "store": Comp("store", state={"g": 2}, funcs={"put": lambda x, value: x.set(g=value)})})
    m.clock.impl()
    m.open(build(comps)[0], {"p0": 1, "p1": 2})
    m.run()
    script, expected = [], []

    def note():
        expected.append([m.trace[:], picture(m) if not m.stopped else ""])
        m.trace.clear()

    note()
    for _ in range(r.randint(4, 12)):
        if m.stopped:
            break
        nodes = [n for w in m.windows for n in m.all_nodes(w) if "click" in n.decl.on]
        if nodes and r.random() < 0.75:
            k = r.randrange(len(nodes))
            script.append(["click", k])
            m.event(nodes[k], "click")
            m.run()
        else:
            script.append(["advance", ms := r.choice([0, 5, 7, 10, 30])])
            m.clock.advance(ms)
        note()
    if not m.stopped:
        m.end()
        script.append(["end"])
        note()
    return comps, script, expected


def check():
    """Runs the scenarios of the specification on the model that is here."""
    import check_turns

    class Unlimited(Model):
        limits = math.inf, math.inf

    check_turns.Machine = Unlimited
    for name, scenario in check_turns.SCENARIOS.items():
        m = scenario()
        m.end()
        if m.trace != check_turns.expected(name):
            sys.exit(f"{name}: the model isn't that of the specification")


if __name__ == "__main__":
    check()
    left, seed, size = map(int, [*sys.argv[1:], *["100", "1", "2500"][len(sys.argv) - 1:]])
    end = "["
    while left:
        try:
            case = json.dumps([seed, *run(seed, size)], separators=(",", ":"))
            # One in which something happens, and that isn't too long to keep.
            if case.count("=") > 8 and len(case) < size:
                print(end + case, end="", flush=True)
                end, left = ",\n", left - 1
        except TooMuch:
            pass
        seed += 1
    print("]")
