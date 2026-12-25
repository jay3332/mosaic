"""A desktop portal for the tests: says what it is asked, and answers from the lines on its standard input. Needs PyGObject.

- `set <namespace> <key> <GVariant>` changes a preference.
- `answer <code> <uri>...` answers the dialog that is open.
- `early <code> <uri>...` answers the next dialog before the program knows that it is open, and ends.
- `end` ends it, whatever is open.
- `stranger <line>` lets another program on the bus try to do the same. `stranger lost` says that the portal is gone.

With the argument `replace` it takes the place of the one that runs. With `silent` it says nothing about preferences until the line `speak`, and never answers a call for a dialog. It also gives files for keys that are dropped: for `key` the two that the tests ask for.
"""

import os
import sys

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

if sys.argv[1:] == ["check"]:
    sys.exit(0)

NAME = "org.freedesktop.portal.Desktop"
PATH = "/org/freedesktop/portal/desktop"
XML = """<node>
<interface name="org.freedesktop.portal.Settings">
<method name="ReadAll"><arg type="as" direction="in"/><arg type="a{sa{sv}}" direction="out"/></method>
<method name="Read"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="v" direction="out"/></method>
<signal name="SettingChanged"><arg type="s"/><arg type="s"/><arg type="v"/></signal>
</interface>
<interface name="org.freedesktop.portal.FileChooser">
<method name="OpenFile"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/></method>
<method name="SaveFile"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/></method>
</interface>
</node>"""
DOCUMENTS = "org.freedesktop.portal.Documents"
TRANSFER = """<node><interface name="org.freedesktop.portal.FileTransfer">
<method name="RetrieveFiles"><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/><arg type="as" direction="out"/></method>
</interface></node>"""

settings = {
    "org.freedesktop.appearance": {
        "color-scheme": GLib.Variant("u", 1),
        "contrast": GLib.Variant("u", 0),
    },
    "org.gnome.desktop.interface": {"enable-animations": GLib.Variant("b", False)},
}
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
dialogs = []
callers = []
early = []
asked = []
waiting = [b""]


def say(text):
    print(text, flush=True)


def called(_bus, sender, _path, _interface, method, parameters, invocation):
    if method == "ReadAll":
        callers.append(sender)
        if "silent" in sys.argv:
            asked.append((parameters, invocation))
            return say("asked")
        wanted = parameters.unpack()[0]
        found = {n: v for n, v in settings.items() if not wanted or n in wanted}
        invocation.return_value(GLib.Variant("(a{sa{sv}})", (found,)))
    elif method == "Read":
        namespace, key = parameters.unpack()
        value = settings.get(namespace, {}).get(key)
        if value is None:
            invocation.return_dbus_error("org.freedesktop.portal.Error.NotFound", "no such setting")
        else:
            # Twice in a variant, a mistake that real portals keep.
            invocation.return_value(GLib.Variant("(v)", (GLib.Variant("v", value),)))
    else:
        parent, title, options = parameters.unpack()
        say(f"{method} parent={parent.split(':')[0]} title={title} " + " ".join(f"{k}={options[k]}" for k in sorted(options)))
        if "silent" in sys.argv:
            return
        path = f"{PATH}/request/{sender[1:].replace('.', '_')}/{options['handle_token']}"
        dialogs.append((sender, path))
        if early:
            line(["answer", *early])
            bus.flush_sync()
            os._exit(0)
        invocation.return_value(GLib.Variant("(o)", (path,)))


def transferred(_bus, _sender, _path, _interface, _method, parameters, invocation):
    if parameters.unpack()[0] == "key":
        invocation.return_value(GLib.Variant("(as)", (["/tmp/Größe a.png", "/b"],)))
    else:
        invocation.return_dbus_error("org.freedesktop.DBus.Error.AccessDenied", "no such key")


def lines(source, _condition):
    # Several can have come at once, and a file that reads ahead would leave the others until the next one comes.
    text = os.read(source, 65536)
    if not text:
        loop.quit()
        return False
    *whole, waiting[0] = (waiting[0] + text).split(b"\n")
    for one in whole:
        line(one.decode().split())
    return True


def stranger():
    address = Gio.dbus_address_get_for_bus_sync(Gio.BusType.SESSION)
    flags = Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION
    return Gio.DBusConnection.new_for_address_sync(address, flags)


def line(words, by=bus):
    if words[0] == "stranger":
        other = stranger()
        line(words[1:], other)
        other.flush_sync()
        say("tried")
    elif words[0] == "set":
        value = GLib.Variant.parse(None, " ".join(words[3:]), None, None)
        changed = GLib.Variant("(ssv)", (words[1], words[2], value))
        if by == bus:
            settings.setdefault(words[1], {})[words[2]] = value
        # A signal for everybody is only sent to those who want it from this program, but one for a single program always arrives.
        for to in [None] if by == bus else [None, *callers]:
            by.emit_signal(to, PATH, "org.freedesktop.portal.Settings", "SettingChanged", changed)
    elif words[0] == "answer":
        sender, path = dialogs.pop() if by == bus else dialogs[-1]
        results = {"uris": GLib.Variant("as", words[2:]), "other": GLib.Variant("(sat)", ("x", [1, 2]))}
        response = GLib.Variant("(ua{sv})", (int(words[1]), results))
        by.emit_signal(sender, path, "org.freedesktop.portal.Request", "Response", response)
    elif words[0] == "speak":
        sys.argv.remove("silent")
        for parameters, invocation in asked:
            called(bus, invocation.get_sender(), PATH, "", "ReadAll", parameters, invocation)
    elif words[0] == "early":
        early.extend(words[1:])
        say("early")
    elif words[0] == "lost":
        lost = GLib.Variant("(sss)", (NAME, bus.get_unique_name(), ""))
        by.emit_signal(callers[-1], "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameOwnerChanged", lost)
    elif words[0] == "end":
        loop.quit()


for interface in Gio.DBusNodeInfo.new_for_xml(XML).interfaces:
    bus.register_object(PATH, interface, called)
bus.register_object("/org/freedesktop/portal/documents", Gio.DBusNodeInfo.new_for_xml(TRANSFER).interfaces[0], transferred)
Gio.bus_own_name_on_connection(bus, DOCUMENTS, Gio.BusNameOwnerFlags.NONE, None, None)
loop = GLib.MainLoop()
flags = Gio.BusNameOwnerFlags.ALLOW_REPLACEMENT
if "replace" in sys.argv:
    flags |= Gio.BusNameOwnerFlags.REPLACE
Gio.bus_own_name_on_connection(bus, NAME, flags, lambda *_: say("ready"), lambda *_: loop.quit())
GLib.io_add_watch(sys.stdin.fileno(), GLib.IO_IN | GLib.IO_HUP, lines)
loop.run()
