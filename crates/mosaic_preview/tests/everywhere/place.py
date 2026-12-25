"""Where a program runs, and waiting for what it shows."""

import time


class Failed(Exception):
    pass


def until(what, test, seconds=30):
    """Waits for something, and says how long that took."""
    begin = time.monotonic()
    while True:
        if found := test():
            print(f"  {time.monotonic() - begin:6.2f} s  {what}", flush=True)
            return found
        if time.monotonic() - begin > seconds:
            raise Failed(f"{what}: not after {seconds} s")
        time.sleep(0.02)


class Place:
    """Where a program runs. What is seen is a list of texts, each with a box."""

    def __init__(self, folder, name):
        self.folder, self.name = folder, name

    def find(self, text):
        """The box of what says exactly this."""
        return next((box for said, box in self.views() if said == text), None)

    def wait(self, text):
        return until(f"{text!r} is seen", lambda: self.find(text))

    def wait_part(self, text):
        return until(f"{text!r} is part of what is seen", lambda: any(text in said for said, _ in self.views()))

    def wait_without(self, text):
        return until(f"{text!r} is gone", lambda: not any(text in said for said, _ in self.views()))

    def click(self, text):
        x, y, width, height = self.wait(text)
        self.mouse(x + width / 2, y + height / 2)

    def keep(self, name):
        self.picture(self.folder / f"{self.name}-{name}")
