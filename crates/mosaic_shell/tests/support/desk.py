"""The eyes and hands of a person at GNOME or KDE, for the tests. Needs PyGObject.

The argument is `gnome` or `kde`. When KWin runs in sway, `DESK_SWAY` is the name of sway's socket and `DESK_WIDTH` the width of displays in pixels. It reads lines and answers each of them with a line that begins with `done` or `error`. Places are in logical
pixels, from the corner of the first display. Numbers of buttons and keys are those of Linux.

- `displays <scale>...` puts the displays next to each other with these scales, and answers with left, top, width, height and scale of each. Those with a
  scale of 0 are off.
- `picture <display> <file>` writes a PPM with every pixel of a display, without the pointer. `pointer <file>` is the first one with it.
- `point <x> <y>`, `button <number> <0 or 1>`, `key <number> <0 or 1>`
- `wheel <notches>`, `swipe <pixels>`, `lift`: turn the wheel, move two fingers on a trackpad, take them away.
- `finger <number> <x> <y>`, `finger <number>`: touch the screen or move there, and let go.
"""

import os
import socket
import struct
import subprocess
import sys
import threading
import time

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

DOWN, MOVE, UP = range(3)
# The place of a display without a picture.
OFF = (0, 0, 0, 0, 0)
bus = None


def call(name, path, method, signature=None, *values):
    """Calls a method on the bus and returns what it answers, and the files that came with it."""
    interface, member = method.rsplit(".", 1)
    files = Gio.UnixFDList()
    given = [files.append(v.fileno()) if hasattr(v, "fileno") else v for v in values]
    arguments = GLib.Variant(signature, tuple(given)) if signature else None
    reply, _ = bus.call_with_unix_fd_list_sync(name, path, interface, member, arguments, None, 0, 10_000, files, None)
    return reply.unpack()


def get(name, path, interface, key):
    return call(name, path, "org.freedesktop.DBus.Properties.Get", "(ss)", interface, key)[0]


def patiently(what, attempt):
    """Repeats until it returns something. What isn't there yet is an error of the bus."""
    end = time.time() + 20
    while time.time() < end:
        try:
            result = attempt()
            if result:
                return result
        except GLib.Error as error:
            last = error
            if "ServiceUnknown" not in str(error) and "NameHasNoOwner" not in str(error) and "UnknownMethod" not in str(error):
                raise
        GLib.MainContext.default().iteration(False)
        time.sleep(0.02)
    raise TimeoutError(what)


def write(file, width, height, stride, pixels, blue_first):
    """Turns pixels with four bytes into a PPM."""
    rows = pixels if stride == width * 4 else b"".join(pixels[y * stride :][: width * 4] for y in range(height))
    rgb = bytearray(width * height * 3)
    for i, channel in enumerate((2, 1, 0) if blue_first else (0, 1, 2)):
        rgb[i::3] = rows[channel : width * height * 4 : 4]
    with open(file, "wb") as out:
        out.write(b"P6 %d %d 255\n" % (width, height))
        out.write(rgb)


