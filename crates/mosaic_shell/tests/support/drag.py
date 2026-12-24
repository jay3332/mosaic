"""A window to drag something from, for the tests. Needs PyGObject and GTK 3. The arguments are addresses, or one text."""

import sys

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk

if sys.argv[1:] == ["check"]:
    sys.exit(0)


def say(text):
    print(text, flush=True)


# Tests look for this color.
style = Gtk.CssProvider()
style.load_from_data(b"#source { background: rgb(200, 30, 160); }")
Gtk.StyleContext.add_provider_for_screen(Gdk.Screen.get_default(), style, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
window = Gtk.Window(title="Source")
window.set_default_size(200, 400)
box = Gtk.EventBox(name="source")
box.drag_source_set(Gdk.ModifierType.BUTTON1_MASK, [], Gdk.DragAction.COPY | Gdk.DragAction.MOVE)
addresses = ":/" in sys.argv[1]
(box.drag_source_add_uri_targets if addresses else box.drag_source_add_text_targets)()
box.connect("drag-begin", lambda *_: say("begin"))
box.connect("drag-data-get", lambda _w, _c, data, _i, _t: data.set_uris(sys.argv[1:]) if addresses else data.set_text(sys.argv[1], -1))
box.connect("drag-data-delete", lambda *_: say("delete"))
box.connect("drag-failed", lambda *_: say("failed"))
box.connect("drag-end", lambda _w, context: say(f"end {context.get_selected_action().first_value_nick}"))
window.add(box)
window.connect("map-event", lambda *_: say("ready"))
window.connect("destroy", Gtk.main_quit)
window.show_all()
Gtk.main()
