"""A small executable model of chapters 14 and 15 of the specification: how a program runs.

It follows the rules literally and does nothing to be fast. Names of functions are the names of the algorithms in the
text. Programs are written in Python: a component is a `Comp`, a piece of code is a function of `x`, through which it
reads cells (`x.count`), writes them (`x.set(count=1)`), sends events (`x.emit("close")`) and calls services
(`x.use("cart").add(3)`). An async function is a generator, `await f()` is `yield Call(f(x))`, and `defer` is `try … finally`.

`check_turns.py` runs nasty programs on it.
"""

import math
import weakref
from dataclasses import dataclass, field, fields, is_dataclass
from types import GeneratorType

ROUNDS = 100  # in one turn, and turns after the layouts of one frame
FRAMES = 100  # without new input, in a test
MOMENTS = 10_000  # turns at one moment of a TestClock
TEST_FRAME = 16.0  # ms between frames of a TestClock


class Stop(Exception):
    def __init__(self, code, message=""):
        super().__init__(f"{code}: {message}" if message else code)
        self.code = code


def identical(a, b, functions=None):
    """As in chapter 4: NaN is identical to itself, and 0.0 isn't to -0.0. Functions and views are identical only to themselves, or
    all of them are, when `functions` is true."""
    if callable(a) or isinstance(a, View):
        return bool(functions) if callable(b) or isinstance(b, View) else False
    if type(a) is not type(b):
        return False
    if isinstance(a, float):
        return a == b and math.copysign(1, a) == math.copysign(1, b) or a != a and b != b
    if isinstance(a, (list, tuple)):
        return len(a) == len(b) and all(identical(x, y, functions) for x, y in zip(a, b))
    return isinstance(a, Stop) or a == b  # a cell without a value is like any other one


def names_in(code, texts=False):
    """The names that stand in a function, and in those inside of it. With `texts` also its texts, because one names a service."""
    names, todo = set(), [getattr(code, "__code__", None)]
    while todo:
        c = todo.pop()
        if c:
            names.update(c.co_names)
            names.update(k for k in c.co_consts if texts and isinstance(k, str))
            todo += [k for k in c.co_consts if hasattr(k, "co_names")]
    return names


def codes_in(x):
    """The functions in a part of a program, without those of the components that it shows."""
    if isinstance(x, dict):
        x = [*x.values()]
    if isinstance(x, (list, tuple)):
        for part in x:
            yield from codes_in(part)
    elif is_dataclass(x):
        yield from codes_in([getattr(x, f.name) for f in fields(x) if not isinstance(getattr(x, f.name), Comp)])
    elif callable(x):
        yield x


# --------------------------------------------------------------------------------------------------------------------
# Programs
# --------------------------------------------------------------------------------------------------------------------


@dataclass
class Comp:
    """A component, or an implementation of a service. Cells keep the order in which they are written."""

    name: str
    props: dict = field(default_factory=dict)  # name → default
    state: dict = field(default_factory=dict)  # name → function of x
    computed: dict = field(default_factory=dict)
    loads: dict = field(default_factory=dict)  # `async computed`: name → Load
    watches: list = field(default_factory=list)  # (value, body)
    mounts: list = field(default_factory=list)
    view: list = field(default_factory=list)
    funcs: dict = field(default_factory=dict)  # of a service, for others
    uses: tuple = ()  # services and contexts, in the order in which they are first named


@dataclass
class Load:
    inputs: tuple  # names of cells; "cart.items" is a cell of a service
    call: object  # function of x that gives a generator, or a value when the function never waits
    args: object = None  # function of x that evaluates the arguments and nothing else; only needed if they could stop the program


@dataclass
class Node:
    kind: str
    attrs: dict = field(default_factory=dict)  # name → value or function of x
    children: list = field(default_factory=list)
    on: dict = field(default_factory=dict)


@dataclass
class Use:
    comp: Comp
    props: dict = field(default_factory=dict)  # a list is a block: children or another slot
    on: dict = field(default_factory=dict)


@dataclass
class If:
    cond: object
    then: list
    other: list = field(default_factory=list)
    name: str = ""  # bound to the value of `cond`, as in `if let`


@dataclass
class For:
    items: object
    name: str
    body: list
    key: object = None  # function of the item


@dataclass
class Slot:
    value: object  # function of x that gives a View, a string or None


@dataclass
class Provide:
    name: str
    value: object  # function of x for a context, Impl for a service
    body: list


@dataclass
class Impl:
    """`Bank(answer: …)`: an implementation that is made when it is first needed."""

    comp: Comp
    props: dict = field(default_factory=dict)
    inst: object = None
    place: object = None  # where in the tree it goes
    making: bool = False


# What an async function yields.
@dataclass
class Call:
    code: object


class All:
    def __init__(self, *codes):
        self.codes = codes


@dataclass
class Join:
    task: object


@dataclass
class Op:
    name: str
    begin: object  # called with the operation when it starts
    drop: object = lambda op: None


TEXT = [Node("text", {"text": lambda x: x.text})]


# --------------------------------------------------------------------------------------------------------------------
# Configurations
# --------------------------------------------------------------------------------------------------------------------


