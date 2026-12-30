#!/usr/bin/env python3
"""Runs the scenarios on the model of chapters 14 and 15.

    python3 spec/model/check_turns.py            all of them
    python3 spec/model/check_turns.py -v NAME    one, with its log and the pictures of its frames
    python3 spec/model/check_turns.py --write    puts the model's logs into the scenarios

Each scenario is written twice: in Mosaic, in `scenarios/NAME.mos`, and here for the model. What the test in the file prints
must be the lines of the comment at its end, for the model and for every implementation. `stops: CODE` stands for a stop.
"""

import math
import random
import sys
from pathlib import Path

from turns import All, Call, Comp, For, If, Impl, Join, Load, Machine, Node, Provide, Slot, Stop, Use, identical

FOLDER = Path(__file__).resolve().parent / "scenarios"
SCENARIOS = {}


def scenario(run):
    SCENARIOS[run.__name__] = run
    return run


def text(value, **on):
    return Node("text", {"text": value}, on=on)


def logs(words):
    return lambda x, *args: x.log(words)


def status(load):
    return load if load == "loading" else f"{load[0]} with {load[1]}"


def sleep(x, ms):
    return x.use("clock").sleep(ms)


def item(items, i):
    if not 0 <= i < len(items):
        raise Stop("list.index")
    return items[i]


def divided(a, b):
    if b == 0:
        raise Stop("int.divide_by_zero")
    return a // b


# Watches ------------------------------------------------------------------------------------------------------------


@scenario
def watch_writes_what_it_reads():
    def body(x):
        x.log(f"n is {x.n}")
        if x.n < 4:
            x.set(n=x.n + 1)

    m = Machine()
    m.open(Comp("App", state={"n": 0}, watches=[(lambda x: x.n, body)], view=[text("add", click=lambda x: x.set(n=x.n + 1)), text(lambda x: x.n)]))
    m.run()
    m.click("add")
    assert m.node(text=4)
    return m


@scenario
def watch_never_settles():
    m = Machine()
    m.open(Comp("App", state={"n": 0}, watches=[(lambda x: x.n, lambda x: x.set(n=x.n + 1))], view=[text("add", click=lambda x: x.set(n=x.n + 1))]))
    m.run()
    m.click("add")
    m.click("add")  # nothing runs any more
    return m


@scenario
def watch_order():
    def first(x):
        x.log(f"a is {x.a}, b is {x.b}")
        x.set(b=x.b + 10)

    def second(x):
        x.log(f"b is {x.b}")
        if x.a < 3:
            x.set(a=x.a + 1)

    m = Machine()
    m.open(
        Comp("App", state={"a": 0, "b": 0}, watches=[(lambda x: x.a, first), (lambda x: x.b, second)], view=[text("go", click=lambda x: x.set(a=1, b=1))])
    )
    m.run()
    m.click("go")
    return m


@scenario
def watch_there_and_back():
    def go(x):
        x.set(open=True)
        x.log(f"open is {str(x.open).lower()}")
        x.set(open=False)

    m = Machine()
    m.open(Comp("App", state={"open": False}, watches=[(lambda x: x.open, logs("changed"))], view=[text("go", click=go)]))
    m.run()
    m.click("go")
    return m


@scenario
def watch_nan():
    def body(x):
        x.log("changed")
        x.set(part=x.part + 1.0)

    m = Machine()
    m.open(Comp("App", state={"part": 1.0}, watches=[(lambda x: x.part, body)], view=[text("go", click=lambda x: x.set(part=math.nan))]))
    m.run()
    m.click("go")
    return m


# Cancelling ---------------------------------------------------------------------------------------------------------


@scenario
def a_defer_that_stops():
    def work(x, name):
        try:
            yield sleep(x, 1000)
        finally:
            # One after the other and not in each other, because after a stop none of those further out runs.
            x.log(f"{name}: third defer")
            x.log(f"{name}: second defer")
            if name == "newer":  # the other one never comes to this
                raise Stop("program.panic")

    panel = Comp(
        "Panel",
        uses=("clock",),
        mounts=[lambda x: work(x, "older"), lambda x: work(x, "newer")],
        view=[text("panel", disappear=logs("the panel goes"))],
    )
    m = Machine()
    clock = m.clock.impl()
    m.open(
        Comp("App", state={"is_open": True}, view=[text("close", click=lambda x: x.set(is_open=False)), If(lambda x: x.is_open, [Use(panel)])]),
        provide={"clock": clock},
    )
    m.run()
    m.click("close")
    return m


@scenario
def one_of_two_calls_stops_at_its_end():
    def wait(x, name):
        x.log(f"{name} waits")
        try:
            yield sleep(x, 1000)
        finally:
            x.log(f"{name} ends")
            if name == "right":
                raise Stop("program.panic")

    def body(x):
        try:
            yield All(wait(x, "left"), wait(x, "right"))
        finally:
            x.log("the search ends")

    m = Machine()
    clock = m.clock.impl()
    m.open(
        Comp("App", uses=("clock",), state={"query": ""}, watches=[(lambda x: x.query, body)], view=[text("type", click=lambda x: x.set(query=x.query + "r"))]),
        provide={"clock": clock},
    )
    m.run()
    m.click("type")
    m.click("type")
    return m


@scenario
def cancel_from_the_inside_out():
    def wait(x, name):
        x.log(f"{name} waits")
        try:
            yield sleep(x, 1000)
            x.log(f"{name} is done")
        finally:
            x.log(f"{name} ends")

    def body(x):
        x.log(f"search {x.query}")
        try:
            try:
                yield All(wait(x, "left"), wait(x, "right"))
            finally:
                x.log("second defer")
        finally:
            x.log("first defer")

    m = Machine()
    clock = m.clock.impl()
    m.open(
        Comp("App", uses=("clock",), state={"query": ""}, watches=[(lambda x: x.query, body)], view=[text("type", click=lambda x: x.set(query=x.query + "r"))]),
        provide={"clock": clock},
    )
    m.run()
    m.click("type")
    m.clock.advance(500)
    m.click("type")
    m.clock.advance(1000)
    return m


@scenario
def cancelled_while_it_waits_for_a_task():
    def rest(x, n):
        yield sleep(x, 100)
        x.log(f"rested for {n}")

    def fetch(x, n):
        yield Join(x.spawn(rest(x, n)))
        x.log(f"fetched {n}")
        return n

    m = Machine()
    m.open(
        Comp(
            "App",
            uses=("clock",),
            state={"n": 1},
            loads={"data": Load(("n",), lambda x: fetch(x, x.n))},
            watches=[(lambda x: x.data, lambda x: x.log(f"now it is {status(x.data)}"))],
            view=[text("next", click=lambda x: x.set(n=x.n + 1))],
        ),
        provide={"clock": m.clock.impl()},
    )
    m.run()
    m.clock.advance(50)
    m.click("next")
    m.clock.advance(100)
    return m


