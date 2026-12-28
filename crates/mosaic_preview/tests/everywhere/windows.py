"""A window on Windows: UI Automation says what is in it, and events of the system move the mouse and press keys."""

import contextlib
import ctypes
import os
import time

import uiautomation as ui
from PIL import ImageGrab

from place import Place

SPACE, ALT, F4 = 0x20, 0x12, 0x73
user32 = ctypes.windll.user32


class Window(Place):
    @staticmethod
    @contextlib.contextmanager
    def desktop(_):
        yield dict(os.environ)

    @classmethod
    def of(cls, process, _):
        for window in ui.GetRootControl().GetChildren():
            # The console of a program belongs to it too.
            if window.ProcessId == process and window.ClassName != "ConsoleWindowClass":
                return cls(window)
        return None

    def __init__(self, window):
        self.window = window
        window.SetActive()

    def views(self):
        found = []
        # A view can go while it is asked.
        with contextlib.suppress(Exception):
            for control, _ in ui.WalkControl(self.window, includeTop=True):
                box = control.BoundingRectangle
                found.append((control.Name, (box.left, box.top, box.width(), box.height())))
        return found

    def mouse(self, x, y):
        user32.SetCursorPos(int(x), int(y))
        time.sleep(0.05)
        for kind in [0x2, 0x4]:
            user32.mouse_event(kind, 0, 0, 0, 0)
            time.sleep(0.05)

    def keys(self, *codes):
        for code in codes:
            user32.keybd_event(code, 0, 0, 0)
        for code in reversed(codes):
            user32.keybd_event(code, 0, 0x2, 0)

    def press(self, key):
        self.keys({"space": SPACE}[key])

    def picture(self, path):
        self.screen(path.with_suffix(".png"), None)

    @staticmethod
    def screen(path, _):
        ImageGrab.grab(all_screens=True).save(path)

    def close(self):
        self.keys(ALT, F4)
