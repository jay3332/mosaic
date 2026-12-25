"""Does what a person does with `mosaic run`, on Linux, macOS and Windows: opens a program, presses its buttons, changes its file, makes a mistake in it,
corrects that and closes it. Once in a window and once in a terminal, then `tree`, `render` and `try`.

    python3 everywhere.py target/debug/mosaic pictures       # on each system; pictures and texts go to that folder
    python3 everywhere.py --compare linux macos windows      # these folders have the same texts and nearly the same pictures

The mouse and the keys are those of the system, and what a window shows is asked as a screen reader does. `requirements.txt` has the packages for that.
Linux needs Xvfb, Openbox, xdotool, ImageMagick, D-Bus and the accessibility bus too, and works without a display.
"""

import os
import pathlib
import re
import subprocess
import sys
import tempfile

from place import Failed, until

HERE = pathlib.Path(__file__).resolve().parent
COUNTER = HERE.parents[3] / "examples/counter.mos"
NUMBER = 'Text("$count",'
SIZE = "480x320"


def play(place, file):
    """What the person does. The number says after each step whether it arrived."""
    source = COUNTER.read_text(encoding="utf-8")
    assert source.count(NUMBER) == 1
    line = source[: source.index(NUMBER)].count("\n") + 1

    def save(number):
        file.write_text(source.replace(NUMBER, f"Text({number},"), encoding="utf-8")

    place.wait("More")
    place.wait("0")
    place.keep("1-begin")
    place.click("More")
    place.wait("1")
    place.press("space")
    place.wait("2")
    place.click("Less")
    place.wait("1")

    # The state stays when the file changes.
    save('"Pressed $count times"')
    place.wait("Pressed 1 times")
    place.keep("2-changed")
    save('"$cuont"')
    place.wait_part(f"counter.mos:{line}:")
    place.wait_part("cuont")
    place.keep("3-mistake")
    save('"$count"')
    place.wait("1")
    place.wait_without("counter.mos:")
    place.click("More")
    place.wait("2")
    place.keep("4-corrected")


def in_window(mosaic, folder, work):
    if sys.platform == "darwin":
        from mac import Window
    elif sys.platform == "win32":
        from windows import Window
    else:
        from linux import Window
    file = work / "window" / "counter.mos"
    file.parent.mkdir()
    file.write_bytes(COUNTER.read_bytes())
    log = folder / "window.log"
    with Window.desktop(work) as environment, open(log, "wb") as output:
        command = [mosaic, "run", str(file), "--size", SIZE]
        place = None
        program = subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=output, stderr=output, env=environment)
        try:
            place = until("the window is there", lambda: alive(program) and Window.of(program.pid, environment))
            place.folder, place.name = folder, "window"
            play(place, file)
            place.close()
            until("the command has ended", lambda: program.poll() is not None)
            if program.returncode:
                raise Failed(f"it ended with {program.returncode}")
        except Failed:
            if place:
                print("  what is seen:", *place.views(), sep="\n    ")
            Window.screen(folder / "window-failed.png", environment)
            raise
        finally:
            if program.poll() is None:
                program.kill()
            print(f"=== {log.name}", log.read_text(encoding="utf-8", errors="replace"), sep="\n")


def alive(program):
    if program.poll() is not None:
        raise Failed(f"it ended with {program.returncode}")
    return True


def in_terminal(mosaic, folder, work):
    from terminal import Terminal

    file = work / "terminal" / "counter.mos"
    file.parent.mkdir()
    file.write_bytes(COUNTER.read_bytes())
    place = Terminal(folder, "terminal", [mosaic, "run", str(file), "--target", "terminal"])
    try:
        play(place, file)
        place.close()
        until("the command has ended", place.has_ended)
    except Failed:
        place.keep("failed")
        raise
    finally:
        place.kill()


def commands(mosaic, folder, _):
    """What needs no window: the same on every system."""
    around = ["--size", SIZE, "--dark", "both"]
    for name, words in {
        "tree.txt": ["tree", COUNTER, "--size", SIZE, "--source"],
        "render.txt": ["render", COUNTER, *around, "-o", folder / "render.png"],
        "try.txt": ["try", COUNTER, 'click button "More"; press enter; click button "Less"', "--size", SIZE, "--render", "end", "-o", folder / "try.png"],
    }.items():
        result = subprocess.run([mosaic, *words], capture_output=True, encoding="utf-8", timeout=60)
        text = result.stdout + result.stderr
        print(f"=== {' '.join(map(str, words[:1]))}: {result.returncode}", text, sep="\n")
        # Paths are those of the system.
        text = text.replace(str(COUNTER), "counter.mos").replace(str(folder) + os.sep, "").replace("\\", "/")
        (folder / name).write_text(text, encoding="utf-8", newline="\n")
        if result.returncode:
            raise Failed(f"{words[0]} ended with {result.returncode}")


def system(folder):
    return folder.name.removeprefix("run-")


def compare(folders):
    from PIL import Image, ImageChops

    first, wrong = pathlib.Path(folders[0]), []
    for name in ["tree.txt", "render.txt", "try.txt", "render.png", "try.png"]:
        for other in map(pathlib.Path, folders[1:]):
            if name.endswith(".txt"):
                # The command says where a picture is, which begins with the name of the system.
                a, b = ((folder / name).read_text(encoding="utf-8").replace(system(folder), "…") for folder in [first, other])
                is_same = a == b
                said = "the same" if is_same else "another text"
            else:
                a, b = (Image.open(folder / name).convert("RGB") for folder in [first, other])
                largest = max(high for _, high in ImageChops.difference(a, b).getextrema()) if a.size == b.size else 255
                # Processors round differently, which is one step of a color.
                is_same, said = largest <= 2, f"colors differ by {largest} of 255 at most"
            print(f"{name}: {first} and {other}: {said}")
            if not is_same:
                wrong.append(name)
    return wrong


def main(words):
    if words[:1] == ["--compare"]:
        sys.exit("not the same everywhere" if compare(words[1:]) else 0)
    mosaic, folder = pathlib.Path(words[0]).resolve(), pathlib.Path(words[1]).resolve()
    folder.mkdir(parents=True, exist_ok=True)
    chosen, wrong = words[2:], []
    with tempfile.TemporaryDirectory(ignore_cleanup_errors=True) as work:
        # The path without links, as the command says it.
        work = pathlib.Path(work).resolve()
        for part in [commands, in_terminal, in_window]:
            if chosen and part.__name__ not in chosen:
                continue
            print(f"--- {part.__name__}", flush=True)
            try:
                part(str(mosaic), folder, work)
            except Failed as why:
                print(f"FAILED {why}", flush=True)
                wrong.append(part.__name__)
    sys.exit(f"failed: {', '.join(wrong)}" if wrong else 0)


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    main(sys.argv[1:])