@scenario
def reload_in_a_defer():
    def fetch(x, n):
        x.log(f"start {n}")
        done = False
        try:
            yield sleep(x, 100)
            done = True
            return n
        finally:
            if not done and x.asked < 2:
                x.log("stopped")
                x.set(asked=x.asked + 1)
                x.reload("data")

    m = Machine()
    m.open(
        Comp(
            "App",
            uses=("clock",),
            state={"n": 1, "asked": 0},
            loads={"data": Load(("n",), lambda x: fetch(x, x.n))},
            view=[text("next", click=lambda x: x.set(n=x.n + 1)), text(lambda x: str(x.data))],
        ),
        provide={"clock": m.clock.impl()},
    )
    m.run()
    m.click("next")
    m.clock.advance(100)
    return m


@scenario
def reload_while_loading():
    def fetch(x):
        x.set(runs=x.runs + 1)
        n = x.runs
        x.log(f"run {n}")
        yield sleep(x, 100)
        return n

    def again(x):
        x.reload("data")
        x.reload("data")
        x.log(f"asked while it is {status(x.data)}")

    m = Machine()
    m.open(
        Comp(
            "App",
            uses=("clock",),
            state={"runs": 0},
            loads={"data": Load((), lambda x: fetch(x))},
            watches=[(lambda x: x.data, lambda x: x.log(f"now it is {status(x.data)}, and the last value is {x.last or 0}"))],
            computed={"last": lambda x: getattr(x, "data.value")},
            view=[text("again", click=again)],
        ),
        provide={"clock": m.clock.impl()},
    )
    m.run()
    m.clock.advance(50)
    m.click("again")
    m.clock.advance(100)
    m.click("again")
    m.clock.advance(100)
    return m


# Tasks --------------------------------------------------------------------------------------------------------------


@scenario
def two_awaits_in_one_turn():
    def load(x):
        yield sleep(x, 100)
        x.log("loaded")
        return 7

    def wait(x, name, t):
        value = yield Join(t)
        x.log(f"{name} has {value}")
        return value

    def go(x):
        t = x.spawn(load(x))
        x.spawn(wait(x, "first", t))
        x.spawn(wait(x, "second", t))
        a, b = yield All(wait(x, "third", t), wait(x, "fourth", t))
        x.log(f"both: {a + b}")
        x.log(f"again: {(yield Join(t))}")

    m = Machine()
    m.open(Comp("App", uses=("clock",), view=[text("go", click=go)]), provide={"clock": m.clock.impl()})
    m.run()
    m.click("go")
    m.clock.advance(100)
    return m


@scenario
def await_that_does_not_wait():
    def quick(x):
        x.log("quick")
        return 1
        yield

    def slow(x):
        yield sleep(x, 0)
        x.log("slow")

    def go(x):
        x.spawn(slow(x))
        x.log(f"got {(yield Call(quick(x)))}")
        yield Call(slow(x))
        x.log("end")

    def click(x):
        x.spawn(go(x))
        x.log("clicked")

    m = Machine()
    m.open(Comp("App", uses=("clock",), view=[text("go", click=click)]), provide={"clock": m.clock.impl()})
    m.run()
    m.click("go")
    m.clock.advance(0)
    return m


@scenario
def removed_while_another_is_ready():
    def load(x):
        yield sleep(x, 100)

    def wait_and_remove(x, t):
        yield Join(t)
        x.set(open=False)
        x.log("closed")

    def item_wait(x):
        try:
            yield Join(x.task)
            x.log("the item goes on")
            yield sleep(x, 100)
            x.log("never")
        finally:
            x.log("the item ends")

    item = Comp("Item", uses=("clock",), props={"task": None}, mounts=[item_wait], view=[text("item")])

    def begin(x):
        t = x.spawn(load(x))
        x.spawn(wait_and_remove(x, t))
        x.set(task=t, open=True)

    m = Machine()
    m.open(
        Comp("App", uses=("clock",), state={"task": None, "open": False}, view=[text("go", click=begin), If(lambda x: x.open, [Use(item, {"task": lambda x: x.task})])]),
        provide={"clock": m.clock.impl()},
    )
    m.run()
    m.click("go")
    m.clock.advance(200)
    return m


@scenario
def tasks_of_the_removed():
    def save(x, name):
        x.log(f"{name} starts")
        try:
            yield sleep(x, 100)
            x.log(f"{name} is saved")
        finally:
            x.log(f"{name} ends")

    def note(x):
        x.log("noted")
        return
        yield

    def both(x):
        try:
            yield All(save(x, "one"), save(x, "two"))
        finally:
            x.log("both end")

    def bye(x):
        x.spawn(note(x))
        x.spawn(save(x, "the draft"))
        x.spawn(both(x))
        x.use("store").keep("the copy")

    store = Comp("store", uses=("clock",), funcs={"keep": lambda x, name: x.spawn(save(x, name)) and None})
    editor = Comp("Editor", uses=("store", "clock"), view=[text("editor", disappear=bye)])
    m = Machine({"store": store})
    m.open(
        Comp("App", state={"open": True}, view=[text("close", click=lambda x: x.set(open=False)), If(lambda x: x.open, [Use(editor)])]),
        provide={"clock": m.clock.impl()},
    )
    m.run()
    m.click("close")
    m.clock.advance(100)
    return m


@scenario
def sleeping_for_no_time():
    """Each of these sleeps ends in a turn of its own, all at the same moment."""

    def spin(x):
        while x.turns < 3:
            yield sleep(x, 0)
            x.set(turns=x.turns + 1)
            x.log(f"turn {x.turns}")

    m = Machine()
    m.open(Comp("App", uses=("clock",), state={"turns": 0}, mounts=[spin], view=[text("app")]), provide={"clock": m.clock.impl()})
    m.run()
    m.trace.append("--")
    m.clock.advance(0)
    assert m.clock.time == 0
    return m


@scenario
def sleeping_for_no_time_in_a_test():
    def spin(x):
        while True:
            yield sleep(x, 0)

    m = Machine()
    m.open(Comp("App", uses=("clock",), mounts=[spin], view=[text("app")]), provide={"clock": m.clock.impl()})
    m.run()
    m.clock.advance(1)
    return m


# Async computed values ----------------------------------------------------------------------------------------------


