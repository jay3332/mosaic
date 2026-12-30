"""What tells programs of sleep and of the end of a session, and keeps the screen on, for the tests: logind, a session manager, the service for screen
savers, the service that knows where the computer is, and the portal. Needs PyGObject.

The arguments say who is there: `logind`, `gnome`, `xfce`, `saver`, `geoclue`, `portal`. With `refuse` nobody keeps the screen on or tells a place. It says what it is asked, and these lines on its standard input make it act:

- `sleep`, `wake`, `off`, `on`: logind says that the computer sleeps, has woken up, is switched off, or stays on after all. It says `released` when the
  program no longer keeps it waiting.
- `query`, `end`, `cancel`, `stop`: the session manager asks whether the session may end, ends it, calls it off, and sends the program away.
- `state 2`: the portal says that the session is in this state.
- `place 59.3 18.1 300`: the computer is there now, with this accuracy.
- `stranger <line>`: another program on the bus tries to do the same.
"""

import os
import sys

import gi

gi.require_version("Gio", "2.0")
from gi.repository import Gio, GLib

if sys.argv[1:] == ["check"]:
    sys.exit(0)

LOGIND = "org.freedesktop.login1"
LOGIND_PATH = "/org/freedesktop/login1"
LOGIND_XML = """<node><interface name="org.freedesktop.login1.Manager">
<method name="Inhibit"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="h" direction="out"/></method>
</interface></node>"""
# The name on the bus, the path, the interface, and the one for a single program.
MANAGERS = {
    "gnome": ("org.gnome.SessionManager", "/org/gnome/SessionManager", "org.gnome.SessionManager", "org.gnome.SessionManager.ClientPrivate"),
    "xfce": ("org.xfce.SessionManager", "/org/xfce/SessionManager", "org.xfce.Session.Manager", "org.xfce.Session.Client"),
}
MANAGER_XML = """<node><interface name="{}">
<method name="RegisterClient"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="o" direction="out"/></method>
</interface></node>"""
CLIENT_XML = """<node><interface name="{}">
<method name="EndSessionResponse"><arg type="b" direction="in"/><arg type="s" direction="in"/></method>
</interface></node>"""
PORTAL = "org.freedesktop.portal.Desktop"
PORTAL_PATH = "/org/freedesktop/portal/desktop"
INHIBIT = "org.freedesktop.portal.Inhibit"
PORTAL_XML = """<node><interface name="org.freedesktop.portal.Inhibit">
<method name="CreateMonitor"><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/></method>
<method name="QueryEndResponse"><arg type="o" direction="in"/></method>
<method name="Inhibit"><arg type="s" direction="in"/><arg type="u" direction="in"/><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/></method>
</interface></node>"""
REQUEST_XML = """<node><interface name="org.freedesktop.portal.Request"><method name="Close"/></interface></node>"""
SAVER = "org.freedesktop.ScreenSaver"
SAVER_PATH = "/org/freedesktop/ScreenSaver"
SAVER_XML = """<node><interface name="org.freedesktop.ScreenSaver">
<method name="Inhibit"><arg type="s" direction="in"/><arg type="s" direction="in"/><arg type="u" direction="out"/></method>
<method name="UnInhibit"><arg type="u" direction="in"/></method>
</interface></node>"""