class Gnome:
    """Through the interfaces that Mutter has for remote desktops, and the one of the shell for screenshots."""

    HANDS = "org.gnome.Mutter.RemoteDesktop"
    CAST = "org.gnome.Mutter.ScreenCast"
    DISPLAYS = "org.gnome.Mutter.DisplayConfig"
    EYES = "org.gnome.Shell.Screenshot"

    def __init__(self):
        gi.require_version("GdkPixbuf", "2.0")
        from gi.repository import GdkPixbuf

        self.pixbuf = GdkPixbuf.Pixbuf
        self.session = None
        self.screens = []

    def start(self):
        patiently("Mutter", lambda: get(self.HANDS, "/org/gnome/Mutter/RemoteDesktop", self.HANDS, "Version"))
        # The shell begins with an overview of all windows, and only leaves it once it is there.
        shell = "org.gnome.Shell", "/org/gnome/Shell", "org.gnome.Shell", "OverviewActive"
        patiently("the overview", lambda: get(*shell))

        def leave():
            set_property = "org.freedesktop.DBus.Properties.Set"
            call(*shell[:2], set_property, "(ssv)", *shell[2:], GLib.Variant("b", False))
            time.sleep(0.05)
            return not get(*shell)

        patiently("the overview goes away", leave)
        # Only some programs may take screenshots. This is the one that does it when somebody presses the key for it.
        Gio.bus_own_name_on_connection(bus, "org.gnome.SettingsDaemon.MediaKeys", Gio.BusNameOwnerFlags.NONE, None, None)
        self.connect()
        self.plug_in()

    def state(self):
        return call(self.DISPLAYS, "/org/gnome/Mutter/DisplayConfig", self.DISPLAYS + ".GetCurrentState")

    def begin(self):
        path = call(self.HANDS, "/org/gnome/Mutter/RemoteDesktop", self.HANDS + ".CreateSession")[0]
        return path, get(self.HANDS, path, self.HANDS + ".Session", "SessionId")

    def connect(self):
        """Begins a session that knows all displays. Mutter gives them up when places or scales change."""
        old = self.session
        self.session, number = self.begin()
        options = {"remote-desktop-session-id": GLib.Variant("s", number)}
        cast = call(self.CAST, "/org/gnome/Mutter/ScreenCast", self.CAST + ".CreateSession", "(a{sv})", options)[0]
        _, monitors, places, _ = self.state()
        self.screens = []
        for name, modes, _ in monitors:
            place = next((p[:3] for p in places if name in p[5]), None)
            if not place:
                self.screens.append({"name": name, "place": OFF})
                continue
            # Nobody looks at this recording. It only says where the pointer and fingers go.
            stream = call(self.CAST, cast, self.CAST + ".Session.RecordMonitor", "(sa{sv})", name[0], {})[0]
            width, height = next(mode for mode in modes if mode[6].get("is-current"))[1:3]
            left, top, scale = place
            place = left, top, round(width / scale), round(height / scale), scale
            self.screens.append({"name": name, "place": place, "stream": stream})
        call(self.HANDS, self.session, self.HANDS + ".Session.Start")
        if old:
            call(self.HANDS, old, self.HANDS + ".Session.Stop")
        return [s["place"] for s in self.screens]

    def plug_in(self):
        """Devices are only there once they were used, and programs don't hear of that first time. These stay until the end, so that no program loses
        its mouse when displays change."""
        self.devices = self.begin()[0]
        call(self.HANDS, self.devices, self.HANDS + ".Session.Start")
        shift = 42
        self.key(shift, True)
        self.key(shift, False)
        self.notify("PointerMotionRelative", "(dd)", 1.0, 1.0)
        left, top, width, height, _ = max(s["place"] for s in self.screens)
        corner = left + width - 1, top + height - 1
        self.finger(0, DOWN, *corner)
        self.finger(0, UP)
        # Fingers hide the pointer, and GNOME decides that a little later.
        time.sleep(0.1)
        self.point(*corner)
        time.sleep(0.1)

    def displays(self, scales):
        serial, monitors, _, _ = self.state()
        places, left = [], 0
        for i, (scale, screen) in enumerate(zip(scales, self.screens, strict=True)):
            if not scale:
                continue
            modes = next(m[1] for m in monitors if m[0] == screen["name"])
            # One that was off has no current one.
            mode = next((m for m in modes if m[6].get("is-current")), modes[0])
            # Its scales are chosen so that sizes are whole, and are a little off.
            scale = min(mode[5], key=lambda s: abs(s - scale)) if mode[5] else scale
            if abs(scale - scales[i]) > 0.01:
                raise ValueError(f"no scale of {scales[i]}: {mode[5]}")
            places.append((left, 0, scale, 0, not places, [(screen["name"][0], mode[0], {})]))
            left += round(mode[1] / scale)
        if [p[:3] for p in places] == [(*s["place"][:2], s["place"][4]) for s in self.screens if s["place"][4]]:
            return [s["place"] for s in self.screens]
        apply = self.DISPLAYS + ".ApplyMonitorsConfig"
        until_restart = 1
        call(self.DISPLAYS, "/org/gnome/Mutter/DisplayConfig", apply, "(uua(iiduba(ssa{sv}))a{sv})", serial, until_restart, places, {})
        return self.connect()

    def picture(self, i, file):
        shot = file + ".png"
        said = call(self.EYES, "/org/gnome/Shell/Screenshot", self.EYES + ".ScreenshotArea", "(iiiibs)", *self.screens[i]["place"][:4], False, shot)
        self.convert(said, file)

    def convert(self, said, file):
        if not said[0]:
            raise RuntimeError("no screenshot")
        image = self.pixbuf.new_from_file(said[1])
        if not image.get_has_alpha():
            image = image.add_alpha(False, 0, 0, 0)
        write(file, image.get_width(), image.get_height(), image.get_rowstride(), image.get_pixels(), False)

    def pointer(self, file):
        # This one is of all displays.
        with_pointer, flash = True, False
        said = call(self.EYES, "/org/gnome/Shell/Screenshot", self.EYES + ".Screenshot", "(bbs)", with_pointer, flash, file + ".png")
        self.convert(said, file)

    def notify(self, what, signature, *values, session=None):
        call(self.HANDS, session or self.devices, f"{self.HANDS}.Session.Notify{what}", signature, *values)

    def place(self, x, y):
        for screen in self.screens:
            left, top, width, height, scale = screen["place"]
            if left <= x < left + width and top <= y < top + height:
                # A recording has the pixels of the display.
                return screen["stream"], (x - left) * scale, (y - top) * scale
        raise ValueError("outside of the displays")

    def point(self, x, y):
        self.notify("PointerMotionAbsolute", "(sdd)", *self.place(x, y), session=self.session)

    def button(self, number, down):
        self.notify("PointerButton", "(ib)", number, down)

    def key(self, number, down):
        self.notify("KeyboardKeycode", "(ub)", number, down)

    def wheel(self, notches):
        vertical = 0
        self.notify("PointerAxisDiscrete", "(ui)", vertical, notches)

    def swipe(self, distance):
        fingers = 4
        self.notify("PointerAxis", "(ddu)", 0.0, distance, fingers)

    def lift(self):
        end, fingers = 1, 4
        self.notify("PointerAxis", "(ddu)", 0.0, 0.0, end | fingers)

    def finger(self, number, phase, x=0.0, y=0.0):
        if phase == UP:
            self.notify("TouchUp", "(u)", number, session=self.session)
        else:
            stream, x, y = self.place(x, y)
            what = "TouchDown" if phase == DOWN else "TouchMotion"
            self.notify(what, "(sudd)", stream, number, x, y, session=self.session)