@scenario
def load_that_never_waits():
    def fetch(x, n):
        x.log(f"fetch {n}")
        return n * 10
        yield

    m = Machine()
    m.open(
        Comp(
            "App",
            state={"n": 1},
            loads={"data": Load(("n",), lambda x: fetch(x, x.n))},
            watches=[(lambda x: x.data, lambda x: x.log(status(x.data)))],
            view=[text("next", click=lambda x: x.set(n=x.n + 1)), text(lambda x: str(x.data))],
        )
    )
    m.run()
    m.click("next")
    assert not any("loading" in str(f) for f in m.frames)
    return m


@scenario
def load_that_counts_its_runs():
    """`tries` is read and written by the function, so it isn't an input."""

    def fetch(x):
        x.set(tries=x.tries + 1)
        x.log(f"try {x.tries} of {x.album}")
        yield sleep(x, 100)
        return x.tries

    m = Machine()
    m.open(
        Comp(
            "App",
            uses=("clock",),
            state={"tries": 0, "album": "a"},
            loads={"data": Load(("album",), lambda x: fetch(x))},
            view=[text("other", click=lambda x: x.set(album="b"))],
        ),
        provide={"clock": m.clock.impl()},
    )
    m.run()
    m.clock.advance(100)
    m.click("other")
    m.clock.advance(100)
    return m


@scenario
def load_of_a_load():
    def user(x):
        yield sleep(x, 100)
        return "Ana"

    def mail(x, name):
        x.log(f"mail of {name or 'nobody'}")
        return name
        yield

    m = Machine()
    m.open(
        Comp(
            "App",
            uses=("clock",),
            loads={"mail": Load(("user.value",), lambda x: mail(x, getattr(x, "user.value"))), "user": Load((), lambda x: user(x))},
            view=[text(lambda x: str(x.mail))],
        ),
        provide={"clock": m.clock.impl()},
    )
    m.run()
    m.clock.advance(100)
    return m


# Making and removing ------------------------------------------------------------------------------------------------


@scenario
def order_of_making_and_removing():
    def stay(x):
        x.defer_in_mount(lambda: x.log(f"{x.name}: first defer"))
        x.defer_in_mount(lambda: x.log(f"{x.name}: second defer"))
        x.log(f"{x.name}: mount")

    def wait(x, what):
        x.log(f"{x.name}: {what} starts")
        try:
            yield sleep(x, 1000)
        finally:
            x.log(f"{x.name}: {what} ends")

    part = Comp(
        "Part",
        uses=("clock",),
        props={"name": "", "children": None},
        state={"made": lambda x: x.log(f"{x.name}: state")},
        loads={"loaded": Load((), lambda x: wait(x, "load"))},
        mounts=[stay, lambda x: wait(x, "task")],
        view=[
            Node(
                "column",
                children=[
                    Slot(lambda x: x.children),
                    text(lambda x: x.name, appear=lambda x: x.log(f"{x.name}: appear"), disappear=lambda x: x.log(f"{x.name}: disappear")),
                ],
                on={"disappear": lambda x: x.log(f"{x.name}: column disappears")},
            )
        ],
    )
    inside = [Use(part, {"name": "a"}), If(lambda x: x.open, [text("text", disappear=logs("text: disappear")), Use(part, {"name": "b"})])]
    m = Machine()
    m.open(
        Comp("App", state={"open": True}, view=[text("close", click=lambda x: x.set(open=False)), If(lambda x: x.open, [Use(part, {"name": "outer", "children": inside})])]),
        provide={"clock": m.clock.impl()},
    )
    m.run()
    m.trace.append("--")
    m.click("close")
    return m


@scenario
def items_of_a_list():
    row = Comp(
        "Row",
        props={"name": ""},
        state={"s": lambda x: x.log(f"make {x.name}")},
        watches=[(lambda x: x.at, lambda x: x.log(f"{x.name} is at {x.at}"))],
        view=[text(lambda x: x.name, disappear=lambda x: x.log(f"remove {x.name}"))],
    )
    row.props["at"] = 0
    m = Machine()

    def items(x):
        return [(i, name) for i, name in enumerate(x.names)]

    m.open(
        Comp(
            "App",
            state={"names": ["a", "b", "c", "d"]},
            view=[
                text("change", click=lambda x: x.set(names=["e", "d", "b", "f"])),
                For(items, "item", [Use(row, {"name": lambda x: x.item[1], "at": lambda x: x.item[0]})], key=lambda i: i[1]),
            ],
        )
    )
    m.run()
    m.trace.append("--")
    m.click("change")
    return m


@scenario
def children_of_something_that_closes():
    """The block belongs to App, but Panel shows it. When both change, nothing is made in a block that goes."""
    noisy = Comp("Noisy", state={"s": logs("made")}, view=[text("noisy")])
    panel = Comp("Panel", props={"open": True, "children": None}, view=[If(lambda x: x.open, [Slot(lambda x: x.children)])])

    def both(x):
        x.set(open=False, more=True)

    m = Machine()
    m.open(
        Comp(
            "App",
            state={"open": True, "more": False},
            view=[
                text("both", click=both),
                text("open", click=lambda x: x.set(open=True)),
                Use(panel, {"open": lambda x: x.open, "children": [text("inside"), If(lambda x: x.more, [Use(noisy)])]}),
            ],
        )
    )
    m.run()
    m.click("both")
    m.trace.append("--")
    m.click("open")
    return m


@scenario
def child_that_tells_its_parent_at_once():
    def tell(x):
        x.emit("ready", x.name)
        return 0
        yield

    child = Comp("Child", props={"name": ""}, loads={"l": Load((), tell)}, view=[text(lambda x: x.name)])

    def ready(x, name):
        x.log(f"{name} is ready")
        x.set(count=x.count + 1)

    m = Machine()
    m.open(
        Comp(
            "App",
            state={"count": 0},
            watches=[(lambda x: x.count, lambda x: x.log(f"count is {x.count}"))],
            view=[
                text(lambda x: f"{x.count} ready"),
                Use(child, {"name": "a"}, {"ready": ready}),
                Use(child, {"name": "b"}, {"ready": ready}),
                If(lambda x: x.count >= 2, [Use(child, {"name": "c"}, {"ready": ready})]),
            ],
        )
    )
    m.run()
    assert m.node(text="3 ready")
    assert len(m.frames) == 1
    return m


@scenario
def a_condition_names_more_than_it_reads():
    panel = Comp("Panel", props={"name": ""}, loads={"content": Load(("name",), lambda x: x.log(f"load {x.name}"))}, view=[text(lambda x: x.name)])
    m = Machine()
    m.open(
        Comp(
            "App",
            state={"open": True, "show": False, "ready": False},
            computed={"both": lambda x: x.show and x.ready},
            view=[
                text("close", click=lambda x: x.set(open=False, ready=True)),
                If(lambda x: x.open, [text("old", disappear=lambda x: x.set(show=True))]),
                If(lambda x: x.both, [Use(panel, {"name": "third"})]),
                If(lambda x: x.show and x.ready, [Use(panel, {"name": "first"})]),
                If(lambda x: not x.open, [Use(panel, {"name": "second"})]),
            ],
        )
    )
    m.run()
    m.click("close")
    return m


