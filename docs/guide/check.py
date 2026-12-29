#!/usr/bin/env python3
"""Checks the guide: every program in it, and every link.

    python3 docs/guide/check.py                  the whole guide
    python3 docs/guide/check.py 03-state.md …    only these chapters
    python3 docs/guide/check.py --mosaic PATH    with this command, instead of building the one of the repository
    python3 docs/guide/check.py --write FOLDER   also leaves the programs there, one folder for each
    python3 docs/guide/check.py --format         formats the programs in the chapters first

A block that begins with ```mosaic is a whole program. When the word is followed by the name of a file, as in
```mosaic src/main.mos or ```toml mosaic.toml, it is a file of a package. The files up to the next program without a name,
or to a name that was there before, belong together. `mosaic check` may find nothing in a program, not even a warning,
and `mosaic fmt` nothing to change, because people copy what they see here.

A line ![what it shows](name.png) stands for the picture of the program above it, until `mosaic render` makes it.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

GUIDE = Path(__file__).resolve().parent
ROOT = GUIDE.parent.parent
FENCE = re.compile(r"( *)(```+)\s*(\S*)\s*(\S*)\s*$")
LINK = re.compile(r"(!?)\[[^\]]*\]\(([^)\s]+)\)")


class Program:
    """A program of a chapter: its files, each with the line of the chapter that its first line is on."""

    def __init__(self, chapter, line):
        self.chapter, self.line, self.files = chapter, line, {}

    @property
    def is_package(self):
        return "" not in self.files

    def name(self):
        return f"{self.chapter.stem}-{self.line}"

    def write(self, folder):
        """Leaves it in a folder, and gives what to check."""
        for name, (_, lines) in self.files.items():
            path = Path(folder, name or "main.mos")
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        # Where a chapter shows only the sources, the package is one that says nothing special.
        if self.is_package and "mosaic.toml" not in self.files:
            Path(folder, "mosaic.toml").write_text('name = "guide"\nversion = "1.0.0"\n', encoding="utf-8")
        return Path(folder) if self.is_package else Path(folder, "main.mos")


class Chapter:
    """What a chapter has: programs, links with their lines, and the names of its headings."""

    def __init__(self, path):
        self.path, self.programs, self.links, self.headings = path, [], [], set()
        fence, lines, package = None, None, None
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            found = FENCE.match(line)
            if fence is None and found:
                fence, lines = found[2], None
                language, name = found[3], found[4]
                if language != "mosaic" and not name:
                    continue
                if not name or package is None or name in package.files:
                    program = Program(path, number)
                    self.programs.append(program)
                    package = program if name else None
                lines = []
                program.files[name] = (number + 1, lines)
            elif fence is not None and found and found[2] == fence and not found[3]:
                fence = None
            elif fence is not None:
                if lines is not None:
                    lines.append(line)
            else:
                if line.startswith("#"):
                    name = re.sub(r"[^\w\- ]", "", line.lstrip("#").strip().lower())
                    self.headings.add(name.replace(" ", "-"))
                text = re.sub(r"`[^`]*`", "", line)
                self.links += [(number, found[1] == "!", found[2]) for found in LINK.finditer(text)]
        if fence is not None:
            sys.exit(f"{shown(path)}: a block isn't closed")


def shown(path):
    try:
        return path.relative_to(ROOT).as_posix()
    except ValueError:
        return str(path)


def built():
    """The command of the repository."""
    if subprocess.run(["cargo", "build", "-q", "-p", "mosaic_cli"], cwd=ROOT).returncode:
        sys.exit("check.py: `mosaic` can't be built. Give one with `--mosaic`")
    return Path(os.environ.get("CARGO_TARGET_DIR", ROOT / "target")) / "debug/mosaic"


def check(mosaic, program, keep):
    """What is wrong with a program, as lines to print."""
    with tempfile.TemporaryDirectory() as folder:
        if keep:
            folder = keep / program.name()
        what = program.write(folder)
        wrong = []
        for command in (["check", "--limit", "all"], ["fmt", "--check"]):
            answer = subprocess.run([mosaic, *command, "--json", what], capture_output=True, encoding="utf-8")
            try:
                problems = json.loads(answer.stdout)["diagnostics"]
            except (ValueError, KeyError):
                return [f"{shown(program.chapter)}:{program.line}: `mosaic {command[0]}` gave no answer", answer.stderr]
            for problem in problems:
                file = problem["file"].replace("\\", "/")
                names = [name for name in program.files if name and file.endswith(name)]
                first, lines = program.files[names[0] if names else ""] if names or not program.is_package else (0, [""])
                at = min(max(problem["line"], 1), len(lines))
                place = f"{shown(program.chapter)}:{first + at - 1}"
                wrong.append(f"{place}: {problem['severity']}[{problem['code']}]: {problem['message']}")
                wrong.append(f"    {lines[at - 1].strip()}")
        return wrong


def format_programs(mosaic, chapter):
    """Formats the programs of a chapter, in the chapter."""
    text = chapter.path.read_text(encoding="utf-8").splitlines()
    files = [(first, lines, name) for program in chapter.programs for name, (first, lines) in program.files.items()]
    for first, lines, name in sorted(files, reverse=True):
        if name and not name.endswith(".mos"):
            continue
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder, "main.mos")
            path.write_text("\n".join(lines) + "\n", encoding="utf-8")
            subprocess.run([mosaic, "fmt", path], stdout=subprocess.DEVNULL)
            text[first - 1 : first - 1 + len(lines)] = path.read_text(encoding="utf-8").splitlines()
    chapter.path.write_text("\n".join(text) + "\n", encoding="utf-8")


def check_links(chapter, chapters):
    """Links that lead nowhere, and pictures without a program."""
    pictures = set()
    for line, is_picture, target in chapter.links:
        at = f"{shown(chapter.path)}:{line}"
        if is_picture:
            if not re.fullmatch(r"[a-z0-9-]+\.png", target) or target in pictures:
                yield f"{at}: a picture needs a name of its own, such as counter.png"
            if not any(program.line < line for program in chapter.programs):
                yield f"{at}: there is no program above this picture"
            pictures.add(target)
        elif not re.match(r"https?:", target):
            name, _, heading = target.partition("#")
            path = (chapter.path.parent / name).resolve() if name else chapter.path
            if not path.exists():
                yield f"{at}: there is no {target}"
            elif heading and path in chapters and heading not in chapters[path].headings:
                yield f"{at}: {path.name} has no heading #{heading}"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("chapters", nargs="*", type=Path, help="only these, instead of all")
    parser.add_argument("--mosaic", metavar="PATH", help="the command to check with")
    parser.add_argument("--write", metavar="FOLDER", type=Path, help="where to leave the programs")
    parser.add_argument("--format", action="store_true", help="format the programs first")
    arguments = parser.parse_args()
    mosaic = shutil.which(arguments.mosaic or built()) or sys.exit("check.py: there is no such command")
    chosen = [(path if path.exists() else GUIDE / path).resolve() for path in arguments.chapters]
    chosen = chosen or sorted(GUIDE.glob("*.md"))
    if arguments.format:
        for path in chosen:
            format_programs(mosaic, Chapter(path))
    chapters = {path: Chapter(path) for path in {*chosen, *GUIDE.glob("*.md")}}
    chosen = [chapters[path] for path in chosen]

    programs = [program for chapter in chosen for program in chapter.programs]
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        wrong = list(pool.map(lambda program: check(mosaic, program, arguments.write), programs))
    wrong += [list(check_links(chapter, chapters)) for chapter in chosen]
    for line in (line for lines in wrong for line in lines):
        print(line)
    count = sum(bool(lines) for lines in wrong)
    print(f"{len(programs)} programs in {len(chosen)} chapters, {f'{count} with problems' if count else 'no problems'}")
    sys.exit(count > 0)


if __name__ == "__main__":
    main()