class Cell:
    def __init__(self, name, value=None):
        self.name, self.value, self.version = name, value, 0

    def set(self, value):
        """The version counts the changes: a value that is identical to the last one isn't one."""
        self.version += not identical(self.value, value)
        self.value = value


class Reaction:
    """Pure code that is run again when a cell that it depends on has changed: a computed cell, a watched value, or view code, which has
    `apply`."""

    def __init__(self, code, x, apply=None):
        self.code, self.x, self.apply = code, x, apply
        self.reads, self.due = {}, False  # cells and the versions that they had
        self.waits = None  # the instance whose size it waits for


class Computed(Cell):
    def __init__(self, name, code, x):
        super().__init__(name)
        self.reaction, self.known = Reaction(code, x), False


class Frame:
    """An instance or a block instance: cells and contents that come and go together."""

    def __init__(self, inst, outer, scope):
        self.inst = inst or self  # whose code this is
        self.outer = outer  # the block around it in the source, whose cells it sees
        self.scope = scope  # of the place where it is shown
        self.cells, self.contents, self.gone = {}, [], False


class Instance(Frame):
    def __init__(self, comp, scope):
        super().__init__(None, None, scope)
        self.comp, self.on, self.at = comp, {}, None
        self.blocks = []  # live block instances of its blocks, wherever they are shown
        self.links, self.asked, self.inputs, self.runs = {}, set(), {}, {}
        self.watches, self.tasks, self.finished_mounts = [], [], []
        self.width, self.height = Cell("self.width"), Cell("self.height")
        self.known, self.sized = False, False  # whether it has a size, and whether it was told another one in this frame
        self.room = 0  # the width that its place in the parent offers, for the time in which it has no root view
        self.late = set()  # `async computed`s that wait for the size
        self.reactions = []  # that set its properties


class SceneNode:
    def __init__(self, decl, frame):
        self.decl, self.frame = decl, frame
        self.values, self.contents, self.reactions = {}, [], []
        self.gone, self.size, self.sent_size, self.sized = False, None, None, False


class Spot:
    """Where blocks appear: an `if`, `for`, slot or `provide`."""

    def __init__(self, decl, frame, scope):
        self.decl, self.frame, self.scope = decl, frame, scope
        self.contents, self.shown, self.reactions = [], None, []


@dataclass
class View:
    """A `View` value: a block, and the frame around it in the source."""

    block: list
    frame: Frame


class Task:
    def __init__(self, owner, code):
        self.owner, self.code = owner, code
        self.state = "running"  # then "waiting", "ready", "done" or "cancelled"
        self.value, self.calls, self.left, self.op = None, [], 0, None
        self.awaiters, self.told, self.result = [], None, lambda: None
        self.kept = None  # `defer`s in the outermost block of a mount


class Scope:
    """One level of provided services and contexts, and the level around it."""

    def __init__(self, around, entries, hidden=None):
        self.around, self.entries, self.hidden = around, entries, hidden

    def find(self, name):
        """The level that has an entry for `name`, from the inside out."""
        level = self
        while level and (name not in level.entries or name == level.hidden):
            level = level.around
        return level

    def without(self, name):
        """What an implementation of `name` sees that is provided on this level: everything but itself."""
        return Scope(self.around, self.entries, hidden=name)


class X:
    """What code sees: the cells of its frame and of the frames around it, and what it can do."""

    def __init__(self, machine, frame):
        self.__dict__.update(_m=machine, _frame=frame)

    def __getattr__(self, name):
        return self._m.read(self._m.find(self._frame, name))

    def set(self, **cells):
        for name, value in cells.items():
            self._m.find(self._frame, name).set(value)

    @property
    def width(self):
        """`self.width`. As long as it is unknown, it reads as the width of the window."""
        i = self._frame.inst
        width = self._m.read(i.width)
        return width if i.known else self._m.read(self._m.window)

    @property
    def height(self):
        """`self.height`, in the same way."""
        i = self._frame.inst
        height = self._m.read(i.height)
        return height if i.known else self._m.read(self._m.window_height)

    def use(self, name):
        i = self._frame.inst
        return Service(self._m, i.links.get(name) or self._m.service(i.scope, name))

    def log(self, text):
        self._m.trace.append(text)

    def emit(self, event, *args):
        """Calls the handler. Nobody hears an instance that is removed."""
        handler, x = (None, None) if self._frame.inst.gone else self._frame.inst.on.get(event, (None, None))
        return self._m.call(x, handler, *args) if handler else None

    def spawn(self, code):
        return self._m.start(self._frame.inst, code)

    def reload(self, name):
        self._frame.inst.asked.add(name)

    def view(self, block):
        return View(block, self._frame)

    def defer_in_mount(self, code):
        self._m.running[-1].kept.append(code)


class Service:
    """A service as others see it: its functions, and its cells to read."""

    def __init__(self, machine, inst):
        self.__dict__.update(_m=machine, _inst=inst)

    def __getattr__(self, name):
        func = self._inst.comp.funcs.get(name)
        x = X(self._m, self._inst)

        def call(*args):
            result = func(x, *args)
            if isinstance(result, GeneratorType):
                self._m.homes[result] = self._inst
            return result

        return call if func else getattr(x, name)


# --------------------------------------------------------------------------------------------------------------------
# The machine
# --------------------------------------------------------------------------------------------------------------------


