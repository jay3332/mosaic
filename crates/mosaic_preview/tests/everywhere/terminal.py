"""A program in a terminal: a real one of the system, with pyte as what shows it."""

import os
import re
import sys
import threading

import pyte

from place import Place, until

COLUMNS, LINES = 60, 24


class Terminal(Place):
    def __init__(self, folder, name, command):
        super().__init__(folder, name)
        self.screen = pyte.Screen(COLUMNS, LINES)
        self.stream = pyte.Stream(self.screen)
        self.lock = threading.Lock()
        self.heard = ""
        environment = {**os.environ, "TERM": "xterm-256color", "COLORTERM": "truecolor"}
        self.process = (Windows if sys.platform == "win32" else Unix)(command, environment)
        # What the terminal answers when it is asked.
        self.screen.write_process_input = self.process.write
        threading.Thread(target=self.listen, daemon=True).start()

    def listen(self):
        while text := self.process.read():
            with self.lock:
                self.heard += text
                # These are newer than pyte, which would show their ends as text.
                self.stream.feed(re.sub(r"\x1b\[[<>=][0-9;]*[a-zA-Z]|\x1b[P_^].*?\x1b\\", "", text))

    def lines(self):
        with self.lock:
            return list(self.screen.display)

    def views(self):
        """Each word with its place, and each line."""
        for y, line in enumerate(self.lines()):
            yield line, (0, y, COLUMNS, 1)
            # What stands together, with single spaces in it.
            for found in re.finditer(r"[^\s│┃▏▕|]+(?: [^\s│┃▏▕|]+)*", line):
                yield found[0], (found.start(), y, len(found[0]), 1)
            for found in re.finditer(r"[\w.:]+", line):
                yield found[0], (found.start(), y, len(found[0]), 1)

    def mouse(self, x, y):
        for end in "Mm":
            self.process.write(f"\x1b[<0;{int(x) + 1};{int(y) + 1}{end}")

    def press(self, key):
        self.process.write({"space": " "}[key])

    def picture(self, path):
        path.with_suffix(".txt").write_text("\n".join(line.rstrip() for line in self.lines()) + "\n", encoding="utf-8")

    def close(self):
        self.process.write("\x03")

    def has_ended(self):
        return self.process.has_ended()

    def kill(self):
        self.process.kill()


class Unix:
    def __init__(self, command, environment):
        import fcntl
        import pty
        import struct
        import termios

        self.id, self.file = pty.fork()
        if self.id == 0:
            fcntl.ioctl(0, termios.TIOCSWINSZ, struct.pack("4H", LINES, COLUMNS, 0, 0))
            os.execve(command[0], command, environment)
        self.end = None
        self.rest = b""

    def read(self):
        try:
            data = self.rest + os.read(self.file, 1 << 16)
        except OSError:
            return ""
        # A letter can be cut in two.
        for cut in range(4):
            try:
                text = data[: len(data) - cut].decode()
                self.rest = data[len(data) - cut :]
                return text or "\0"
            except UnicodeDecodeError:
                pass
        self.rest = b""
        return data.decode(errors="replace")

    def write(self, text):
        os.write(self.file, text.encode())

    def has_ended(self):
        if self.end is None:
            found, status = os.waitpid(self.id, os.WNOHANG)
            self.end = status if found else None
        return self.end is not None

    def kill(self):
        if not self.has_ended():
            os.kill(self.id, 9)


class Windows:
    def __init__(self, command, environment):
        from winpty import PtyProcess

        self.process = PtyProcess.spawn(command, dimensions=(LINES, COLUMNS), env=environment)

    def read(self):
        try:
            return self.process.read(1 << 16) or "\0"
        except EOFError:
            return ""

    def write(self, text):
        self.process.write(text)

    def has_ended(self):
        return not self.process.isalive()

    def kill(self):
        if self.process.isalive():
            self.process.terminate(force=True)
