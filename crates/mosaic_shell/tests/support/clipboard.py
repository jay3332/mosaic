"""Another program on X11 that uses the clipboard as few do: several types at once, or badly.

    clipboard.py multiple TYPE…   asks for all of these at once, and writes each with the number of its bytes, or -1 for those that were refused
    clipboard.py own HOW          has the clipboard until it is stopped, and says "ready". HOW is
        silent      never answers
        stuck       begins with something large, and never goes on
        endless     never comes to the end of it
        nonsense    has types that don't exist, and lengths that aren't true
"""

import ctypes
import ctypes.util
import sys
import time
from ctypes import byref, c_char_p, c_int, c_long, c_ubyte, c_ulong, c_void_p

x = ctypes.CDLL("libX11.so.6")
for name, result, arguments in [
    ("XOpenDisplay", c_void_p, [c_char_p]),
    ("XInternAtom", c_ulong, [c_void_p, c_char_p, c_int]),
    ("XDefaultRootWindow", c_ulong, [c_void_p]),
    ("XCreateSimpleWindow", c_ulong, [c_void_p, c_ulong] + [c_int] * 5 + [c_ulong] * 2),
    ("XSelectInput", c_int, [c_void_p, c_ulong, c_long]),
    ("XSetSelectionOwner", c_int, [c_void_p, c_ulong, c_ulong, c_ulong]),
    ("XConvertSelection", c_int, [c_void_p] + [c_ulong] * 5),
    ("XChangeProperty", c_int, [c_void_p, c_ulong, c_ulong, c_ulong, c_int, c_int, c_void_p, c_int]),
    ("XGetWindowProperty", c_int, [c_void_p, c_ulong, c_ulong, c_long, c_long, c_int, c_ulong] + [c_void_p] * 5),
    ("XSendEvent", c_int, [c_void_p, c_ulong, c_int, c_long, c_void_p]),
    ("XNextEvent", c_int, [c_void_p, c_void_p]),
    ("XPending", c_int, [c_void_p]),
    ("XFlush", c_int, [c_void_p]),
]:
    function = getattr(x, name)
    function.restype, function.argtypes = result, arguments

HANDLER = ctypes.CFUNCTYPE(c_int, c_void_p, c_void_p)
ignore = HANDLER(lambda display, error: 0)
x.XSetErrorHandler(ignore)

PROPERTY, REQUEST, NOTIFY = 28, 30, 31
CHANGES = 1 << 22

display = x.XOpenDisplay(None)
root = x.XDefaultRootWindow(display)
window = x.XCreateSimpleWindow(display, root, 0, 0, 1, 1, 0, 0, 0)
x.XSelectInput(display, window, CHANGES)


def atom(name):
    return x.XInternAtom(display, name.encode(), 0)


def put(where, name, kind, form, data):
    count = len(data) if form == 8 else len(data) // ctypes.sizeof(c_long)
    x.XChangeProperty(display, where, name, kind, form, 0, data, count)


def get(name, delete):
    kind, form, items, left, data = c_ulong(), c_int(), c_ulong(), c_ulong(), ctypes.POINTER(c_ubyte)()
    results = [byref(r) for r in (kind, form, items, left, data)]
    x.XGetWindowProperty(display, window, name, 0, 1 << 24, delete, 0, *results)
    size = {8: 1, 16: 2, 32: ctypes.sizeof(c_long)}.get(form.value, 0)
    return kind.value, bytes(data[: items.value * size])


def longs(numbers):
    return bytes((c_long * len(numbers))(*numbers))


def events():
    event = (c_long * 24)()
    while True:
        x.XNextEvent(display, byref(event))
        yield event


def multiple(names):
    kinds = [atom(name) for name in names]
    places = [atom(f"PLACE_{i}") for i in range(len(names))]
    pairs = [number for pair in zip(kinds, places) for number in pair]
    answer, incr = atom("ANSWER"), atom("INCR")
    put(window, answer, atom("ATOM_PAIR"), 32, longs(pairs))
    x.XConvertSelection(display, atom("CLIPBOARD"), atom("MULTIPLE"), answer, window, 0)
    sizes, incoming = [-1] * len(names), {}
    for event in events():
        kind = event[0] & 0xFFFFFFFF
        if kind == NOTIFY:
            assert event[7] == answer, "refused"
            _, data = get(answer, 0)
            given = list((c_long * (len(data) // ctypes.sizeof(c_long))).from_buffer_copy(data))
            for i, place in enumerate(places):
                if given[2 * i + 1] == place:
                    form, data = get(place, 1)
                    sizes[i] = len(data)
                    if form == incr:
                        incoming[place], sizes[i] = i, 0
        elif kind == PROPERTY and event[7] & 0xFFFFFFFF == 0 and event[5] in incoming:
            _, data = get(event[5], 1)
            sizes[incoming[event[5]]] += len(data)
            if not data:
                del incoming[event[5]]
        else:
            continue
        if not incoming:
            break
    for name, size in zip(names, sizes):
        print(name, size)


def own(how):
    x.XSetSelectionOwner(display, atom("CLIPBOARD"), window, 0)
    x.XFlush(display)
    print("ready", flush=True)
    piece = b"x" * 200_000
    for event in events():
        kind = event[0] & 0xFFFFFFFF
        if kind == REQUEST and how != "silent":
            asker, selection, target, place, when = event[5:10]
            if how == "nonsense" and target == atom("TARGETS"):
                put(asker, place, atom("ATOM"), 32, longs([0, 0x1FFFFFFF, atom("image/png"), -1] * 1000))
            elif how == "nonsense" and target == atom("image/png"):
                put(asker, place, target, 32, longs([1, 2, 3]))
            elif how == "nonsense" and target == atom("text/html"):
                put(asker, place, target, 8, b"\xff\xfe\x00")
            else:
                x.XSelectInput(display, asker, CHANGES)
                put(asker, place, atom("INCR"), 32, longs([-1]))
            answer = (c_long * 24)(NOTIFY, 0, 0, 0, asker, selection, target, place, when)
            x.XSendEvent(display, asker, 0, 0, byref(answer))
            x.XFlush(display)
        elif kind == PROPERTY and event[7] & 0xFFFFFFFF == 1 and event[4] != window and how == "endless":
            put(event[4], event[5], atom("image/png"), 8, piece)
            x.XFlush(display)


if sys.argv[1] == "multiple":
    multiple(sys.argv[2:])
else:
    own(sys.argv[2])