@scenario
def values_that_nobody_needs():
    m = Machine()
    m.open(
        Comp(
            "App",
            state={"marks": (5, 1)},
            computed={
                "average": lambda x: divided(sum(x.marks), len(x.marks)),
                "grade": lambda x: "good" if x.average > 3 else "poor",
                "second": lambda x: item(x.marks, 1),
            },
            view=[
                text("less", click=lambda x: x.set(marks=x.marks[:-1])),
                text("more", click=lambda x: x.set(marks=(*x.marks, 3))),
                text("ask", click=lambda x: x.log(f"{x.average} on average")),
                If(lambda x: len(x.marks) > 1, [text(lambda x: f"second {x.second}")]),
                If(lambda x: len(x.marks) > 0, [text(lambda x: f"{x.grade} with {x.average}")]),
                For(lambda x: range(len(x.marks)), "i", [text(lambda x: f"mark {item(x.marks, x.i)}", disappear=lambda x: x.log(f"{x.i} goes"))]),
            ],
        )
    )
    m.run()
    for name in ("less", "less", "more", "less", "ask"):
        m.click(name)
        shown = [n.values["text"] for n in m.all_nodes(m.windows[0]) if "click" not in n.decl.on]
        if not m.stopped:
            m.trace.append(f"{name}: {', '.join(shown) or 'nothing'}")
    return m


@scenario
def gone_in_the_same_turn():
    def items(x):
        return x.use("store").items

    def own(x):
        return item(items(x), x.i)

    def measure(x, word):
        x.log(f"measure {word}")
        return len(word)

    def look(x):
        x.log(f"look at {x.own}")
        return x.own

    def mend(x):
        if x.chosen >= len(items(x)) and x.chosen > 0:
            x.set(chosen=len(items(x)) - 1)

    def shown(x):
        return f"{item(items(x), x.i)} {getattr(x, 'given.value')} {getattr(x, 'named.value')}"

    store = Comp("store", state={"items": ("a", "b", "c")}, funcs={"drop_last": lambda x: x.set(items=x.items[:-1])})
    line = Comp(
        "Line",
        props={"i": 0},
        uses=("store",),
        computed={"own": own},
        loads={"given": Load(("store.items", "i"), lambda x: measure(x, item(items(x), x.i)), own), "named": Load(("own",), look)},
        watches=[(lambda x: item(x.use("store").items, x.i), lambda x: x.log(f"another item in line {x.i}"))],
        view=[text(shown, disappear=lambda x: x.log(f"line {x.i} goes"))],
    )
    m = Machine({"store": store})
    m.open(
        Comp(
            "App",
            uses=("store",),
            state={"chosen": 2},
            watches=[
                (lambda x: item(x.use("store").items, x.chosen), lambda x: x.log(f"{item(items(x), x.chosen)} is chosen")),
                (lambda x: len(x.use("store").items), mend),
            ],
            view=[
                text("less", click=lambda x: x.use("store").drop_last()),
                For(lambda x: range(len(x.use("store").items)), "i", [Use(line, {"i": lambda x: x.i})]),
            ],
        )
    )
    m.run()
    for _ in range(3):
        m.click("less")
        if not m.stopped:
            m.trace.append(", ".join(n.values["text"] for n in m.all_nodes(m.windows[0]) if "click" not in n.decl.on))
    return m


@scenario
def inputs_that_are_computed():
    def search(x):
        x.set(searches=x.next)
        x.log(f"search {x.searches}: {x.query}")
        return x.query

    def write_report(x):
        x.log(f"report {x.average}" if x.marks else "no marks")
        return x.average if x.marks else 0

    def greet(x):
        x.log(f"hello {x.use('session').name}")
        return x.use("session").name

    clicks = {
        "space": lambda x: x.set(words=x.words + " "),
        "letter": lambda x: x.set(words=x.words + "b"),
        "less": lambda x: x.set(marks=x.marks[:-1]),
        "more": lambda x: x.set(marks=(*x.marks, 2)),
        "sign in": lambda x: x.use("session").sign_in(),
        "ask": lambda x: x.log(f"{x.average} on average"),
    }
    m = Machine({"session": Comp("session", state={"name": "nobody"}, funcs={"sign_in": lambda x: x.set(name="Ana")})})
    m.open(
        Comp(
            "App",
            uses=("session",),
            state={"words": "a", "searches": 0, "marks": (4,)},
            computed={"query": lambda x: x.words.strip(), "next": lambda x: x.searches + 1, "average": lambda x: divided(sum(x.marks), len(x.marks))},
            loads={"found": Load(("query",), search), "report": Load(("marks", "average"), write_report), "greeting": Load(("session.name",), greet)},
            view=[text(name, click=click) for name, click in clicks.items()],
        )
    )
    m.run()
    for name in ("space", "letter", "space", "less", "sign in", "more", "less", "ask"):
        m.trace.append(name)
        m.click(name)
    return m


@scenario
def disappearing_changes_what_comes_later():
    """The handler for `disappear` runs when the views are up to date, so `n` counts from the next round on."""
    noisy = Comp("Noisy", props={"name": ""}, state={"s": lambda x: x.log(f"make {x.name}")}, view=[text(lambda x: x.name)])
    m = Machine()
    m.open(
        Comp(
            "App",
            state={"open": True, "n": 0},
            view=[
                text("close", click=lambda x: x.set(open=False)),
                If(lambda x: x.open, [text("old", disappear=lambda x: x.set(n=1))]),
                If(lambda x: x.n > 0, [Use(noisy, {"name": "first"})]),
                If(lambda x: not x.open, [Use(noisy, {"name": "second"})]),
            ],
        )
    )
    m.run()
    m.click("close")
    return m