class Machine:
    def __init__(self, defaults=None):
        self.time, self.numbers = 0.0, 0
        self.ready, self.timers, self.operations = [], [], []
        self.ending = []  # what is removed and waits for its end, with the nodes in it that listen to it
        self.input = []
        self.trace, self.frames, self.stopped = [], [], None
        self.tracking, self.running = [], []
        self.homes = weakref.WeakKeyDictionary()  # of calls of async functions of services: the instance
        self.fresh = []  # instances and nodes that wait for their first layout
        self.clock = Clock(self)
        self.defaults = {"clock": self.clock.comp, **(defaults or {})}
        self.window, self.window_height = Cell("window.width", 1280), Cell("window.height", 800)
        self.services, self.windows = [], []  # the top of the tree, in this order
        self.base = Scope(None, {})  # default implementations, made when needed
        self.root = Scope(self.base, {})  # what `app` or `with` provides
        self.painted, self.appeared, self.there = None, set(), set()
        self.sides = {}  # which sides of their size components use
        self.phase = "quiet"

    # Cells ----------------------------------------------------------------------------------------------------------

    def find(self, frame, name):
        while frame:
            if name in frame.cells:
                return frame.cells[name]
            if name == "window_width":
                return self.window
            if frame is frame.inst and name in frame.links:
                return frame.links[name]
            frame = frame.outer
        raise AttributeError(name)

    def read(self, cell):
        if isinstance(cell, Computed) and (not cell.known or self.stale(cell.reaction)):
            self.compute(cell)
        if self.tracking:
            self.tracking[-1][cell] = cell.version
        if isinstance(cell.value, Stop):
            raise cell.value
        return cell.value

    def compute(self, cell):
        """Evaluates a computed cell. If its code stops, the cell has no value from then on, which stops only those who read it."""
        try:
            value = self.evaluate(cell.reaction)
        except Stop as stop:
            value = stop
        if cell.known:
            cell.set(value)
        cell.value, cell.known = value, True  # the first value isn't a change

    def version(self, cell):
        """The version that a cell has now. One that was never evaluated has had no changes."""
        if isinstance(cell, Computed) and cell.known and self.stale(cell.reaction):
            self.compute(cell)
        return cell.version

    def evaluate(self, reaction):
        self.tracking.append({})
        reaction.waits = None
        try:
            return reaction.code(reaction.x) if callable(reaction.code) else reaction.code
        finally:
            reaction.reads = self.tracking.pop()
            if reaction.apply and reaction.x:
                for cell in self.named(reaction.x._frame, reaction.code):
                    reaction.reads.setdefault(cell, cell.version)

    def named(self, frame, code):
        """The cells that the text of code names, directly or in functions of services that it calls, whatever ran last."""
        names, links = names_in(code, texts=True), frame.inst.links
        for name in names:
            around = frame
            while around and name not in around.cells:
                around = around.outer
            if around:
                yield around.cells[name]
            used = links.get(name)
            if isinstance(used, Cell):
                yield used
            elif used:
                yield from (used.cells[n] for n in names if n in used.cells)
                for n in names & used.comp.funcs.keys():
                    yield from self.named(used, used.comp.funcs[n])

    def stale(self, reaction):
        """A cell that it depends on has another version now, or the size that it waited for is known."""
        if reaction.waits:
            return reaction.waits.known
        return any(self.version(c) != v for c, v in reaction.reads.items())

    def must_wait(self, i, *codes):
        """Waiting for a size: the size is unknown, and one of the pieces of code needs it."""
        return not i.known and any(self.needs_size(i, code) for code in codes)

    def needs_size(self, i, code, seen=()):
        """Its text has `x.width` or `x.height`, or the name of a computed value or function of the component whose text does."""
        names = names_in(code)
        others = {n: c for n, c in {**i.comp.computed, **i.comp.funcs}.items() if n in names and n not in seen}
        return bool(names & {"width", "height"}) or any(self.needs_size(i, c, (*seen, n)) for n, c in others.items())

    # Running code ---------------------------------------------------------------------------------------------------

    def call(self, x, code, *args):
        """Code that isn't awaited: a handler, or a function that a handler calls. A generator becomes a task."""
        kept, self.tracking = self.tracking, []
        result = code(x, *args)
        if isinstance(result, GeneratorType):
            result = self.start(x._frame.inst, result)
        self.tracking = kept
        return result

    def start(self, owner, code, told=None, mount=False):
        """T-Start: a task runs at once, up to its first wait. It belongs to the instance whose function it runs, which is `owner` unless the
        function is one of a service. An `async computed`, which is told the result, awaits its call and so owns it in any case."""
        home = self.homes.get(code) if isinstance(code, GeneratorType) and not told else None
        owner = home or owner
        t = Task(owner, code)
        t.told, t.kept = told, [] if mount else None
        owner.tasks.append(t)
        self.go_on(t)
        if owner.gone:
            self.cancel(t)  # T-Late
        return t

    def go_on(self, t):
        """Runs a task until it finishes or waits."""
        value, t.state = t.result(), "running"
        self.running.append(t)
        kept, self.tracking = self.tracking, []
        try:
            while True:
                if not isinstance(t.code, GeneratorType):  # a function that never waits
                    self.finish(t, t.code)
                    return
                wait = t.code.send(value)
                if self.wait_for(t, wait):
                    t.state = "waiting"
                    return
                value = t.result()
        except StopIteration as end:
            self.finish(t, end.value)
        finally:
            self.running.pop()
            self.tracking = kept

    def wait_for(self, t, wait):
        """T-Await: starts what is awaited. False when nothing has to be waited for."""
        if isinstance(wait, Op):
            t.op = wait
            wait.task, wait.number = t, self.next_number()
            wait.begin(wait)
            return True
        if isinstance(wait, Join):
            tasks = [wait.task]
            t.result = lambda: wait.task.value
        else:
            codes = [wait.code] if isinstance(wait, Call) else wait.codes
            t.calls = []
            for code in codes:
                call = Task(t.owner, code)
                t.calls.append(call)
                self.go_on(call)
            tasks = t.calls
            t.result = lambda: tasks[0].value if isinstance(wait, Call) else tuple(c.value for c in tasks)
        t.left = 0
        for other in tasks:
            if other.state != "done":
                t.left += 1
                other.awaiters.append(t)
        return t.left > 0

    def finish(self, t, value):
        """T-Finish"""
        t.state, t.value = "done", value
        if t in t.owner.tasks:
            t.owner.tasks.remove(t)
        if t.kept:
            t.owner.finished_mounts.append(t)
        if t.told:
            t.told(value)
        for a in t.awaiters:
            a.left -= 1
            if a.left == 0 and a.state != "cancelled":
                a.state = "ready"
                self.ready.append(a)

    def cancel(self, t):
        """T-Cancel: from the inside out, newest first."""
        if t.state in ("done", "cancelled"):
            return
        assert t.state != "running", "a running task was cancelled"
        t.state = "cancelled"
        if t in t.owner.tasks:
            t.owner.tasks.remove(t)
        for call in reversed(t.calls):
            self.cancel(call)
        if t.op:
            t.op.drop(t.op)
        if t in self.ready:
            self.ready.remove(t)
        if isinstance(t.code, GeneratorType):
            self.running.append(t)
            t.code.close()
            self.running.pop()
        self.run_kept(t)

    def run_kept(self, t):
        for code in reversed(t.kept or []):
            code()
        t.kept = None

    def resume(self, t, result=None):
        if t.op:
            t.op, t.result = None, lambda: result
        self.go_on(t)

    def next_number(self):
        self.numbers += 1
        return self.numbers

    # Scopes and services --------------------------------------------------------------------------------------------

    def service(self, scope, name):
        """The instance of a service in a scope, made when it is first needed."""
        level = scope.find(name)
        if level is None:
            level = self.base
            level.entries[name] = Impl(self.defaults[name])
        impl = level.entries[name]
        if impl.inst is None:
            # A default implementation sees what the program provides; a provided one sees everything but itself.
            impl.inst = Instance(impl.comp, self.root if level is self.base else level.without(name))
            if impl.place is not None:
                impl.place.insert(0, impl.inst)
            impl.making = True
            self.create(impl.inst, impl.props, None)
            impl.making = False
            if impl.place is None:
                self.services.append(impl.inst)  # after those that it uses
        assert not impl.making, "services that need each other in a circle: an error before the program runs"
        return impl.inst

    def is_service(self, scope, name):
        level = scope.find(name)
        return isinstance(level.entries[name] if level else self.defaults[name], (Impl, Comp))

    def context(self, scope, name):
        level = scope.find(name)
        return level.entries[name] if level else Cell(name, self.defaults[name])

    # Making and removing --------------------------------------------------------------------------------------------

    def create(self, i, props, frame):
        """Creating an instance."""
        c, x = i.comp, X(self, i)
        given = {**c.props, **props}  # 1
        for name, value in given.items():
            i.cells[name] = Cell(name)
            if isinstance(value, list):
                value = View(value, frame)
            r = Reaction(value, frame and X(self, frame), i.cells[name].set)
            r.apply(self.evaluate(r))
            i.reactions.append(r)
        for name in c.uses:  # 2
            i.links[name] = (self.service if self.is_service(i.scope, name) else self.context)(i.scope, name)
        for name, code in c.computed.items():
            i.cells[name] = Computed(name, code, x)
        for name in c.loads:
            i.cells[name], i.cells[name + ".value"] = Cell(name, "loading"), Cell(name + ".value")
        for name, code in c.state.items():  # 3
            i.cells[name] = Cell(name, code(x) if callable(code) else code)
        for name, load in c.loads.items():
            waits = self.must_wait(i, load.call, *(c.computed.get(cell) for cell in load.inputs))
            (i.late if waits else i.asked).add(name)
        i.contents = self.make_all(c.view, i, i.scope)  # 4
        for value, body in c.watches:  # 5
            w = Reaction(value, x)
            w.body, w.run, w.known = body, None, None
            if self.must_wait(i, value):
                w.waits = i
            else:
                w.known = self.evaluate(w)
            i.watches.append(w)
        if c.mounts:
            self.fresh.append(i)

    def make_all(self, block, frame, scope):
        return [self.make(decl, frame, scope) for decl in block]

    def make(self, decl, frame, scope):
        """Views from first to last, each completely before the next."""
        x = X(self, frame)
        if self.must_wait(frame.inst, *self.choices(decl)):
            spot = Spot(decl, frame, scope)
            r = Reaction(None, x, lambda _: spot.contents.append(self.make(decl, frame, scope)))
            r.waits = frame.inst
            spot.reactions.append(r)
            return spot
        if isinstance(decl, Node):
            n = SceneNode(decl, frame)
            for name, code in decl.attrs.items():
                r = Reaction(code, x, lambda v, name=name: n.values.update({name: v}))
                r.apply(self.evaluate(r))
                n.reactions.append(r)
            n.contents = self.make_all(decl.children, frame, scope)
            if "appear" in decl.on or "disappear" in decl.on:
                self.fresh.append(n)
            return n
        if isinstance(decl, Use):
            i = Instance(decl.comp, scope)
            i.on = {event: (handler, x) for event, handler in decl.on.items()}
            i.at = frame
            self.create(i, decl.props, frame)
            return i
        spot = Spot(decl, frame, scope)
        if isinstance(decl, Provide):
            b = Frame(frame.inst, frame, None)
            if isinstance(decl.value, Impl):
                entry = Impl(decl.value.comp, decl.value.props, place=spot.contents)
            else:
                entry = Cell(decl.name)
                r = Reaction(decl.value, x, entry.set)
                r.apply(self.evaluate(r))
                spot.reactions.append(r)
            b.scope = Scope(scope, {decl.name: entry})
            frame.inst.blocks.append(b)
            spot.contents.append(b)
            b.contents = self.make_all(decl.body, b, b.scope)
            return spot
        code = {If: "cond", For: "items", Slot: "value"}[type(decl)]
        r = Reaction(getattr(decl, code), x, lambda value: self.show(spot, value))
        spot.reactions.append(r)
        r.apply(self.evaluate(r))
        return spot

    def choices(self, decl):
        """The code on which it depends which instances there are, and what they get."""
        if isinstance(decl, Use):
            return decl.props.values()
        code = {If: "cond", For: "items", Slot: "value", Provide: "value"}.get(type(decl))
        return [getattr(decl, code)] if code else []

    def make_block(self, spot, block, frame, scope, **cells):
        b = Frame(frame.inst, frame, scope)
        b.cells = {name: Cell(name, value) for name, value in cells.items()}
        frame.inst.blocks.append(b)
        b.contents = self.make_all(block, b, scope)
        return b

    def show(self, spot, value):
        """Brings an `if`, `for` or slot up to date with a new value."""
        decl, frame = spot.decl, spot.frame
        if isinstance(decl, For):
            return self.show_items(spot, list(value))
        if isinstance(decl, If):
            which = "then" if value not in (False, None) else "other"
            block, owner = getattr(decl, which), frame
            cells = {decl.name: value} if decl.name and which == "then" else {}
            same = spot.shown == which
        else:
            cells = {"text": value} if isinstance(value, str) else {}
            block, owner = (value.block, value.frame) if isinstance(value, View) else (TEXT if cells else [], frame)
            which = (id(block) if block else None, owner)
            same = spot.shown == which
        if same:
            if cells:
                self.set_cells(spot.contents[0], cells)
            return
        for old in reversed(spot.contents):
            self.remove(old)
        spot.contents.clear()
        spot.shown = which
        if not block:
            return
        spot.contents.append(self.make_block(spot, block, owner, spot.scope, **cells))

    def show_items(self, spot, items):
        decl = spot.decl
        keys = []
        for position, item in enumerate(items):
            key = decl.key(item) if decl.key else position
            keys.append((key, sum(k == key for k, _ in keys)))
        old = dict(zip(spot.shown or [], spot.contents))
        for key, b in reversed(list(old.items())):  # those that aren't matched go, last to first
            if key not in keys:
                self.remove(b)
        kept = {}
        for position, (key, item) in enumerate(zip(keys, items)):  # new ones are made
            if key not in old:
                kept[key] = self.make_block(spot, decl.body, spot.frame, spot.scope, **{decl.name: item})
        for key, item in zip(keys, items):  # the others get their item
            if key in old:
                kept[key] = old[key]
                self.set_cells(old[key], {decl.name: item})
        spot.shown, spot.contents = keys, [kept[key] for key in keys]

    def set_cells(self, frame, cells):
        """The pass itself sets cells: code that reads them is due in this pass."""
        for name, value in cells.items():
            cell = frame.cells[name]
            before = cell.version
            cell.set(value)
            if cell.version != before:
                for r in self.view_code(frame.inst):
                    if cell in r.reads or self.stale(r) and any(self.follows(c, cell) for c in r.reads):
                        r.due = True

    def follows(self, computed, cell):
        return isinstance(computed, Computed) and (cell in computed.reaction.reads or any(self.follows(c, cell) for c in computed.reaction.reads))

    def frames_in(self, x):
        """Instances and block instances directly in something, in tree order."""
        for item in x.contents:
            if isinstance(item, Frame):
                yield item
            else:
                yield from self.frames_in(item)

    def nodes_in(self, x):
        for item in x.contents:
            if isinstance(item, SceneNode):
                yield item
                yield from self.nodes_in(item)
            elif isinstance(item, Spot):
                continue  # its blocks are block instances of their own

    def remove(self, x):
        """Removing an instance or a block instance."""
        assert not self.ready, "something is removed while a task is ready"
        x.gone = True
        for inner in reversed(list(self.frames_in(x))):
            self.remove(inner)
        nodes = list(reversed(list(self.nodes_in(x))))
        for n in nodes:
            n.gone = True
        self.ending.append((x, [n for n in nodes if "disappear" in n.decl.on and n not in self.fresh]))
        if not isinstance(x, Instance):
            x.inst.blocks.remove(x)
        self.fresh = [f for f in self.fresh if not f.gone]

    def end_removed(self):
        """Ends everything that is removed, in this order. No other code of the program runs because of that."""
        while self.ending:
            x, hearing = self.ending.pop(0)
            is_instance = isinstance(x, Instance)
            while is_instance and x.tasks:  # 1
                self.cancel(x.tasks[-1])
            for n in hearing:  # 2
                self.call(X(self, n.frame), n.decl.on["disappear"])
            for t in reversed(x.finished_mounts if is_instance else []):  # 3
                self.run_kept(t)

    # Turns ----------------------------------------------------------------------------------------------------------

    def turn(self, cause):
        if self.stopped:
            return
        assert self.phase == "quiet", "a turn inside a turn"
        self.phase = "running"
        try:
            cause()
            self.settle()
        except Stop as stop:
            self.stop(stop.code)
        self.phase = "quiet"

    def instances(self):
        """Every live instance in tree order: services of the program, then the windows."""

        def inside(x):
            for item in x.contents:
                if isinstance(item, Instance):
                    yield item
                yield from inside(item)

        for top in self.services + self.windows:
            yield top
            yield from inside(top)

    def settle(self):
        """Finishing a turn."""
        for n in range(1, ROUNDS + 1):
            self.end_removed()
            while self.ready:
                self.resume(self.ready.pop(0))
            started = False
            for i in list(self.instances()):
                for w in i.watches:
                    if self.watch_is_due(w):
                        self.start_watch(i, w)
                        started = True
            for i in list(self.instances()):
                for name in i.comp.loads:
                    if self.load_is_due(i, name):
                        self.start_load(i, name)
                        started = True
            if not started:
                for top in self.services + self.windows:
                    self.update(top)
            if not self.unfinished():
                late = self.first_put_off()
                if not late:
                    return
                if n < ROUNDS:
                    late()
        raise Stop("turn.endless")

    def unfinished(self):
        return bool(self.ending or self.ready) or any(
            any(map(self.watch_is_due, i.watches))
            or any(self.load_is_due(i, name) for name in i.comp.loads)
            or any(map(self.stale, self.view_code(i)))
            for i in self.instances()
        )

    def first_put_off(self):
        """What starts the first watch or async computed value that is put off. A watch stops the program then."""
        for i in self.instances():
            for w in i.watches:
                if self.watch_is_due(w) is None:
                    return lambda: self.start_watch(i, w)
        for i in self.instances():
            for name in i.comp.loads:
                if self.load_is_due(i, name) is None:
                    return lambda: self.start_load(i, name)

    def watch_is_due(self, w):
        """The watched value differs from the one that it remembers. None if it can't be worked out: then the watch is put off."""
        if w.waits or not self.stale(w):
            return False
        reads = w.reads
        try:
            if identical(w.known, self.evaluate(w)):
                return False
            due = True
        except Stop:
            due = None
        w.reads = reads
        return due

    def start_watch(self, i, w):
        w.known = self.evaluate(w)
        if w.run:
            self.cancel(w.run)
        run = self.call(X(self, i), w.body)
        w.run = run if isinstance(run, Task) else None

    def input_cells(self, i, name):
        for cell in i.comp.loads[name].inputs:
            service, _, member = cell.rpartition(".")
            yield self.find(i.links[service] if service in i.links else i, member if service in i.links else cell)

    def input_value(self, cell):
        """The value of an input. If its code would stop the program, that stands in its place, and counts as another value than all others."""
        try:
            return self.read(cell)
        except Stop as stop:
            return stop

    def load_is_due(self, i, name):
        """It was asked to reload, or an input differs. None if an input has no value then, or an argument: then it is put off."""
        now = {c: self.input_value(c) for c in self.input_cells(i, name)}
        if name in i.late:
            due = i.known
        else:
            due = name in i.asked or any(not identical(v, now[c], functions=True) for c, v in i.inputs[name].items())
        if not due:
            return False
        try:
            self.no_tracking(i.comp.loads[name].args or (lambda x: None), X(self, i))
        except Stop:
            return None
        return None if any(isinstance(v, Stop) for v in now.values()) else True

    def start_load(self, i, name):
        """Starts an async computed cell, in place of the run before."""
        i.asked.discard(name)
        i.late.discard(name)
        if i.runs.get(name):
            self.cancel(i.runs[name])
        i.cells[name].set("loading")
        i.inputs[name] = {c: self.input_value(c) for c in self.input_cells(i, name)}

        def told(result):
            i.cells[name].set(result if isinstance(result, tuple) and result[0] == "failed" else ("ready", result))
            if i.cells[name].value[0] == "ready":
                i.cells[name + ".value"].set(result)

        i.runs[name] = self.start(i, self.no_tracking(i.comp.loads[name].call, X(self, i)), told)

    def no_tracking(self, code, x):
        kept, self.tracking = self.tracking, []
        try:
            return code(x)
        finally:
            self.tracking = kept

    def view_code(self, i):
        """The view code of an instance, in all of its blocks, wherever they are shown."""

        def inside(contents):
            for item in contents:
                if isinstance(item, Instance):
                    yield from item.reactions
                elif not isinstance(item, Frame):
                    yield from item.reactions
                    yield from inside(item.contents)

        for frame in [i, *i.blocks]:
            yield from inside(frame.contents)

    def update(self, x):
        """Updating the views: one walk over the tree, each thing before what is in it. What is made on the way isn't out of date."""
        if x in self.services or x in self.windows:
            self.there = set(self.all_in_order(x))
        if x not in self.there:
            return
        for r in getattr(x, "reactions", []):
            if r.due:
                r.due = False
                r.apply(self.evaluate(r))
        if isinstance(x, Instance):
            for r in self.view_code(x):
                r.due = self.stale(r)
        for item in list(x.contents):
            self.update(item)

    # Frames ---------------------------------------------------------------------------------------------------------

    def frame_is_needed(self):
        self.layout()
        waits = any(self.has_new_size(x) for x in self.measured())
        new = any(n not in self.appeared for w in self.windows for n in self.all_nodes(w))  # also if it looks like what was there
        return bool(self.painted != self.picture() or self.fresh or waits or new) and not self.stopped

    def frame(self, time=None):
        """One frame. Without a time it is one of a test, where time stands still."""
        if time is not None:
            self.time = self.clock.time = max(self.time, time)
            for op in [op for op in self.operations if op.name == "frame"]:
                self.finished(op, self.time - op.since)
        for x in self.measured():
            x.sized = False
        turns = 0
        while not self.stopped:
            self.layout()
            cause = self.give_sizes if self.resized() else self.mount if self.fresh else None
            if not cause:
                self.painted = self.picture()
                self.frames.append(self.painted)
                self.appeared.update(n for w in self.windows for n in self.all_nodes(w))
                return
            if turns == ROUNDS:
                self.stop("turn.endless")
                return
            self.turn(cause)
            turns += 1

    def stop(self, code):
        self.stopped = Stop(code)
        self.trace.append(f"stops: {code}")

    def layout(self):
        """Enough of chapter 11 to have sizes that depend on each other: a node is as wide as `width` says, or fills its parent. What is in
        it is one below the other, and it is as high as `height` says, or as all of that."""

        def place(x, width):
            high = 0
            for item in x.contents:
                if isinstance(item, SceneNode):
                    wide, pad = item.values.get("width") or width, item.values.get("pad") or 0
                    inside = place(item, wide - 2 * pad) + 2 * pad
                    item.size = (wide, item.values.get("height") or inside)
                    high += item.size[1]
                else:
                    item.room = width
                    high += place(item, width)
            return high

        for w in self.windows:
            w.room = self.window.value
            place(w, w.room)

    def root_size(self, i):
        """The size of the root view, or of the box that stands in for it while it waits for this very size."""
        root = next(self.all_nodes(i), None)
        waits = not i.known and any(r.waits is i for r in self.view_code(i))
        return root.size if root else (i.room, 0) if waits else self.told_size(i)  # without a view it keeps the size that it had

    def all_nodes(self, x):
        for item in x.contents:
            if isinstance(item, SceneNode):
                yield item
            yield from self.all_nodes(item)

    def measured(self):
        """Instances that use their size, and nodes that listen to `resize`."""
        for x in [x for w in self.services + self.windows for x in self.all_in_order(w)]:
            if self.uses_size(x.comp) if isinstance(x, Instance) else isinstance(x, SceneNode) and "resize" in x.decl.on:
                yield x

    def uses_size(self, comp):
        """Which of `x.width` and `x.height` stand somewhere in the component."""
        if comp.name not in self.sides:
            self.sides[comp.name] = {side for code in codes_in(comp) for side in names_in(code) & {"width", "height"}}
        return self.sides[comp.name]

    def has_new_size(self, x):
        """Only the sides that an instance uses count. A node that listens to `resize` hears of both."""
        old, new = self.told_size(x), self.new_size(x)
        if old is None or new is None:
            return old != new
        sides = self.uses_size(x.comp) if isinstance(x, Instance) else {"width", "height"}
        return any(old[at] != new[at] for at, side in enumerate(("width", "height")) if side in sides)

    def resized(self):
        """Those with another size than they were told, and that weren't told one in this frame, not counting their first."""
        return [x for x in self.measured() if not x.sized and self.has_new_size(x)]

    def told_size(self, x):
        return ((x.width.value, x.height.value) if x.known else None) if isinstance(x, Instance) else x.sent_size

    def new_size(self, x):
        return self.root_size(x) if isinstance(x, Instance) else x.size

    def give_sizes(self):
        found = self.resized()
        for x in found:
            x.sized = self.told_size(x) is not None
        for i in [x for x in found if isinstance(x, Instance)]:
            width, height = self.root_size(i)
            i.width.set(width)
            i.height.set(height)
            i.known = True
        for w in [w for i in found if isinstance(i, Instance) for w in i.watches if w.waits]:
            w.known = self.evaluate(w)
        for n in found:
            if isinstance(n, SceneNode):
                n.sent_size = n.size
                self.call(X(self, n.frame), n.decl.on["resize"], n.size[0])

    def mount(self):
        order = [x for w in self.services + self.windows for x in self.all_in_order(w)]
        new, self.fresh = sorted(self.fresh, key=order.index), []
        for x in new:
            if isinstance(x, Instance):
                for body in x.comp.mounts:
                    self.start(x, as_async(body, X(self, x)), mount=True)
            elif "appear" in x.decl.on:
                self.call(X(self, x.frame), x.decl.on["appear"])

    def all_in_order(self, x):
        yield x
        for item in x.contents:
            yield from self.all_in_order(item)

    def picture(self):
        """What a frame shows: the nodes with what they were given, and their size."""

        def of(x):
            for item in x.contents:
                if isinstance(item, SceneNode):
                    yield (item.decl.kind, *sorted(item.values.items()), ("size*", item.size), *of(item))
                else:
                    yield from of(item)

        return tuple(tuple(of(w)) for w in self.windows)

    # Input ----------------------------------------------------------------------------------------------------------

    def open(self, comp, props=None, on=None, provide=None):
        """The start of the program, with one window."""
        self.root.entries.update(provide or {})
        i = Instance(comp, self.root)
        i.on = {event: (handler, None) for event, handler in (on or {}).items()}

        def start():
            self.windows.append(i)
            self.create(i, props or {}, None)

        self.turn(start)
        return i

    def close(self, i):
        def leave():
            self.remove(i)
            self.end_removed()
            self.windows.remove(i)

        self.turn(leave)

    def end(self):
        """The program ends: windows from the last to the first, then services."""
        for i in reversed(self.windows[:]):
            self.close(i)

        def leave():
            while self.services:
                self.remove(self.services[-1])
                self.end_removed()
                self.services.pop()

        self.turn(leave)

    def event(self, node, event, *args):
        """An event of the scene: a turn, unless the node is gone."""
        if node.gone or event not in node.decl.on:
            return
        self.turn(lambda: self.call(X(self, node.frame), node.decl.on[event], *args))

    def finished(self, op, result):
        """The result of an operation: a turn, unless it was dropped."""
        if op in self.operations:
            self.operations.remove(op)
            self.turn(lambda: self.resume(op.task, result))

    def resize(self, width, height=None):
        def change():
            self.window.set(width)
            self.window_height.set(self.window_height.value if height is None else height)

        self.turn(change)

    def wake(self, clock, time):
        """Timers that are due: each is a turn. Those that these turns make wait for the next moment."""
        clock.time = max(clock.time, time)
        if clock is self.clock:
            self.time = clock.time
        due = sorted((t for t in self.timers if t.clock is clock and t.due <= clock.time), key=lambda t: (t.due, t.number))
        for op in due:
            if op in self.timers:
                self.timers.remove(op)
                self.turn(lambda: self.resume(op.task, op.sets))

    def run(self):
        """What a test does after every action: frames until none is needed."""
        for _ in range(FRAMES):
            if not self.frame_is_needed():
                return
            self.frame()
        self.stop("turn.endless")

    # For scenarios --------------------------------------------------------------------------------------------------

    def node(self, **values):
        """The first node with these values."""
        for w in self.windows:
            for n in self.all_nodes(w):
                if all(n.values.get(k) == v for k, v in values.items()):
                    return n
        raise LookupError(values)

    def click(self, text):
        self.event(self.node(text=text), "click")
        self.run()