GEOCLUE = "org.freedesktop.GeoClue2"
GEOCLUE_XML = """<node><interface name="org.freedesktop.GeoClue2.Manager"><method name="GetClient"><arg type="o" direction="out"/></method></interface></node>"""
LOCATOR = "org.freedesktop.GeoClue2.Client"
LOCATOR_XML = """<node><interface name="org.freedesktop.GeoClue2.Client"><method name="Start"/><method name="Stop"/>
<property name="DesktopId" type="s" access="readwrite"/><property name="RequestedAccuracyLevel" type="u" access="readwrite"/></interface></node>"""
PLACE = "org.freedesktop.GeoClue2.Location"
PLACE_XML = """<node><interface name="org.freedesktop.GeoClue2.Location"><property name="Latitude" type="d" access="read"/>
<property name="Longitude" type="d" access="read"/><property name="Accuracy" type="d" access="read"/>
<property name="Timestamp" type="(tt)" access="read"/><property name="Description" type="s" access="read"/></interface></node>"""
LOCATION = "org.freedesktop.portal.Location"
LOCATION_XML = """<node><interface name="org.freedesktop.portal.Location">
<method name="CreateSession"><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/></method>
<method name="Start"><arg type="o" direction="in"/><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/></method>
</interface></node>"""
SESSION_XML = """<node><interface name="org.freedesktop.portal.Session"><method name="Close"/></interface></node>"""

bus = Gio.bus_get_sync(Gio.BusType.SESSION)
clients = []
waiting = [b""]
delays = []


def say(text):
    print(text, flush=True)


def interface(xml):
    return Gio.DBusNodeInfo.new_for_xml(xml).interfaces[0]


def released(fd, _condition):
    os.close(fd)
    delays.remove(fd)
    say("released")
    return False


def called(_bus, sender, path, name, method, parameters, invocation):
    arguments = parameters.unpack()
    if name in (SAVER, INHIBIT) and method == "Inhibit":
        if "refuse" in sys.argv:
            invocation.return_dbus_error("org.freedesktop.DBus.Error.AccessDenied", "no")
        elif name == SAVER:
            invocation.return_value(GLib.Variant("(u)", (7,)))
        else:
            request = f"{PORTAL_PATH}/request/awake"
            bus.register_object(request, interface(REQUEST_XML), called)
            invocation.return_value(GLib.Variant("(o)", (request,)))
    elif method == "GetClient":
        client = f"/org/freedesktop/GeoClue2/Client/{len(clients) + 1}"
        bus.register_object(client, interface(LOCATOR_XML), called, None, written)
        clients.append((sender, client, LOCATOR))
        invocation.return_value(GLib.Variant("(o)", (client,)))
    elif name == LOCATOR and method == "Start" and "refuse" in sys.argv:
        invocation.return_dbus_error("org.freedesktop.DBus.Error.AccessDenied", "no")
    elif name == LOCATION and method == "CreateSession":
        who = sender[1:].replace(".", "_")
        session = f"{PORTAL_PATH}/session/{who}/{arguments[0]['session_handle_token']}"
        bus.register_object(session, interface(SESSION_XML), called)
        clients.append((sender, session, LOCATION))
        invocation.return_value(GLib.Variant("(o)", (session,)))
    elif name == LOCATION:
        request = f"{PORTAL_PATH}/request/{sender[1:].replace('.', '_')}/{arguments[2]['handle_token']}"
        invocation.return_value(GLib.Variant("(o)", (request,)))
        answer = GLib.Variant("(ua{sv})", (1 if "refuse" in sys.argv else 0, {}))
        bus.emit_signal(sender, request, "org.freedesktop.portal.Request", "Response", answer)
    elif method == "Inhibit":
        ours, theirs = os.pipe()
        files = Gio.UnixFDList.new_from_array([theirs])
        delays.append(ours)
        GLib.unix_fd_add_full(GLib.PRIORITY_DEFAULT, ours, GLib.IO_HUP, released)
        invocation.return_value_with_unix_fd_list(GLib.Variant("(h)", (0,)), files)
    elif method == "RegisterClient":
        client = f"{path}/Client{len(clients) + 1}"
        kind = next(m for m in MANAGERS.values() if m[2] == name)[3]
        bus.register_object(client, interface(CLIENT_XML.format(kind)), called)
        clients.append((sender, client, kind))
        invocation.return_value(GLib.Variant("(o)", (client,)))
    elif method == "CreateMonitor":
        who = sender[1:].replace(".", "_")
        clients.append((sender, f"{PORTAL_PATH}/session/{who}/{arguments[1]['session_handle_token']}", INHIBIT))
        invocation.return_value(GLib.Variant("(o)", (f"{PORTAL_PATH}/request/{who}/{arguments[1]['handle_token']}",)))
    else:
        invocation.return_value(None)
    say(f"{method} {arguments}")