@scenario
def gone_before_it_appears():
    """The panel and its text are made and removed in one turn, so neither `mount` nor `appear` runs, and nothing ends."""

    def tell(x):
        x.log("asks to be closed")
        x.emit("refused")
        return 0
        yield

    def mounted(x):
        try:
            x.log("panel: mount")
            yield x.use("clock").sleep(1000)
        finally:
            x.log("panel: defer")

    panel = Comp(
        "Panel",
        uses=("clock",),
        loads={"checked": Load((), tell)},
        mounts=[mounted],
        view=[text("panel", appear=logs("panel: appear"), disappear=logs("panel: disappear"))],
    )

    def refused(x):
        if x.shy:
            x.set(open=False)

    m = Machine()
    m.open(
        Comp(
            "App",
            state={"open": False, "shy": True},
            view=[
                text("open", click=lambda x: x.set(open=True)),
                text("dare", click=lambda x: x.set(shy=False)),
                text("close", click=lambda x: x.set(open=False)),
                If(lambda x: x.open, [text("before", appear=logs("before: appear"), disappear=logs("before: disappear")), Use(panel, on={"refused": refused})]),
            ],
        ),
        provide={"clock": m.clock.impl()},
    )
    m.run()
    m.click("open")
    assert not any("panel" in str(frame) for frame in m.frames)
    m.trace.append("--")
    m.click("dare")
    m.click("open")
    m.trace.append("--")
    m.click("close")
    return m


# Frames -------------------------------------------------------------------------------------------------------------


@scenario
def mount_changes_state():
    panel = Comp(
        "Panel",
        mounts=[lambda x: x.log(f"panel is {x.width} wide")],
        view=[Node("box", {"width": 300}, [text(lambda x: "wide" if x.width >= 200 else "narrow")])],
    )

    def mounted(x):
        x.log("app is mounted")
        x.set(ready=True)

    m = Machine()
    m.open(Comp("App", state={"ready": False}, mounts=[mounted], view=[Node("column", children=[If(lambda x: x.ready, [Use(panel)], [text("wait")])])]))
    m.run()
    assert len(m.frames) == 1 and "wide" in str(m.frames) and "wait" not in str(m.frames), m.frames
    return m


@scenario
def sizes_that_depend_on_sizes():
    """Each part reads its own width, and gives the next one less. After the click each gets one size per frame, so it takes some frames."""
    inner = None
    for name in "dcba":
        body = [text(lambda x: f"{x.width}")] + ([Use(inner)] if inner else [])
        told = lambda x, name=name: x.log(f"{name} is {x.width} wide")
        inner = Comp(name, watches=[(lambda x: x.width, told)], view=[Node("box", {"pad": lambda x: 10 if x.width > 500 else 20}, body)])
    shrink = text("shrink", click=lambda x: x.set(size=520))
    m = Machine()
    m.open(Comp("App", state={"size": 600}, view=[Node("column", children=[shrink, Node("box", {"width": lambda x: x.size}, [Use(inner)])])]))
    m.run()
    assert len(m.frames) == 1
    m.click("shrink")
    assert [n.values["text"] for n in m.all_nodes(m.windows[0]) if n.decl.kind == "text"][1:] == ["520", "500", "460", "420"]
    assert len(m.frames) == 3
    return m


@scenario
def a_rule_in_a_view_that_is_given():
    """A rule about the width reads that of the component in which it stands, as code does. The model has no other rules than code."""

    def shown(name):
        pad = lambda x: 20 if x.width < 500 else 10
        told = lambda x: x.log(f"{x.name} gives {x.width} now")
        inside = Comp("Inside", props={"name": ""}, view=[Node("box")], mounts=[lambda x: x.log(f"{x.name} gives {x.width}")], watches=[(lambda x: x.width, told)])
        return Node("box", {"pad": pad}, [Use(inside, {"name": name})])

    half = Comp(
        "Half",
        props={"children": []},
        view=[Node("column", {"width": 300}, [Slot(lambda x: x.children)])],
        mounts=[lambda x: x.log(f"half is {x.width} wide")],
    )
    page = Comp("Page", view=[Node("box", children=[Use(half, {"children": [shown(name) for name in ("a rule", "a call", "code")]})])])
    shrink = text("shrink", click=lambda x: x.set(size=400))
    m = Machine()
    m.open(Comp("App", state={"size": 600}, view=[Node("column", children=[shrink, Node("box", {"width": lambda x: x.size}, [Use(page)])])]))
    m.run()
    assert len(m.frames) == 1
    m.click("shrink")
    return m


def page():
    return Comp(
        "Page",
        props={"name": ""},
        loads={"content": Load((), lambda x: x.log(f"load the {x.name} page"))},
        view=[text(lambda x: x.name, disappear=lambda x: x.log(f"the {x.name} page goes"))],
    )


@scenario
def branches_that_depend_on_the_width():
    wide, narrow = ([Node("box", children=[Use(page(), {"name": name})])] for name in ("wide", "narrow"))
    m = Machine()
    m.open(Comp("App", view=[If(lambda x: x.width >= 800, wide, narrow)]))
    m.run()
    assert len(m.frames) == 1
    return m


@scenario
def a_lambda_that_names_the_width():
    part = Comp("Part", props={"start": 0}, loads={"content": Load(("start",), lambda x: x.log(f"load the part from {x.start}"))}, view=[text(lambda x: x.start)])
    parts = For(lambda x: list(filter(lambda start: start < x.width, (0, 200, 600))), "start", [Use(part, {"start": lambda x: x.start})], key=lambda start: start)
    m = Machine()
    m.open(Comp("App", view=[Node("box", {"width": 300}, [Use(Comp("Table", view=[Node("box", children=[parts])]))])]))
    m.run()
    assert len(m.frames) == 1
    return m


@scenario
def a_height_that_nobody_uses():
    """The panel uses only its width, so it hears of the new one in the frame in which its height has changed too."""
    panel = Comp(
        "Panel",
        props={"children": []},
        view=[Node("box", children=[Slot(lambda x: x.children)])],
        watches=[(lambda x: x.width, lambda x: x.log(f"panel is {x.width} wide"))],
    )

    def lower(x):
        x.log(f"low is {x.height} high")
        x.emit("told")

    low = Comp("Low", props={"high": 0}, view=[Node("box", {"height": lambda x: x.high})], watches=[(lambda x: x.height, lower)])
    new = Comp("New", view=[text("new")], mounts=[logs("new is mounted")])
    inside = [Use(low, {"high": lambda x: x.high}, {"told": lambda x: x.set(wide=300)})]
    grow = text("grow", click=lambda x: x.set(high=150))
    m = Machine()
    m.open(
        Comp(
            "App",
            state={"high": 100, "wide": 200},
            view=[Node("column", children=[grow, Node("box", {"width": lambda x: x.wide}, [Use(panel, {"children": inside})]), If(lambda x: x.high > 100, [Use(new)])])],
        )
    )
    m.run()
    m.click("grow")
    assert len(m.frames) == 2
    return m


