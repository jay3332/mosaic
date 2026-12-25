"""A window on Linux: an X server without a display, Openbox, and libatspi for what a screen reader sees."""

import contextlib
import os
import shutil
import subprocess

from place import Failed, Place, until

LAUNCHER = "/usr/libexec/at-spi-bus-launcher"


def run(words, environment):
    if not shutil.which(words[0]):
        raise Failed(f"there is no {words[0]}")
    result = subprocess.run(words, env=environment, capture_output=True, text=True)
    return result.stdout.strip() if result.returncode == 0 else ""


class Window(Place):
    @staticmethod
    @contextlib.contextmanager
    def desktop(work):
        """The variables for a program on a desktop of its own."""
        with contextlib.ExitStack() as started:
            def start(words, environment, **more):
                process = subprocess.Popen(words, env=environment, stderr=subprocess.DEVNULL, text=True, **more)
                started.callback(process.wait)
                started.callback(process.terminate)
                return process

            # Settings and caches of a person don't matter here.
            environment = {**os.environ, "HOME": str(work), "XDG_RUNTIME_DIR": str(work)}
            for name in ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "NO_AT_BRIDGE"]:
                environment.pop(name, None)
            server = start(["Xvfb", "-displayfd", "1", "-screen", "0", "1000x700x24", "-noreset", "-nolisten", "tcp"], environment, stdout=subprocess.PIPE)
            environment["DISPLAY"] = ":" + server.stdout.readline().strip()
            bus = start(["dbus-daemon", "--session", "--nofork", "--print-address"], environment, stdout=subprocess.PIPE)
            environment["DBUS_SESSION_BUS_ADDRESS"] = bus.stdout.readline().strip()
            start(["openbox"], environment)
            until("Openbox is there", lambda: "window id" in run(["xprop", "-root", "_NET_SUPPORTING_WM_CHECK"], environment))
            # Without this folder's service file, nothing starts it by itself.
            if os.path.exists(LAUNCHER):
                start([LAUNCHER, "--launch-immediately"], environment)
            enable = ["gdbus", "call", "--session", "--dest", "org.a11y.Bus", "--object-path", "/org/a11y/bus", "--method",
                      "org.freedesktop.DBus.Properties.Set", "org.a11y.Status", "IsEnabled", "<true>"]
            until("the accessibility bus is there", lambda: run(enable, environment))
            # libatspi reads them when it is loaded.
            os.environ.update({name: environment[name] for name in ["DISPLAY", "DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR"]})
            yield environment

    @classmethod
    def of(cls, process, environment):
        found = run(["xdotool", "search", "--onlyvisible", "--pid", str(process)], environment).split()
        return cls(process, found[-1], environment) if found else None

    def __init__(self, process, window, environment):
        import gi

        gi.require_version("Atspi", "2.0")
        from gi.repository import Atspi, GLib

        # It only sees new windows when it hears of something.
        self.listener = Atspi.EventListener.new(lambda _: None)
        self.listener.register("object")
        self.listener.register("window")
        self.context = GLib.MainContext.default()
        self.atspi, self.process, self.window, self.environment = Atspi, process, window, environment
        self.hands("windowactivate", "--sync", window)

    def hands(self, *words):
        return run(["xdotool", *map(str, words)], self.environment)

    def views(self):
        while self.context.pending():
            self.context.iteration(False)
        desktop = self.atspi.get_desktop(0)
        found = []

        def look(node):
            # The application itself has no place.
            if component := node.get_component_iface():
                box = component.get_extents(self.atspi.CoordType.WINDOW)
                found.append((node.get_name() or "", (box.x, box.y, box.width, box.height)))
            for i in range(node.get_child_count()):
                look(node.get_child_at_index(i))

        # A view can go while it is asked.
        with contextlib.suppress(Exception):
            for i in range(desktop.get_child_count()):
                application = desktop.get_child_at_index(i)
                if application and application.get_process_id() == self.process:
                    look(application)
        return found

    def mouse(self, x, y):
        self.hands("mousemove", "--sync", "--window", self.window, int(x), int(y))
        self.hands("click", 1)

    def press(self, key):
        self.hands("key", key)

    def picture(self, path):
        self.screen(path.with_suffix(".png"), self.environment)

    @staticmethod
    def screen(path, environment):
        run(["import", "-window", "root", str(path)], environment)

    def close(self):
        self.hands("key", "alt+F4")