def written(_bus, _sender, _path, _name, what, value):
    say(f"{what} = {value.unpack()}")
    return True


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
    def tell(member, kind, value, path=LOGIND_PATH, name="org.freedesktop.login1.Manager", to=None):
        # For everybody, and for each program that doesn't ask for it.
        for one in [to] if by == bus else [None, *(c[0] for c in clients)]:
            by.emit_signal(one, path, name, member, GLib.Variant(kind, value) if kind else None)

    word = words[0]
    if word == "stranger":
        address = Gio.dbus_address_get_for_bus_sync(Gio.BusType.SESSION)
        flags = Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION
        other = Gio.DBusConnection.new_for_address_sync(address, flags)
        line(words[1:], other)
        other.flush_sync()
        say("tried")
    elif word in ("sleep", "wake"):
        tell("PrepareForSleep", "(b)", (word == "sleep",))
    elif word in ("off", "on"):
        tell("PrepareForShutdown", "(b)", (word == "off",))
    elif word in ("query", "end", "cancel", "stop"):
        member = {"query": "QueryEndSession", "end": "EndSession", "cancel": "CancelEndSession", "stop": "Stop"}[word]
        to, path, kind = clients[-1]
        tell(member, "(u)" if word in ("query", "end") else None, (0,), path, kind, to)
    elif word == "place":
        to, path, kind = clients[-1]
        latitude, longitude, accuracy = map(float, words[1:])
        now = GLib.get_real_time()
        place = {
            "Latitude": GLib.Variant("d", latitude),
            "Longitude": GLib.Variant("d", longitude),
            "Accuracy": GLib.Variant("d", accuracy),
            "Description": GLib.Variant("s", "somewhere"),
            "Timestamp": GLib.Variant("(tt)", (now // 1000000, now % 1000000)),
        }
        if kind == LOCATION:
            tell("LocationUpdated", "(oa{sv})", (path, place), PORTAL_PATH, kind, to)
            return
        new = f"{path}/Location/{now}"
        bus.register_object(new, interface(PLACE_XML), None, lambda _bus, _sender, _path, _name, what: place[what])
        tell("LocationUpdated", "(oo)", ("/", new), path, kind, to)
    elif word == "state":
        to, path, kind = clients[-1]
        state = {"screensaver-active": GLib.Variant("b", False), "session-state": GLib.Variant("u", int(words[1]))}
        tell("StateChanged", "(oa{sv})", (path, state), PORTAL_PATH, kind, to)


names = []
if "logind" in sys.argv:
    bus.register_object(LOGIND_PATH, interface(LOGIND_XML), called)
    names.append(LOGIND)
for manager in MANAGERS:
    if manager in sys.argv:
        name, path, kind, _ = MANAGERS[manager]
        bus.register_object(path, interface(MANAGER_XML.format(kind)), called)
        names.append(name)
if "portal" in sys.argv:
    bus.register_object(PORTAL_PATH, interface(PORTAL_XML), called)
    bus.register_object(PORTAL_PATH, interface(LOCATION_XML), called)
    names.append(PORTAL)
if "saver" in sys.argv:
    bus.register_object(SAVER_PATH, interface(SAVER_XML), called)
    names.append(SAVER)
if "geoclue" in sys.argv:
    bus.register_object("/org/freedesktop/GeoClue2/Manager", interface(GEOCLUE_XML), called)
    names.append(GEOCLUE)
loop = GLib.MainLoop()
for name in names:
    Gio.bus_own_name_on_connection(bus, name, Gio.BusNameOwnerFlags.NONE, lambda *_: say("ready"), lambda *_: loop.quit())
GLib.io_add_watch(sys.stdin.fileno(), GLib.IO_IN | GLib.IO_HUP, lines)
loop.run()
