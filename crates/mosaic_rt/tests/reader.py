"""Starts a program and prints what a screen reader finds in it, then presses the first button that can be pressed, and prints it again.

    python3 reader.py folder ./program      `folder` is an empty one, for the message bus

Needs PyGObject with Atspi, dbus-daemon and at-spi2-core. `reader.py check` says whether they are there.
"""
import os
import shutil
import signal
import subprocess
import sys
import time
import warnings

warnings.simplefilter("ignore")

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, Gio, GLib

LAUNCHER = "/usr/libexec/at-spi-bus-launcher"
if sys.argv[1:] == ["check"]:
    sys.exit(0 if shutil.which("dbus-daemon") and os.path.exists(LAUNCHER) else 1)

# A bus without any of the services of this computer.
folder = os.path.abspath(sys.argv[1])
with open(f"{folder}/bus.conf", "w") as config:
    config.write(
        f"<busconfig><type>session</type><listen>unix:path={folder}/bus</listen><policy context='default'>"
        "<allow send_destination='*' eavesdrop='true'/><allow eavesdrop='true'/><allow own='*'/></policy></busconfig>"
    )
# And without the settings of this computer: what can't be written there is taken back, also that somebody reads the screen.
os.chmod(folder, 0o700)
os.environ.update(HOME=folder, XDG_RUNTIME_DIR=folder, GSETTINGS_BACKEND="memory")
for name in ("AT_SPI_BUS_ADDRESS", "WAYLAND_DISPLAY"):
    os.environ.pop(name, None)
quiet = {"stderr": subprocess.DEVNULL}
running = [subprocess.Popen(["dbus-daemon", "--print-address", f"--config-file={folder}/bus.conf"], stdout=subprocess.PIPE, text=True, **quiet)]
os.environ["DBUS_SESSION_BUS_ADDRESS"] = running[0].stdout.readline().strip()
# A group of its own: it starts another bus, which would be left when only the launcher ends.
launcher = subprocess.Popen([LAUNCHER, "--launch-immediately"], stdout=subprocess.DEVNULL, start_new_session=True, **quiet)
running.append(launcher)


def bus(interface, method, *arguments):
    session = Gio.bus_get_sync(Gio.BusType.SESSION)
    values = GLib.Variant(*arguments) if arguments else None
    return session.call_sync("org.a11y.Bus", "/org/a11y/bus", interface, method, values, None, 0, 20_000)


def walk(node, depth=0):
    yield depth, node
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        if child:
            yield from walk(child, depth + 1)


def tree(app):
    lines = []
    for depth, node in walk(app):
        # Newer versions call a "push button" a "button".
        role = node.get_role_name().removeprefix("push ")
        text = f"{'  ' * depth}{role} {node.get_name() or ''}".rstrip()
        states = node.get_state_set()
        if not states.contains(Atspi.StateType.ENABLED):
            text += " (disabled)"
        lines.append(text)
    return "\n".join(lines)


def state():
    """What is there, for somebody who has to find out why the test failed."""
    enabled = bus("org.freedesktop.DBus.Properties", "Get", "(ss)", ("org.a11y.Status", "IsEnabled")).unpack()[0]
    desktop = Atspi.get_desktop(0)
    apps = [desktop.get_child_at_index(i) for i in range(desktop.get_child_count())]
    apps = [(app.get_name(), app.get_process_id(), app.get_child_count()) for app in apps if app]
    return f"{enabled=}, {apps=}, ended={running[-1].poll()}, pid={running[-1].pid}"


def until(what, find):
    end = time.time() + 60
    while time.time() < end:
        try:
            if found := find():
                return found
        except GLib.Error:
            pass  # Something that is gone.
        time.sleep(0.05)
    try:
        found = state()
    except GLib.Error as error:
        found = error.message
    sys.exit(f"waited too long: {what}. {found}")


try:
    until("the accessibility bus", lambda: bus("org.a11y.Bus", "GetAddress"))
    bus("org.freedesktop.DBus.Properties", "Set", "(ssv)", ("org.a11y.Status", "IsEnabled", GLib.Variant("b", True)))
    running.append(subprocess.Popen(sys.argv[2:]))

    def ours():
        desktop = Atspi.get_desktop(0)
        apps = [desktop.get_child_at_index(i) for i in range(desktop.get_child_count())]
        found = [app for app in apps if app and app.get_process_id() == running[-1].pid]
        return found and found[0].get_child_count() and found[0]

    def button():
        nodes = [node for _, node in walk(app) if node.get_role_name() in ("push button", "button")]
        enabled = [node for node in nodes if node.get_action_iface()]
        return enabled and enabled[0]

    app = until("the program", ours)
    until("a button", button)
    before = tree(app)
    print(before)
    button().get_action_iface().do_action(0)
    print("---")
    until("a change", lambda: tree(app) != before)
    print(tree(app))
finally:
    os.killpg(launcher.pid, signal.SIGKILL)
    for process in reversed(running):
        process.kill()
        process.wait()
