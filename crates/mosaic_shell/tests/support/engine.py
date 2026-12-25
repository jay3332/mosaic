"""An input method for GNOME with three keys, for the tests. Needs PyGObject and IBus.

`a` adds `あ` to the composition, `s` finishes it with `。`, and `d` deletes the character before the caret. It says what it hears of the field.
"""

import sys

import gi

gi.require_version("IBus", "1.0")
from gi.repository import GLib, IBus

if sys.argv[1:] == ["check"]:
    sys.exit(0)

NAME = "tests"


def say(*words):
    print(*words, flush=True)


class Engine(IBus.Engine):
    __gtype_name__ = "TestsEngine"
    composed = ""

    def show(self):
        text, length = IBus.Text.new_from_string(self.composed), len(self.composed)
        text.append_attribute(IBus.AttrType.UNDERLINE, IBus.AttrUnderline.SINGLE, 0, length)
        self.update_preedit_text(text, length, length > 0)

    def do_process_key_event(self, key, _code, state):
        if state & (IBus.ModifierType.RELEASE_MASK | IBus.ModifierType.CONTROL_MASK):
            return False
        if key == ord("a"):
            self.composed += "あ"
        elif key == ord("s"):
            self.commit_text(IBus.Text.new_from_string(self.composed + "。"))
            self.composed = ""
        elif key == ord("d"):
            self.delete_surrounding_text(-1, 1)
            return True
        else:
            return False
        self.show()
        return True

    def do_set_surrounding_text(self, text, caret, _anchor):
        say("around", text.get_text(), caret)

    def do_set_cursor_location(self, x, y, width, height):
        say("caret", x, y, width, height)

    def do_enable(self):
        # It only hears of the text after it has asked once.
        self.get_surrounding_text()

    def do_focus_out(self):
        self.composed = ""


def choose():
    def chosen(bus, result):
        say("ready" if bus.set_global_engine_async_finish(result) else "failed")

    bus.set_global_engine_async(NAME, 5000, None, chosen)
    return False


IBus.init()
bus = IBus.Bus()
if not bus.is_connected():
    sys.exit("no IBus")
factory = IBus.Factory.new(bus.get_connection())
factory.add_engine(NAME, Engine.__gtype__)
component = IBus.Component.new("org.freedesktop.IBus.Tests", "Tests", "1", "", "", "", "", NAME)
component.add_engine(IBus.EngineDesc.new(NAME, "Tests", "", "en", "", "", "", "default"))
bus.register_component(component)
GLib.idle_add(choose)
GLib.MainLoop().run()
