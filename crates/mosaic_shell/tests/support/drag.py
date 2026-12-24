"""A window full of files to drag, for the tests. Needs PyGObject and GTK 3. The arguments are addresses of files."""

import sys

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk

if sys.argv[1:] == ["check"]:
    sys.exit(0)


def say(text):
    print(text, flush=True)


window = Gtk.Window(title="Files")
window.set_default_size(200, 200)
box = Gtk.EventBox()
box.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [], Gdk.DragAction.COPY | Gdk.DragAction.MOVE)
box.drag_source_add_uri_targets()
box.connect("drag-begin", lambda *_: say("begin"))
box.connect("drag-data-get", lambda _w, _c, data, _i, _t: data.set_uris(sys.argv[1:]))
box.connect("drag-data-delete", lambda *_: say("delete"))
box.connect("drag-failed", lambda *_: say("failed"))
box.connect("drag-end", lambda _w, context: say(f"end {context.get_selected_action().first_value_nick}"))
window.add(box)
window.connect("map-event", lambda *_: say("ready"))
window.connect("destroy", Gtk.main_quit)
window.show_all()
Gtk.main()
