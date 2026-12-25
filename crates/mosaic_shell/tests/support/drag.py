"""A window to drag something from, for the tests. Needs PyGObject and GTK 3. The arguments are addresses, or one text.

After `key`, the first one also is what programs get that may not open files of others: a key for the portal.
"""

import sys

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk

if sys.argv[1:] == ["check"]:
    sys.exit(0)


def say(text):
    print(text, flush=True)


key = sys.argv.pop(2) if sys.argv[1] == "key" else None
if key:
    del sys.argv[1]
KEYS = "application/vnd.portal.filetransfer"


def give(_window, _context, data, _info, _time):
    if data.get_target().name() == KEYS:
        data.set(data.get_target(), 8, key.encode())
    elif addresses:
        data.set_uris(sys.argv[1:])
    else:
        data.set_text(sys.argv[1], -1)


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
if key:
    targets = box.drag_source_get_target_list()
    targets.add(Gdk.Atom.intern(KEYS, False), 0, 0)
    box.drag_source_set_target_list(targets)
box.connect("drag-data-get", give)
box.connect("drag-data-delete", lambda *_: say("delete"))
box.connect("drag-failed", lambda *_: say("failed"))
box.connect("drag-end", lambda _w, context: say(f"end {context.get_selected_action().first_value_nick}"))
window.add(box)
window.connect("map-event", lambda *_: say("ready"))
window.connect("destroy", Gtk.main_quit)
window.show_all()
Gtk.main()