class Wayland:
    """A small client of Wayland, with only what is needed here."""

    def __init__(self):
        self.socket = socket.socket(socket.AF_UNIX)
        self.socket.connect(os.path.join(os.environ["XDG_RUNTIME_DIR"], os.environ["WAYLAND_DISPLAY"]))
        self.input = b""
        self.last = 2
        self.names = []
        # What to do with the events of an object: a function for each number.
        self.listeners = {1: {0: self.failed}, 2: {0: self.appeared}}
        self.send(1, 1, 2)
        self.sync()

    def failed(self, body):
        raise RuntimeError(f"error of the protocol: {self.text(body, 8)[0]}")

    def appeared(self, body):
        interface, end = self.text(body, 4)
        self.names.append((self.word(body, 0), interface, self.word(body, end)))

    @staticmethod
    def word(body, at, kind="I"):
        return struct.unpack_from("=" + kind, body, at)[0]

    @staticmethod
    def text(body, at):
        size = Wayland.word(body, at)
        return body[at + 4 : at + 3 + size].decode(), at + 4 + (size + 3) // 4 * 4

    def new(self, listeners=None):
        self.last += 1
        self.listeners[self.last] = listeners or {}
        return self.last

    def bind(self, interface, version, listeners=None):
        """An object for each global of this kind."""
        objects = []
        for name, known, newest in self.names:
            if known == interface:
                objects.append(self.new(listeners(len(objects)) if listeners else None))
                self.send(2, 0, name, interface, min(version, newest), objects[-1])
        if not objects:
            raise RuntimeError(f"no {interface}")
        return objects

    def send(self, target, opcode, *values):
        """Sends a request. Numbers with a point are the protocol's fixed ones."""
        body = b""
        for value in values:
            if isinstance(value, str):
                text = value.encode() + b"\0"
                body += struct.pack("=I", len(text)) + text.ljust((len(text) + 3) // 4 * 4, b"\0")
            else:
                number = round(value * 256) if isinstance(value, float) else value
                body += struct.pack("=I", number & 0xFFFFFFFF)
        self.socket.sendall(struct.pack("=II", target, (len(body) + 8) << 16 | opcode) + body)

    def sync(self):
        """Reads events until the server has done everything so far."""
        done = []
        self.send(1, 0, self.new({0: done.append}))
        while not done:
            while len(self.input) < 8 or len(self.input) < self.word(self.input, 4) >> 16:
                more = self.socket.recv(4096)
                if not more:
                    raise EOFError("the server has closed the connection")
                self.input += more
            sender, head = struct.unpack_from("=II", self.input)
            body, self.input = self.input[8 : head >> 16], self.input[head >> 16 :]
            self.listeners.get(sender, {}).get(head & 0xFFFF, lambda _: None)(body)


class Kde:
    """Through KWin's protocols for wrong input and for the settings of displays, and its interface for pictures. It only listens to everybody when
    it was told not to check permissions."""

    EYES = "org.kde.KWin.ScreenShot2"

    def start(self):
        patiently("KWin", lambda: get(self.EYES, "/org/kde/KWin/ScreenShot2", self.EYES, "Version"))
        self.connect()

    def connect(self):
        self.server = Wayland()
        self.hands = self.server.bind("org_kde_kwin_fake_input", 4)[0]
        self.server.send(self.hands, 0, "tests", "tests")
        self.devices = {}
        self.modes = {}
        self.management = self.server.bind("kde_output_management_v2", 2)[0]
        if any(name[1] == "kde_output_device_v2" for name in self.server.names):
            for i, number in enumerate(self.server.bind("kde_output_device_v2", 2, self.device)):
                self.devices[i]["object"] = number
        else:
            # Newer ones have a list instead of a global for each display.
            self.server.bind("kde_output_device_registry_v2", 21, lambda _: {1: self.listed})
        self.server.sync()
        self.server.sync()
        if not self.devices:
            raise RuntimeError("KWin has no displays")
        self.screens = sorted(self.devices.values(), key=lambda d: d["name"])

    def listed(self, body):
        number, i = self.server.word(body, 0), len(self.devices)
        self.server.listeners[number] = self.device(i)
        self.devices[i]["object"] = number

    def device(self, i):
        word, device = self.server.word, self.devices.setdefault(i, {})

        def mode(body):
            sizes = self.modes.setdefault(word(body, 0), [])
            self.server.listeners[word(body, 0)] = {0: lambda b: sizes.append((word(b, 0), word(b, 4)))}

        return {
            0: lambda body: device.update(left=word(body, 0, "i"), top=word(body, 4, "i")),
            1: lambda body: device.update(mode=word(body, 0)),
            2: mode,
            4: lambda body: device.update(scale=word(body, 0) / 256),
            14: lambda body: device.update(name=self.server.text(body, 0)[0]),
        }

    def displays(self, scales):
        done = {}
        configuration = self.server.new({0: lambda _: done.update(result=True), 1: lambda _: done.update(result=False)})
        self.server.send(self.management, 0, configuration)
        left = 0
        for scale, device in zip(scales, self.screens, strict=True):
            self.server.send(configuration, 0, device["object"], int(scale > 0))
            if not scale:
                device["place"] = OFF
                continue
            width, height = self.modes[device["mode"]][-1]
            self.server.send(configuration, 3, device["object"], left, 0)
            self.server.send(configuration, 4, device["object"], scale)
            device["place"] = left, 0, round(width / scale), round(height / scale), scale
            left += round(width / scale)
        self.server.send(configuration, 5)
        while not done:
            self.server.sync()
        if not done["result"]:
            raise RuntimeError("KWin doesn't want these scales")
        return self.places()

    def places(self):
        places = [s["place"] for s in self.screens]
        # Out of the way: the pointer begins in the middle, where windows open.
        left, top, width, height, _ = max(places)
        self.point(left + width - 1.0, top + height - 1.0)
        return places

    def pointer(self, file):
        self.picture(0, file, True)

    def picture(self, i, file, pointer=False):
        ours, theirs = os.pipe()
        pixels = []

        def read():
            with os.fdopen(ours, "rb") as pipe:
                pixels.append(pipe.read())

        reader = threading.Thread(target=read)
        reader.start()
        with os.fdopen(theirs, "wb") as pipe:
            options = {"native-resolution": GLib.Variant("b", True), "include-cursor": GLib.Variant("b", pointer)}
            name = self.screens[i]["name"]
            said = call(self.EYES, "/org/kde/KWin/ScreenShot2", self.EYES + ".CaptureScreen", "(sa{sv}h)", name, options, pipe)[0]
        reader.join()
        # Numbers of QImage::Format.
        rgba = said["format"] in (16, 17, 18)
        write(file, said["width"], said["height"], said["stride"], pixels[0], not rgba)

    def act(self, opcode, *values):
        self.server.send(self.hands, opcode, *values)
        self.server.sync()

    def point(self, x, y):
        self.act(9, x, y)

    def button(self, number, down):
        self.act(2, number, down)

    def key(self, number, down):
        self.act(10, number, down)

    def wheel(self, notches):
        # It can't say that this is a wheel.
        self.swipe(notches * 15.0)

    def swipe(self, distance):
        vertical = 0
        self.act(3, vertical, distance)

    def lift(self):
        self.swipe(0.0)

    def finger(self, number, phase, x=0.0, y=0.0):
        if phase == UP:
            self.server.send(self.hands, 6, number)
        else:
            self.server.send(self.hands, 4 if phase == DOWN else 5, number, x, y)
        self.act(8)


class KdeInSway(Kde):
    """Where every display of KWin is a window that fills one of sway, which decides about the scale and takes the pictures."""

    def start(self):
        self.connect()
        manager = self.server.bind("zxdg_output_manager_v1", 2)[0]
        self.outputs = []
        for number in self.server.bind("wl_output", 2):
            self.outputs.append({})
            self.server.send(manager, 1, self.server.new(self.output(self.outputs[-1])), number)
        self.server.sync()
        self.outputs.sort(key=lambda o: o["name"])
        # It would miss a scale that changes while sway still puts the windows where they belong.
        patiently("KWin fills its displays", lambda: self.has([1.0] * len(self.screens)))

    def has(self, scales):
        """Whether all displays have these. With a wrong one KWin paints less or more pixels, and sway stretches them."""
        self.server.sync()
        whole = int(os.environ["DESK_WIDTH"])
        pixels = all(self.modes[s["mode"]][-1][0] == whole for s in self.screens)
        return pixels and all(o["width"] == round(whole / s) for o, s in zip(self.outputs, scales, strict=True))

    def output(self, output):
        """The settings of a display don't hear of sway's scale. This is what programs hear."""
        word = self.server.word
        return {
            0: lambda body: output.update(left=word(body, 0, "i"), top=word(body, 4, "i")),
            1: lambda body: output.update(width=word(body, 0), height=word(body, 4)),
            3: lambda body: output.update(name=self.server.text(body, 0)[0]),
        }

    def displays(self, scales):
        def sway(*words):
            subprocess.run(["swaymsg", *words], check=True, stdout=subprocess.DEVNULL)

        def heard(wanted, patience):
            end = time.time() + patience
            while not self.has(wanted) and time.time() < end:
                time.sleep(0.02)
            return self.has(wanted)

        def attempt():
            # From one scale to another without 1 between them, KWin makes windows higher.
            for wanted in [1.0] * len(scales), scales:
                for i, scale in enumerate(wanted):
                    sway("output", f"HEADLESS-{i + 1}", "scale", str(scale))
                if not heard(wanted, 0.3):
                    # KWin only looks at the scale when the size changes, and newer versions of sway say the size first. An edge around
                    # all windows gives another size.
                    for edge in 2, 0:
                        sway("gaps", "outer", "all", "set", str(edge))
                        time.sleep(0.1)
            return heard(scales, 1)

        if not self.has(scales):
            patiently("KWin hears of the scales", attempt)
        for output, device, scale in zip(self.outputs, self.screens, scales):
            device["place"] = output["left"], output["top"], output["width"], output["height"], scale
        return self.places()

    def picture(self, i, file, pointer=False):
        environment = {**os.environ, "WAYLAND_DISPLAY": os.environ["DESK_SWAY"]}
        subprocess.run(["grim", *["-c"] * pointer, "-t", "ppm", "-o", f"HEADLESS-{i + 1}", file], check=True, env=environment)


def do(words):
    numbers = [float(w) for w in words[1:]] if words[0] not in ("picture", "pointer") else []
    match words[0]:
        case "displays":
            return " ".join(" ".join(f"{n:g}" for n in place) for place in desk.displays(numbers))
        case "picture":
            desk.picture(int(words[1]), words[2])
        case "pointer":
            desk.pointer(words[1])
        case "point" | "swipe" | "lift":
            getattr(desk, words[0])(*numbers)
        case "button" | "key":
            getattr(desk, words[0])(int(numbers[0]), bool(numbers[1]))
        case "wheel":
            desk.wheel(int(numbers[0]))
        case "finger":
            number = int(numbers[0])
            if len(numbers) == 1:
                touching.remove(number)
                desk.finger(number, UP)
            else:
                desk.finger(number, MOVE if number in touching else DOWN, *numbers[1:])
                touching.add(number)
        case _:
            raise ValueError("what?")
    return ""


def line(source, _condition):
    words = source.readline().split()
    if not words:
        loop.quit()
        return False
    try:
        print("done", do(words), flush=True)
    except Exception as error:
        print("error", repr(error), flush=True)
    return True


desk = Gnome() if sys.argv[1] == "gnome" else KdeInSway() if "DESK_SWAY" in os.environ else Kde()
if sys.argv[-1] == "check":
    sys.exit(0)
touching = set()
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
desk.start()
print("ready", flush=True)
loop = GLib.MainLoop()
GLib.io_add_watch(sys.stdin, GLib.IO_IN | GLib.IO_HUP, line)
loop.run()
