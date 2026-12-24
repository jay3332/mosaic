"""Prints small copies of pictures as text, and the ends of logs, so that they are in the log of a machine far away. Makes PNGs of the simple formats
that tests write.

    python3 tools/show.py folder            # on that machine; needs Pillow
    python3 tools/show.py --read log folder  # here: puts the pictures of a log into a folder
"""

import base64
import io
import json
import pathlib
import re
import sys

MARK = "=== picture"
WIDTH = 120
LINES = 60


def crash(path):
    """What macOS writes about a program that crashed: a line, and then everything as JSON."""
    try:
        about = json.loads(path.read_text(errors="replace").split("\n", 1)[1])
        print(f"=== {path.name}: {about['procName']}, {about['exception']}, {about.get('asi')}")
        thread = about["threads"][about["faultingThread"]]
        for frame in thread["frames"][:40]:
            image = about["usedImages"][frame["imageIndex"]].get("name")
            print("   ", image, frame.get("symbol"), frame.get("sourceFile", ""), frame.get("sourceLine", ""))
    except (KeyError, IndexError, ValueError) as error:
        print(f"{path}: {error!r}")


def show(folder):
    from PIL import Image

    for path in sorted(pathlib.Path(folder).iterdir()):
        if path.suffix == ".log":
            lines = path.read_text(errors="replace").splitlines()
            print(f"=== {path.name}, {len(lines)} lines", *lines[-LINES:], sep="\n")
        if path.suffix == ".ips":
            crash(path)
        if path.suffix not in (".png", ".ppm", ".bmp") or not path.stat().st_size:
            continue
        try:
            image = Image.open(path).convert("RGB")
        except Exception as error:
            print(f"{path}: {error}")
            continue
        if path.suffix != ".png":
            image.save(path.with_suffix(".png"))
            path.unlink()
        size = image.size
        image.thumbnail((1000, 1000), Image.LANCZOS)
        out = io.BytesIO()
        image.save(out, "JPEG", quality=80)
        name = path.with_suffix(".jpg").relative_to(folder).as_posix()
        text = base64.b64encode(out.getvalue()).decode()
        print(f"{MARK} {name} {size[0]}x{size[1]}")
        for i in range(0, len(text), WIDTH):
            print(text[i : i + WIDTH])
        print(f"{MARK} end")


def read(log, folder):
    name, lines = None, []
    for line in pathlib.Path(log).read_text(errors="replace").splitlines():
        # The machine puts the time in front of each line.
        line = re.sub(r"^\S+Z ", "", line)
        if line.startswith(f"{MARK} end"):
            path = pathlib.Path(folder) / re.sub(r"[^\w.-]", "_", name)
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(base64.b64decode("".join(lines)))
            print(path)
            name = None
        elif line.startswith(MARK):
            name, lines = line.split()[2], []
        elif name:
            lines.append(line.strip())


if sys.argv[1] == "--read":
    read(*sys.argv[2:4])
else:
    show(sys.argv[1])
