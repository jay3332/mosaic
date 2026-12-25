"""A screen reader for the tests: prints what it finds in the probe, and acts on it. Needs PyGObject and libatspi."""

import sys
import time
import warnings

warnings.simplefilter("ignore")

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib

if sys.argv[1:] == ["check"]:
    sys.exit(0)

events = []
listener = Atspi.EventListener.new(
    lambda e: events.append((e.type, e.detail1, e.detail2, e.source.get_name() if e.source else None))
)
listener.register("object")
listener.register("window")


def pump(seconds):
    context = GLib.MainContext.default()
    end = time.time() + seconds
    while time.time() < end:
        while context.pending():
            context.iteration(False)
        time.sleep(0.01)


def find():
    end = time.time() + 15
    while time.time() < end:
        pump(0.1)
        desktop = Atspi.get_desktop(0)
        for i in range(desktop.get_child_count()):
            app = desktop.get_child_at_index(i)
            if app and app.get_name() == "Probe" and app.get_child_count():
                return app
    sys.exit("the probe isn't on the bus")


def say(node, depth=0):
    component = node.get_component_iface()
    place = component.get_extents(Atspi.CoordType.WINDOW) if component else None
    print(
        "  " * depth + node.get_role_name(),
        repr(node.get_name()),
        (place.x, place.y, place.width, place.height) if place else None,
        " ".join(sorted(s.value_nick for s in node.get_state_set().get_states())),
    )
    for i in range(node.get_child_count()):
        child = node.get_child_at_index(i)
        assert child.get_parent() == node and child.get_index_in_parent() == i
        say(child, depth + 1)


def text_places(field):
    """Where letters and the caret are."""
    text = field.get_text_iface()
    assert field.get_editable_text_iface().set_text_contents("hello")
    pump(0.5)
    first = text.get_character_extents(0, Atspi.CoordType.WINDOW)
    print("character", first.x, first.y, first.width, first.height)
    print("offset", text.get_offset_at_point(first.x + 2 * first.width + 1, first.y + 2, Atspi.CoordType.WINDOW))
    caret = text.get_character_extents(text.get_caret_offset(), Atspi.CoordType.WINDOW)
    print("caret", caret.x, caret.y, caret.width, caret.height)


if sys.argv[1:] == ["absent"]:
    pump(0.1)
    desktop = Atspi.get_desktop(0)
    names = [desktop.get_child_at_index(i) for i in range(desktop.get_child_count())]
    sys.exit(any(a and a.get_name() == "Probe" for a in names))

app = find()
print("toolkit", app.get_toolkit_name(), "pid", app.get_process_id())
say(app)
window = app.get_child_at_index(0)
button, check, field = (window.get_child_at_index(i) for i in range(3))
if sys.argv[1:] == ["places"]:
    area = check.get_component_iface().get_extents(Atspi.CoordType.WINDOW)
    found = window.get_component_iface().get_accessible_at_point(area.x + 1, area.y + 1, Atspi.CoordType.WINDOW)
    print("point", repr(found.get_name()))
    text_places(field)
    sys.exit()
found = window.get_component_iface().get_accessible_at_point(20, 60, Atspi.CoordType.WINDOW)
print("point", found.get_name())
print("action", check.get_action_iface().get_action_name(0), check.get_action_iface().do_action(0))
pump(0.3)
print("checked", check.get_state_set().contains(Atspi.StateType.CHECKED))
print("set", field.get_editable_text_iface().set_text_contents("hello wörld again"))
pump(0.3)
text = field.get_text_iface()
print("text", repr(Atspi.Text.get_text(text, 0, -1)), text.get_character_count(), text.get_caret_offset())
word = text.get_string_at_offset(7, Atspi.TextGranularity.WORD)
print("word", repr(word.content), word.start_offset, word.end_offset)
place = text.get_character_extents(2, Atspi.CoordType.WINDOW)
print("character", place.x, place.y, place.width, place.height)
print("offset", text.get_offset_at_point(35, 95, Atspi.CoordType.WINDOW))
print("caret", text.set_caret_offset(3))
value = window.get_child_at_index(4).get_value_iface()
numbers = value.get_current_value(), value.get_minimum_value(), value.get_maximum_value(), value.get_minimum_increment()
print("value", *numbers, value.set_current_value(5))
print("focus", button.get_component_iface().grab_focus())
pump(0.5)
for event in events:
    print("event", *event)
