"""A program that is already open when somebody opens a link, for the tests. Needs PyGObject and GTK 4.

`raise <token>` on its standard input brings its window to the front.
"""

import os
import sys

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import GLib, Gtk

if sys.argv[1:] == ["check"]:
    sys.exit(0)


text = b""


def told(source, _condition):
    global text
    more = os.read(source, 4096)
    if not more:
        loop.quit()
        return False
    # A line can come in parts.
    *lines, text = (text + more).split(b"\n")
    for line in lines:
        window.set_startup_id(line.split()[1].decode())
        window.present()
    return True


Gtk.init()
loop = GLib.MainLoop()
window = Gtk.Window(title="Other", default_width=200, default_height=100)
window.connect("notify::is-active", lambda *_: print(f"active {window.is_active()}", flush=True))
window.present()
GLib.io_add_watch(sys.stdin.fileno(), GLib.IO_IN | GLib.IO_HUP, told)
loop.run()