@scenario
def a_root_that_is_replaced():
    """The instance stays the same when its root view is another one, so it hears of one other size in each frame."""

    def mounted(x):
        x.log(f"the {x.name} page is mounted")
        x.defer_in_mount(lambda: x.log(f"the {x.name} page goes"))

    one = Comp("Page", props={"name": ""}, view=[text(lambda x: x.name)], mounts=[mounted])
    wide, middle, narrow = ([Node("box", {"width": width}, [Use(one, {"name": name})])] for name, width in (("wide", 500), ("middle", 300), ("narrow", 200)))
    m = Machine()
    m.open(Comp("App", view=[If(lambda x: x.width >= 800, wide, [If(lambda x: x.width >= 400, middle, narrow)])]))
    m.run()
    assert len(m.frames) == 3
    return m


@scenario
def things_that_wait_for_a_size():
    cell = Comp("Cell", props={"number": 0}, loads={"content": Load(("number",), lambda x: x.log(f"make cell {x.number}"))}, view=[text(lambda x: x.number)])

    def load(x):
        x.log(f"load {x.columns} columns")

    panel = Comp(
        "Panel",
        computed={"columns": lambda x: x.width // 100},
        loads={"content": Load(("columns",), load)},
        watches=[(lambda x: x.width, lambda x: x.log(f"now {x.width} wide"))],
        mounts=[lambda x: x.log(f"{x.width} wide")],
        view=[
            Node("box", children=[
                For(lambda x: range(x.columns), "i", [Use(cell, {"number": lambda x: x.i})]),
                Use(cell, {"number": lambda x: x.columns * 10}),
                Use(cell, {"number": 99}),
            ])
        ],
    )  # fmt: skip
    grow = text("grow", click=lambda x: x.set(size=300))
    m = Machine()
    m.open(Comp("App", state={"size": 200}, view=[Node("column", children=[grow, Node("box", {"width": lambda x: x.size}, [Use(panel)])])]))
    m.run()
    assert len(m.frames) == 1
    m.click("grow")
    return m


@scenario
def sizes_that_never_settle():
    m = Machine()
    m.open(Comp("App", state={"w": 100}, view=[Node("box", {"width": lambda x: x.w}, on={"resize": lambda x, w: x.set(w=w + 1)})]))
    m.run()
    assert len(m.frames) == 100
    return m


@scenario
def mounts_that_never_end():
    item = Comp("Item", mounts=[lambda x: x.emit("made")], view=[text("item")])
    m = Machine()
    m.open(
        Comp("App", state={"n": 0}, view=[text("go", click=lambda x: x.set(n=1)), For(lambda x: range(x.n), "i", [Use(item, on={"made": lambda x: x.set(n=x.n + 1)})])])
    )
    m.run()
    assert len(m.frames) == 1
    m.click("go")
    return m


# Events -------------------------------------------------------------------------------------------------------------


@scenario
def event_for_something_that_is_gone():
    def inner(x, *args):
        x.log("inner")
        x.set(open=False)

    m = Machine()
    m.open(
        Comp(
            "App",
            state={"open": True},
            view=[
                Node(
                    "column",
                    children=[If(lambda x: x.open, [Node("box", {"id": "outer"}, [Node("box", {"id": "inner"}, on={"pointer_down": inner})], {"pointer_down": logs("outer")})])],
                    on={"pointer_down": logs("app")},
                )
            ],
        )
    )
    m.run()
    # One press: the path is fixed when it arrives, and each node that listens is a turn.
    path = [m.node(id="inner"), m.node(id="outer"), next(m.all_nodes(m.windows[0]))]
    for node in path:
        m.event(node, "pointer_down")
    m.run()
    return m


@scenario
def callback_after_the_end():
    """A service keeps a function of a component that is gone by the time it is called."""

    def undo(x):
        x.set(undone=x.undone + 1)
        x.log(f"undone {x.undone}")
        x.emit("changed")
        x.spawn(late(x))

    def late(x):
        x.log("late starts")
        try:
            yield sleep(x, 1)
            x.log("never")
        finally:
            x.log("late ends")

    def changed(x):
        x.log("the app hears of it")

    notes = Comp("notes", state={"run": lambda x: lambda: None}, funcs={"show": lambda x, run: x.set(run=run)})
    editor = Comp(
        "Editor",
        uses=("notes", "clock"),
        state={"undone": 0},
        watches=[(lambda x: x.undone, logs("never"))],
        mounts=[lambda x: x.use("notes").show(lambda: undo(x))],
        view=[text("editor")],
    )
    m = Machine({"notes": notes})
    m.open(
        Comp(
            "App",
            uses=("notes",),
            state={"open": True},
            view=[
                text("close", click=lambda x: x.set(open=False)),
                text("undo", click=lambda x: x.use("notes").run()),
                If(lambda x: x.open, [Use(editor, on={"changed": changed})]),
            ],
        ),
        provide={"clock": m.clock.impl()},
    )
    m.run()
    m.click("close")
    m.click("undo")
    m.click("undo")
    m.clock.advance(10)
    return m


# Services -----------------------------------------------------------------------------------------------------------


def bank(name):
    """Asks the one outside, and adds its own name."""
    return Comp(
        "Bank",
        uses=("bank",),
        state={"s": lambda x: x.log(f"make {name}")},
        funcs={"ask": lambda x: f"{x.use('bank').ask()} {name}"},
    )


@scenario
def services_around_services():
    first = Comp("bank", state={"s": logs("make default")}, funcs={"ask": lambda x: "default"})
    asks = Comp("Asks", uses=("bank",), props={"at": ""}, mounts=[lambda x: x.log(f"{x.at}: {x.use('bank').ask()}")], view=[text("asks")])
    gives = Comp("Gives", props={"children": None}, view=[Provide("bank", Impl(bank("slot")), [Slot(lambda x: x.children)])])
    m = Machine({"bank": first})
    m.open(
        Comp(
            "App",
            uses=("bank",),
            view=[
                Provide("bank", Impl(bank("outer")), [Use(asks, {"at": "outer"}), Provide("bank", Impl(bank("inner")), [Use(asks, {"at": "inner"})])]),
                Provide("bank", Impl(bank("unused")), [text("nobody asks")]),
                Use(gives, {"children": [Use(asks, {"at": "slot"}), text("app", click=lambda x: x.log(f"app: {x.use('bank').ask()}"))]}),
            ],
        ),
        provide={"bank": Impl(bank("with"))},
    )
    m.run()
    m.click("app")
    return m


@scenario
def replaced_services_see_each_other():
    """`with { payments: Bank(), clock }`: Bank uses the clock that stands after it, and so does a default service."""

    def pay(x):
        yield sleep(x, 1000)
        return "paid"

    payments = Comp("Bank", uses=("clock",), funcs={"pay": pay})

    def tick(x):
        while True:
            yield sleep(x, 400)
            x.log("tick")

    ticker = Comp("ticker", uses=("clock",), funcs={"go": lambda x: x.spawn(tick(x)) and None})

    def click(x):
        x.use("ticker").go()
        x.log((yield Call(x.use("payments").pay())))

    m = Machine({"ticker": ticker})
    m.open(Comp("App", uses=("payments", "ticker"), view=[text("pay", click=click)]), provide={"payments": Impl(payments), "clock": m.clock.impl()})
    m.run()
    m.click("pay")
    m.clock.advance(1000)
    return m


@scenario
def the_end_of_the_program():
    def stay(x):
        x.defer_in_mount(lambda: x.log("window: defer of mount"))

    def wait(x, name):
        try:
            yield sleep(x, 1000)
        finally:
            x.log(f"{name} ends")

    store = Comp("store", uses=("clock",), funcs={"go": lambda x: x.spawn(wait(x, "service")) and None})
    m = Machine({"store": store})
    m.open(
        Comp("App", uses=("store", "clock"), mounts=[stay, lambda x: x.use("store").go(), lambda x: wait(x, "window")], view=[text("app", disappear=logs("window: disappear"))]),
        provide={"clock": m.clock.impl()},
    )
    m.run()
    return m


@scenario
def services_take_their_places():
    """`store` uses `journal`, so `journal` is complete first and stands before it. At the end they go the other way round, in one turn: the
    watch of `journal` doesn't hear what `store` writes there last."""

    def there(x):
        x.defer_in_mount(lambda: (x.log(f"store ends with {x.count}"), x.use("journal").write("store is gone")))
        x.log("store")
        x.use("journal").write("store is there")

    def ready(x):
        x.defer_in_mount(lambda: x.log(f"journal ends with {len(x.lines)} lines"))
        x.log("journal")

    def shown(x):
        x.defer_in_mount(lambda: x.log("window ends"))
        x.log("window")

    def write(x, line):
        x.set(lines=(*x.lines, line))

    store = Comp("store", uses=("journal",), state={"made": logs("make store"), "count": 0}, funcs={"add": lambda x: x.set(count=x.count + 1)}, mounts=[there])
    journal = Comp("journal", funcs={"write": lambda x, line: None})
    numbered = Comp(
        "Numbered",
        state={"made": logs("make journal"), "lines": ()},
        funcs={"write": write},
        watches=[(lambda x: x.lines[-1] if x.lines else "", lambda x: x.log(f"{len(x.lines)}: {x.lines[-1]}"))],
        mounts=[ready],
    )
    m = Machine({"store": store, "journal": journal})
    m.open(Comp("App", uses=("store",), mounts=[shown], view=[text("add", click=lambda x: x.use("store").add())]), provide={"journal": Impl(numbered)})
    m.run()
    m.click("add")
    return m


@scenario
def the_time_between_two_frames():
    def turn(x):
        start = x.use("clock").now()
        for _ in range(3):
            time = yield x.use("clock").frame()
            x.log(f"{time:g}, at {x.use('clock').now() - start:g}")
        yield sleep(x, 10)
        time = yield x.use("clock").frame()
        x.log(f"{time:g}, at {x.use('clock').now() - start:g}")

    m = Machine()
    m.open(Comp("App", uses=("clock",), mounts=[turn], view=[text("turning")]), provide={"clock": m.clock.impl()})
    m.run()
    m.clock.advance(20)
    m.trace.append("20")
    m.clock.advance(100)
    return m


@scenario
def tasks_of_a_service():
    """Who owns a task is seen by what is cancelled with the screen."""

    def add(x, name):
        end = "cancelled"
        try:
            yield sleep(x, 400)
            x.set(items=(*x.items, name))
            end = "saved"
        finally:
            x.log(f"{name}: {end}")

    def read(x):
        try:
            yield sleep(x, 1000)
        finally:
            x.log("reading ends")
        return len(x.items)

    def later(x, name):
        """A function of a module: it runs for its caller, and what it calls in the store belongs to the store."""
        try:
            yield sleep(x, 100)
            m.call(x, lambda x: x.use("store").add(name))
            yield sleep(x, 1000)
        finally:
            x.log("later ends")

    def wait(x, name):
        yield Call(x.use("store").add(name))

    store = Comp("store", uses=("clock",), state={"items": ()}, funcs={"add": add, "read": read})
    screen = Comp(
        "Screen",
        uses=("store", "clock"),
        loads={"all": Load((), lambda x: x.use("store").read())},
        view=[
            text("call", click=lambda x: x.use("store").add("called")),
            text("spawn", click=lambda x: x.spawn(x.use("store").add("spawned")) and None),
            text("await", click=lambda x: wait(x, "awaited")),
            text("own", click=lambda x: x.spawn(wait(x, "by its own function")) and None),
            text("module", click=lambda x: later(x, "from a module")),
            text("close", click=lambda x: x.emit("close")),
        ],
    )
    m = Machine({"store": store})
    m.open(
        Comp(
            "App",
            uses=("store",),
            state={"open": True},
            view=[
                If(lambda x: x.open, [Use(screen, on={"close": lambda x: x.set(open=False)})]),
                text("open", click=lambda x: x.set(open=True)),
            ],
        ),
        provide={"clock": m.clock.impl()},
    )
    m.run()
    for name in ("call", "spawn", "await", "own", "module"):
        m.trace.append(f"-- {name}")
        m.click(name)
        m.clock.advance(200)
        m.click("close")
        m.clock.advance(400)
        m.click("open")
    m.trace.append("-- the end")
    m.click("call")
    return m


# --------------------------------------------------------------------------------------------------------------------


def write(name, lines):
    """Puts the model's log into the scenario. To be read, and compared with the text, before anyone believes it."""
    path = FOLDER / f"{name}.mos"
    path.write_text(path.read_text().rsplit("/* log", 1)[0] + "\n".join(["/* log", *lines, "*/"]) + "\n")


def expected(name):
    """The lines of the comment `/* log … */` at the end of the scenario's Mosaic file."""
    source = (FOLDER / f"{name}.mos").read_text()
    return [line.strip() for line in source.rsplit("/* log", 1)[1].split("*/")[0].strip().splitlines()]


class Checked(Machine):
    """After every turn, the views must be what the code gives now, and nothing that is gone is in the tree."""

    def turn(self, cause):
        super().turn(cause)
        if self.stopped:
            return
        for i in self.instances():
            assert not i.gone
            for r in self.view_code(i):
                if r.waits:
                    continue
                last, now = getattr(r, "last", None), self.evaluate(r)
                assert identical(last, now, functions=True), (last, now)

    def evaluate(self, reaction):
        reaction.last = super().evaluate(reaction)
        return reaction.last


def random_programs(seeds):
    """Programs made of random parts, with random input. The rules must have an answer to everything: a turn ends or stops, the
    same input gives the same result, and the views are right after every turn. Some values can't be worked out all the time, but nothing
    reads them then, or what does goes away in the same turn. So no program stops because of them."""

    def build(rng, depth):
        def act(x):
            for _ in range(rng.choice([1, 1, 2])):
                what = rng.randrange(6)
                if what < 3:
                    x.set(**{rng.choice("ab"): rng.randrange(4) if rng.random() < 0.9 else x.a + x.b + 1})
                elif what == 3:
                    x.reload("load")
                elif what == 4:
                    x.emit("told", rng.randrange(4))
                else:
                    x.use("shared").put(rng.randrange(4))

        def work(x):
            try:
                for _ in range(rng.randrange(3)):
                    if rng.random() < 0.5:
                        yield sleep(x, rng.randrange(3) * 10)
                    else:
                        yield All(rest(x), rest(x))
                    if rng.random() < 0.3:
                        act(x)
            finally:
                if rng.random() < 0.3:
                    act(x)

        def rest(x):
            yield sleep(x, rng.randrange(3) * 10)

        inner = build(rng, depth - 1) if depth else None
        a, b = rng.sample("ab", 2)
        parts = [text(lambda x: f"{x.a} {x.b} {x.use('shared').v} {x.width}", click=act, appear=act if rng.random() < 0.2 else logs(""))]
        if inner:
            use = lambda: Use(inner, {"p": lambda x: getattr(x, a), "children": [text(lambda x: x.b), *([Use(leaf)] if rng.random() < 0.5 else [])]}, {"told": lambda x, v: x.set(**{b: v})})
            parts += [
                If(lambda x: getattr(x, a) > 1, [use()], [use()] if rng.random() < 0.5 else []),
                For(lambda x: [(x.a + i) % 5 for i in range(x.b)], "i", [use()], key=(lambda i: i) if rng.random() < 0.5 else None),
                Provide("shared", Impl(shared), [use()]) if rng.random() < 0.3 else use(),
            ]
        if rng.random() < 0.5:
            parts += [
                If(lambda x: x.b > 0, [text(lambda x: f"{x.share} {x.twice}")]),
                text(lambda x: x.twice if x.b else "none"),
                For(lambda x: range(x.b), "i", [text(lambda x: f"{item(range(x.b), x.i)} {x.twice}")]),
            ]
        if rng.random() < 0.5:
            parts.append(For(lambda x: range(x.use("shared").v), "i", [Use(mark, {"i": lambda x: x.i})]))
        if rng.random() < 0.5:
            parts.append(Slot(lambda x: x.children))
        if rng.random() < 0.5:
            limit = rng.randrange(1255, 1285)
            narrow = [Use(leaf)] if rng.random() < 0.5 else []
            parts.append(rng.choice([If(lambda x: x.width < limit, narrow, [text(lambda x: x.width), Use(leaf)]), For(lambda x: range(x.width % 3), "i", [Use(leaf)])]))
        return Comp(
            f"C{depth}",
            uses=("clock", "shared"),
            props={"p": 0, "children": None},
            state={"a": rng.randrange(3), "b": rng.randrange(3)},
            computed={"share": lambda x: divided(x.a, x.b), "twice": lambda x: 2 * x.share},
            loads={"load": Load((a, "p"), work)},
            watches=[(lambda x: x.p + x.a, work if rng.random() < 0.5 else act)] if rng.random() < 0.6 else [],
            mounts=[work] if rng.random() < 0.5 else [],
            view=[Node("box", {"pad": lambda x: x.a}, parts, {"disappear": act} if rng.random() < 0.3 else {})],
        )

    def own(x):
        return item(range(x.use("shared").v), x.i)

    # Whatever this one names is only there as long as it is itself, and anybody can take that away.
    mark = Comp(
        "Mark",
        uses=("shared",),
        props={"i": 0},
        computed={"own": own},
        loads={
            "given": Load(("shared.v", "i"), lambda x: x.log(f"given {own(x)}"), own),
            "named": Load(("own",), lambda x: x.log(f"named {x.own}")),
        },
        watches=[(own, lambda x: x.log(f"now {own(x)}"))],
        view=[text(lambda x: x.i)],
    )
    leaf = Comp("Leaf", uses=("shared",), view=[text(lambda x: x.use("shared").v, disappear=lambda x: x.use("shared").put(1))])
    shared = Comp("shared", state={"v": 0}, funcs={"put": lambda x, v: x.set(v=v)}, uses=())
    ends = {}
    for seed in seeds:
        results = []
        for kind in (Machine, Checked):
            rng = random.Random(seed)
            m = kind({"shared": shared})
            m.open(build(rng, 2), {"p": 0}, on={}, provide={"clock": m.clock.impl()})
            m.run()
            for _ in range(6):
                nodes = [n for w in m.windows for n in m.all_nodes(w) if "click" in n.decl.on]
                assert all(not n.gone for n in nodes)
                if nodes and rng.random() < 0.6:
                    m.event(rng.choice(nodes), "click")
                    m.run()
                else:
                    m.clock.advance(rng.randrange(30))
            if not m.stopped:
                m.end()
                assert not m.timers or m.stopped, "a timer outlives the program"
            results.append((m.trace, m.frames))
        assert str(m.stopped) in ("None", "turn.endless"), f"seed {seed} stops with {m.stopped}"
        for other in results[1:]:
            assert results[0] == other, f"seed {seed} gives two results"
        ends[str(m.stopped)] = ends.get(str(m.stopped), 0) + 1
    return ends


def main():
    names = [a for a in sys.argv[1:] if not a.startswith("-")]
    wrong = 0
    files = {f.stem for f in FOLDER.glob("*.mos")}
    for name in sorted(files ^ set(SCENARIOS)):
        print(f"{name}: is only in {'scenarios/' if name in files else 'check_turns.py'}")
        wrong += 1
    for name in names or SCENARIOS:
        m = SCENARIOS[name]()
        m.end()  # as at the end of a test
        if "-v" in sys.argv:
            print(name, *m.trace, *m.frames, sep="\n    ")
        want = expected(name) if name in files else None
        if "--write" in sys.argv:
            write(name, m.trace)
        elif m.trace != want:
            wrong += 1
            print(f"{name}: the log is", *m.trace, "instead of", *(want or ["nothing"]), sep="\n    ")
    if not names:
        print("random programs:", random_programs(range(60)))
        print(f"{len(SCENARIOS)} scenarios, {wrong} wrong")
    return wrong > 0


if __name__ == "__main__":
    sys.exit(main())
