"""A window on macOS: the accessibility of the system says what is in it, and events of the system move the mouse and press keys."""

import contextlib
import os
import subprocess
import time

import ApplicationServices as ax
import Quartz

from place import Failed, Place

KEYS = {"space": 49, "w": 13}


def ask(element, name):
    error, value = ax.AXUIElementCopyAttributeValue(element, name, None)
    return value if error == 0 else None


class Window(Place):
    @staticmethod
    @contextlib.contextmanager
    def desktop(_):
        if not ax.AXIsProcessTrusted():
            raise Failed("this program may not use the accessibility of macOS (System Settings, Privacy & Security, Accessibility)")
        yield dict(os.environ)

    @classmethod
    def of(cls, process, _):
        application = ax.AXUIElementCreateApplication(process)
        windows = ask(application, "AXWindows")
        return cls(process, application, windows[0]) if windows else None

    def __init__(self, process, application, window):
        self.process, self.window = process, window
        # Programs that a terminal starts don't come to the front by themselves.
        ax.AXUIElementSetAttributeValue(application, "AXFrontmost", True)
        ax.AXUIElementPerformAction(window, "AXRaise")

    def views(self):
        found = []

        def look(element):
            place, size = ask(element, "AXPosition"), ask(element, "AXSize")
            if place is not None and size is not None:
                _, at = ax.AXValueGetValue(place, ax.kAXValueCGPointType, None)
                _, large = ax.AXValueGetValue(size, ax.kAXValueCGSizeType, None)
                box = (at.x, at.y, large.width, large.height)
                for name in ["AXTitle", "AXDescription", "AXValue"]:
                    if isinstance(said := ask(element, name), str) and said:
                        found.append((said, box))
            for child in ask(element, "AXChildren") or []:
                look(child)

        look(self.window)
        return found

    def mouse(self, x, y):
        for kind in [Quartz.kCGEventMouseMoved, Quartz.kCGEventLeftMouseDown, Quartz.kCGEventLeftMouseUp]:
            event = Quartz.CGEventCreateMouseEvent(None, kind, (x, y), Quartz.kCGMouseButtonLeft)
            Quartz.CGEventPost(Quartz.kCGHIDEventTap, event)
            time.sleep(0.05)

    def press(self, key, flags=0):
        for is_down in [True, False]:
            event = Quartz.CGEventCreateKeyboardEvent(None, KEYS[key], is_down)
            Quartz.CGEventSetFlags(event, flags)
            Quartz.CGEventPost(Quartz.kCGHIDEventTap, event)
            time.sleep(0.05)

    def picture(self, path):
        self.screen(path.with_suffix(".png"), None)

    @staticmethod
    def screen(path, _):
        subprocess.run(["screencapture", "-x", str(path)], check=False)

    def close(self):
        self.press("w", Quartz.kCGEventFlagMaskCommand)