def as_async(body, x):
    result = body(x)
    if isinstance(result, GeneratorType):
        yield from result


class Clock:
    """The service `clock`: of the platform, or a TestClock, which moves only in `advance`."""

    def __init__(self, machine, at=0.0):
        self.machine, self.time, self.test = machine, at, False
        self.comp = Comp("clock", funcs={"now": lambda x: self.time, "sleep": lambda x, ms: self.sleep(ms), "frame": lambda x: self.frame()})

    def impl(self):
        self.test = True
        return Impl(self.comp)

    def sleep(self, ms, gives=None):
        def begin(op):
            op.clock, op.due, op.sets = self, self.time + max(0.0, 0.0 if math.isnan(ms) else ms), gives
            self.machine.timers.append(op)

        def drop(op):
            if op in self.machine.timers:
                self.machine.timers.remove(op)

        return Op("timer", begin, drop)

    def frame(self):
        if self.test:
            return self.sleep(TEST_FRAME, TEST_FRAME)

        def begin(op):
            op.since = self.machine.time

        return operation(self.machine, "frame", begin)

    def advance(self, ms):
        m, target, turns = self.machine, self.time + ms, 0
        while not m.stopped:
            due = [t.due for t in m.timers if t.clock is self]
            if not due or min(due) > target:
                break
            turns = turns + 1 if min(due) <= self.time else 0
            if turns > MOMENTS:
                m.stop("turn.endless")
                break
            m.wake(self, min(due))
            m.run()
        self.time = target


def operation(machine, name, begin=lambda op: None, dropped=lambda op: None):
    """Something that the platform does, such as a request."""

    def start(op):
        machine.operations.append(op)
        begin(op)

    def drop(op):
        if op in machine.operations:
            machine.operations.remove(op)
            dropped(op)

    return Op(name, start, drop)
