"""A service for notifications, for the tests: the desktop's own, or with the argument `portal` the one of the portal. Needs PyGObject.

It says what it is asked. The arguments `body-markup` and `actions` are what it says it can do. With `refuse` it shows nothing. These lines on its standard
input make it act:

- `click 1 default`, `click 1 0`: the user clicks a notification, or the button with this name.
- `close 1`: it goes away.
- `slow 200`: from now on it takes that long to answer, in milliseconds.
- `stranger <line>`: another program on the bus tries to do the same.
- `end`: it ends.
"""

import os
import sys

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

if sys.argv[1:] == ["check"]:
    sys.exit(0)

IS_PORTAL = "portal" in sys.argv
if IS_PORTAL:
    NAME, PATH, KIND = "org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Notification"
    XML = """<node><interface name="org.freedesktop.portal.Notification">
<method name="AddNotification"><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/></method>
<method name="RemoveNotification"><arg type="s" direction="in"/></method>
</interface></node>"""
else:
    NAME, PATH, KIND = "org.freedesktop.Notifications", "/org/freedesktop/Notifications", "org.freedesktop.Notifications"
    XML = """<node><interface name="org.freedesktop.Notifications">
<method name="GetCapabilities"><arg type="as" direction="out"/></method>
<method name="Notify"><arg type="s" direction="in"/><arg type="u" direction="in"/><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="as" direction="in"/><arg type="a{sv}" direction="in"/><arg type="i" direction="in"/><arg type="u" direction="out"/></method>
<method name="CloseNotification"><arg type="u" direction="in"/></method>
</interface></node>"""

bus = Gio.bus_get_sync(Gio.BusType.SESSION)
callers = []
numbers = [0]
delay = [0]
waiting = [b""]


def say(text):
    print(text, flush=True)


def called(_bus, sender, _path, _interface, method, parameters, invocation):
    arguments = parameters.unpack()
    say(f"{method} {arguments}")
    callers.append(sender)
    if method in ("Notify", "AddNotification") and "refuse" in sys.argv:
        return invocation.return_dbus_error("org.freedesktop.DBus.Error.Failed", "no")
    answer = None
    if method == "GetCapabilities":
        answer = GLib.Variant("(as)", (["body", *sys.argv[1:]],))
    elif method == "Notify":
        if not arguments[1]:
            numbers[0] += 1
        answer = GLib.Variant("(u)", (arguments[1] or numbers[0],))
    if delay[0]:
        return GLib.timeout_add(delay[0], lambda: invocation.return_value(answer))
    invocation.return_value(answer)


def lines(source, _condition):
    text = os.read(source, 65536)
    if not text:
        loop.quit()
        return False
    *whole, waiting[0] = (waiting[0] + text).split(b"\n")
    for one in whole:
        line(one.decode().split())
    return True


def line(words, by=bus):
    def tell(member, kind, value):
        for to in [None] if by == bus else [None, *callers[-1:]]:
            by.emit_signal(to, PATH, KIND, member, GLib.Variant(kind, value))

    if words[0] == "stranger":
        address = Gio.dbus_address_get_for_bus_sync(Gio.BusType.SESSION)
        flags = Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION
        other = Gio.DBusConnection.new_for_address_sync(address, flags)
        line(words[1:], other)
        other.flush_sync()
        say("tried")
    elif words[0] == "click" and IS_PORTAL:
        data = {"activation-token": GLib.Variant("s", "a token"), "x": GLib.Variant("(iv)", (1, GLib.Variant("s", "")))}
        more = [GLib.Variant("s", "target"), GLib.Variant("a{sv}", data)]
        tell("ActionInvoked", "(ssav)", (words[1], words[2], more))
    elif words[0] == "click":
        tell("ActivationToken", "(us)", (int(words[1]), "a token"))
        tell("ActionInvoked", "(us)", (int(words[1]), words[2]))
    elif words[0] == "close":
        tell("NotificationClosed", "(uu)", (int(words[1]), 2))
    elif words[0] == "slow":
        delay[0] = int(words[1])
        say("slow")
    elif words[0] == "end":
        loop.quit()


bus.register_object(PATH, Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0], called)
loop = GLib.MainLoop()
Gio.bus_own_name_on_connection(bus, NAME, Gio.BusNameOwnerFlags.NONE, lambda *_: say("ready"), lambda *_: loop.quit())
GLib.io_add_watch(sys.stdin.fileno(), GLib.IO_IN | GLib.IO_HUP, lines)
loop.run()
