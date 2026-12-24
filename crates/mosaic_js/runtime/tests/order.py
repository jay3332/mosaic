#!/usr/bin/env python3
"""Random programs, and what the specification's model says that they do: `python3 order.py [number] [seed] [size]` writes them to standard output. order.json is what it
writes without arguments; with a size of 20000 the programs are larger.

A program is a list of components, of which one can use those behind it. Everything in it is a number. `order.page.js` runs the same programs on the runtime, and
compares every effect: what is made, removed, watched, mounted, awaited, dropped, and which values are seen on the way.
"""

import json
import random
import sys
from itertools import count
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[4] / "spec" / "model"))
sys.dont_write_bytecode = True

from turns import All, Call, Cell, Comp, For, If, Instance, Join, Load, Machine, Node, Provide, SceneNode, Slot, Use, identical  # noqa: E402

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

    def action(self, waits=False, depth=0):
        out = [["log", self.name("e"), self.expression(9)]] if self.chance(0.8) else []
        for _ in range(self.r.choice([0, 1, 1, 2])):
            out.append(self.r.choices([
                lambda: ["set", self.r.choice(self.comp["own"]), self.expression()],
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
        return ["use", which, [self.expression(), self.expression()], [self.action(), self.action()], self.views(depth + 1, slot) if self.chance(0.6) else None]

    def program(self):
        self.count, comps = self.r.randint(2, 4), []
        for self.index in range(self.count):
            self.uses = 0
            own = [f"s{k}" for k in range(self.r.randint(1, 3))]
            loads = self.r.choice([0, 0, 1])
            self.cells = ["p0", "p1", *own, *(["l0"] if loads else []), *(["c"] if self.chance(0.4) else [])]
            self.comp = c = {"own": own, "context": "c" in self.cells}
            c["state"] = [self.r.randint(0, 3) for _ in own]
            c["watches"] = [[self.expression(), self.action()] for _ in range(self.r.choice([0, 0, 1, 1, 2]))]
            c["mounts"] = [self.action(self.chance(0.4)) for _ in range(self.r.choice([0, 0, 1]))]
            c["load"] = None
            if loads:
                every, self.cells = self.cells, ["p0", "p1", *own]
                value = self.expression(4)
                self.cells = every
                c["load"] = [value[2::2], self.r.choice([None, 5, 15]), value]
            c["view"] = self.views(0, self.index > 0)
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
    """There are five differences to turns.py:

    - After each turn of a timer comes a frame.
    - What is removed before the first layout doesn't get `disappear`: the last sentence about `appear` in chapter 14.
    - When the owner is removed already, each part of `await (f(), g())` is cancelled at its first wait, as "Start a task" in chapter 15 says, not after both.
    - View code is out of date when a cell that it reads has changed since the last pass came to the instance. In turns.py it isn't if it has seen the new value
      later in that pass, because a handler has changed the cell just before. Whoever notes for each instance what has changed can't know that. The difference
      can only be seen when a second handler changes the cell once more, in the next pass, before the code runs.
    - A frame that needs more than 100 rounds stops before the next one, not after it.
    """

    made = turns = 0
    in_frame = in_turn = False

    def make(self, decl, frame, scope):
        self.made += 1
        if self.made > 400:
            raise TooMuch
        return super().make(decl, frame, scope)

    def turn(self, cause):
        self.turns += 1
        if self.turns > 1000:
            raise TooMuch
        self.in_turn = True
        super().turn(cause)
        self.in_turn = False

    def layout(self):
        self.before = len(self.trace)
        super().layout()

    def frame(self, time=None):
        self.in_frame = True
        super().frame(time)
        self.in_frame = False

    def stop(self, code):
        if code == "turn.endless" and self.in_frame and not self.in_turn:
            del self.trace[self.before :]
        super().stop(code)

    def wake(self, clock, time):
        clock.time = self.time = max(clock.time, time)
        for op in sorted((t for t in self.timers if t.due <= clock.time), key=lambda t: (t.due, t.number)):
            if op in self.timers:
                self.timers.remove(op)
                self.turn(lambda: self.resume(op.task, op.sets))
                self.run()

    def go_on(self, t):
        super().go_on(t)
        if t.owner.gone and t.state == "waiting":
            self.cancel(t)

    def out_of_date(self, i):
        noted = getattr(i, "noted", 0)
        return [r for r in self.view_code(i) if any(getattr(c, "changed", 0) > noted for c in r.reads)]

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
        return bool(self.ready) or any(
            any(map(self.watch_is_due, i.watches)) or any(self.load_is_due(i, name) for name in i.comp.loads) or self.out_of_date(i) for i in self.instances()
        )

    def seen(self):
        for w in self.windows:
            for n in self.all_nodes(w):
                n.seen = True

    def mount(self):
        self.seen()
        super().mount()

    def run(self):
        super().run()
        self.seen()

    def remove(self, x):
        for n in self.nodes_in(x):
            if not getattr(n, "seen", False) and "disappear" in n.decl.on:
                n.decl = Node(n.decl.kind, n.decl.attrs, n.decl.children, {k: v for k, v in n.decl.on.items() if k != "disappear"})
        super().remove(x)


def number(value):
    if isinstance(value, tuple):
        return value[1] + 1
    return 0 if value == "loading" else value


def of(e):
    """An expression as code."""
    m, k, *rest = e
    return lambda x: (k + sum(number(getattr(x, n)) * f for n, f in zip(rest[::2], rest[1::2]))) % m


def waits(action):
    return any(op[0] in ("wait", "defer", "call", "both", "join") for op in action)


def step(x, op):
    if op[0] == "log":
        x.log(f"{op[1]}={of(op[2])(x)}")
    elif op[0] == "set":
        x.set(**{op[1]: of(op[2])(x)})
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
    n, by, m = e
    n = of(n)
    return lambda x: (lambda k: [(k + i * by) % m for i in range(k)])(n(x))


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
            inputs, ms, e = c["load"]

            def call(x, ms=ms, e=e, index=index):
                x.log(f"load{index}")
                value = of(e)(x)
                return value if ms is None else later(x, ms, value, index)

            load = {"l0": Load(tuple(inputs), call)}
        made[index] = Comp(
            f"C{index}", props={"p0": 0, "p1": 0, "children": None}, state=dict(zip(c["own"], c["state"])), loads=load,
            watches=[(of(e), code(a)) for e, a in c["watches"]], mounts=[mounted(a) for a in c["mounts"]],
            view=[Node("node", {"name": f"C{index}"}, [view(v) for v in c["view"]])], uses=("c",) if c["context"] else (),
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


def run(seed):
    r, comps = random.Random(seed * 7 + 1), Maker(seed).program()
    m = Model({"c": 0})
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


if __name__ == "__main__":
    left, seed, size = map(int, [*sys.argv[1:], *["100", "1", "2500"][len(sys.argv) - 1:]])
    end = "["
    while left:
        try:
            case = json.dumps([seed, *run(seed)], separators=(",", ":"))
            # One in which something happens, and that isn't too long to keep.
            if case.count("=") > 8 and len(case) < size:
                print(end + case, end="", flush=True)
                end, left = ",\n", left - 1
        except TooMuch:
            pass
        seed += 1
    print("]")
