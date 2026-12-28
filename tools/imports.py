#!/usr/bin/env python3
"""Writes the imports from the standard library that programs need with the small prelude.

    python3 tools/imports.py PATH …               packages, folders and files
    python3 tools/imports.py --last-line PATH …   puts the imports on the last lines, so that no other line moves
    python3 tools/imports.py --mosaic PATH …      with this command, instead of the one of `cargo build`
    python3 tools/imports.py --list PATH …        only says which programs still have mistakes in names and themes
    python3 tools/imports.py --comments PATH …    changes the examples in the comments of files in Mosaic, and nothing else in them

It asks `mosaic check` with MOSAIC_PRELUDE=small, and makes only those changes that are certain and about the library: an import that begins with
`std`, `: Base` behind the name of a theme, and names that have moved. It asks again until there is none left. Mistakes on purpose stay.

It reads files that end with `.mos`, blocks of `mosaic` in Markdown and Typst, programs in strings of Rust, and the cases of tests in `.txt`, which begin with
`## name`. A program in a string that is only a part of one is left alone, and so is one with `{{`, which `format!` still changes.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SMALL = {**os.environ, "MOSAIC_PRELUDE": "small"}
# What the titles of the fixes begin with that are about the library.
WANTED = re.compile(r"import .*`std\.|import it from `std\.|import `Document`|use `Document`|write `theme \w+: Base`|write `\w+\.\w+`")
IMPORT = re.compile(r"(\s*)import (std\.\w+)(?:\.\{(.*)\})?(\s*)", re.S)
ITEM = re.compile(
    r"^\s*(export )?(app|component|const|context|draw|enum|explore|extend|func|gesture|import|kernel|layout|service|struct|template|test|theme"
    r"|trait|type)\b",
    re.M,
)
RUST_STRING = re.compile(r"""b?r(\#*)"(.*?)"\1|'(?:\\.|[^\\'])'|//[^\n]*|"((?:\\.|[^"\\])*)\"""", re.S)
ESCAPES = {"n": "\n", "t": "\t", "r": "\r", "0": "\0", "\\": "\\", '"': '"', "'": "'"}
FILE = re.compile(r"^(?://|#) file: (.*)\n", re.M)
FENCE = re.compile(r"^( *)```mosaic *(\S*)\n(.*?)^ *```", re.S | re.M)
COMMENT_FENCE = re.compile(r"^( *//[/!]) ```mosaic\n((?:\1(?: [^\n]*)?\n)+?)\1 ```$", re.M)
SKIPPED = {"target", "node_modules", "build", ".git"}


def pieces_of_string(raw):
    """The characters of a string of Rust, each with how it is written."""
    out, at = [], 0
    while at < len(raw):
        if raw[at] != "\\":
            out.append((raw[at], raw[at]))
            at += 1
            continue
        if raw[at + 1] == "\n":
            # The break and the spaces after it are no part of the string.
            end = at + 2
            while end < len(raw) and raw[end] in " \t\n":
                end += 1
            out.append(("", raw[at:end]))
        elif raw[at + 1] in "ux":
            end = raw.index("}", at) + 1 if raw[at + 1] == "u" else at + 4
            digits = raw[at + 3 : end - 1] if raw[at + 1] == "u" else raw[at + 2 : end]
            out.append((chr(int(digits, 16)), raw[at:end]))
        else:
            end = at + 2
            out.append((ESCAPES[raw[at + 1]], raw[at:end]))
        at = end
    return out


def escaped(char):
    return {"\n": "\\n", '"': '\\"', "\\": "\\\\"}.get(char, char)


class Text:
    """A file of a program, or a part of another file that has one: its characters, and how each is written there."""

    def __init__(self, chars, is_escaped=False, sign=None):
        # `sign` is what the lines of a comment begin with.
        self.chars, self.is_escaped, self.sign = list(chars), is_escaped, sign

    @staticmethod
    def plain(text):
        return Text((char, char) for char in text)

    @staticmethod
    def comment(text, sign):
        lines = (line.removeprefix(sign).removeprefix(" ") for line in text.splitlines(keepends=True))
        return Text(((char, char) for char in "".join(lines)), sign=sign)

    def read(self):
        return "".join(char for char, _ in self.chars)

    def files(self):
        """The files in it, each behind a line such as `// file: main.mos`, and all parts in their order."""
        # Where each character of `read` is among the characters, and the end.
        places = [i for i, (char, _) in enumerate(self.chars) if char] + [len(self.chars)]
        text = self.read()
        heads = [*FILE.finditer(text)]
        # Without files, the program begins below the quotation mark.
        first = len(text) - len(text.lstrip("\n"))
        starts = [(head[1].strip(), head.end()) for head in heads] or [("main.mos", first)]
        ends = [head.start() for head in heads[1:]] + [len(text)]
        parts, files, at = [], {}, 0
        for (name, start), end in zip(starts, ends):
            start, end = places[start], places[end]
            files[name] = Text(self.chars[start:end], self.is_escaped)
            parts += [Text(self.chars[at:start], self.is_escaped), files[name]]
            at = end
        return parts, files

    def written(self):
        text = "".join(raw for _, raw in self.chars)
        if self.sign is None:
            return text
        return "".join(f"{self.sign} {line}".rstrip() + "\n" for line in text.splitlines())

    def change(self, edits):
        """Makes changes, each with its first and last byte and the new text."""
        places, at = {}, 0
        for i, (char, _) in enumerate(self.chars):
            if char:
                places[at] = i
            at += len(char.encode())
        places[at] = len(self.chars)
        for start, end, new in sorted(edits, reverse=True):
            new = [(char, escaped(char) if self.is_escaped else char) for char in new]
            self.chars[places[start] : places[end]] = new

    def add_last_lines(self, lines):
        """Puts lines behind the last one that says something, as far to the right as the first one is."""
        text = self.read()
        first = next(line for line in text.split("\n") if line.strip())
        indent = first[: len(first) - len(first.lstrip())]
        end = len(text.rstrip().encode())
        self.change([(end, end, "".join(f"\n{indent}{line}" for line in lines))])


class Program:
    """Files that are checked together. `files` has the texts by their names."""

    def __init__(self, place, files, is_shown=False):
        self.place, self.files = place, files
        # People read it: a part of a program stays as it is, and what was formatted is formatted again.
        self.is_shown = is_shown
        self.count, self.left = 0, []

    def settle(self, options):
        """Makes changes until none is left."""
        with tempfile.TemporaryDirectory() as folder:
            is_package = len(self.files) > 1 or "main.mos" not in self.files
            what = Path(folder) if is_package else Path(folder, "main.mos")
            place = lambda name: Path(folder, "src", name) if is_package and name.endswith(".mos") else Path(folder, name)
            is_formatted = False
            for turn in range(100):
                for name, text in self.files.items():
                    place(name).parent.mkdir(parents=True, exist_ok=True)
                    place(name).write_text(text.read(), encoding="utf-8")
                if is_package and "mosaic.toml" not in self.files:
                    Path(folder, "mosaic.toml").write_text('name = "example"\nversion = "1.0.0"\n', encoding="utf-8")
                found = checked(what, options)
                if self.is_shown and turn == 0:
                    if any(one["code"].startswith("syntax.") for one in found):
                        return self
                    is_formatted = formatted(what, options, "--check")
                edits = {} if options.list else wanted(found, options)
                if not edits:
                    break
                for path, (changes, lines) in edits.items():
                    name = str(path.relative_to(Path(folder).resolve())).removeprefix("src/")
                    self.files[name].change(changes)
                    if lines:
                        self.files[name].add_last_lines(lines)
                    self.count += 1
            if is_formatted and self.count and formatted(what, options):
                for name in self.files:
                    if name.endswith(".mos"):
                        self.files[name].chars = Text.plain(place(name).read_text(encoding="utf-8")).chars
            self.left = of_names(found)
        return self


def formatted(path, options, *more):
    """Formats a program. Says whether that worked, or with `--check`, whether it was formatted before."""
    command = [options.mosaic, "fmt", *more, str(path)]
    return subprocess.run(command, capture_output=True, check=False).returncode == 0


def checked(path, options):
    """What the checker says about a package or a file."""
    command = [options.mosaic, "check", "--json", "--limit", "all", str(path)]
    done = subprocess.run(command, capture_output=True, text=True, env=SMALL, check=False)
    try:
        return json.loads(done.stdout)["diagnostics"]
    except (ValueError, KeyError):
        sys.exit(f"{' '.join(command)}\n{done.stdout}{done.stderr}")


def of_names(diagnostics):
    codes = ("name.unknown", "token.unknown", "import.unknown_module", "import.unknown_item", "template.unknown")
    return [f"{d['line']}:{d['column']} {d['message']}" for d in diagnostics if d["code"] in codes]


def wanted(diagnostics, options):
    """The changes to each file: those at their places, and the lines that go to its end."""
    imports, others = {}, {}
    for diagnostic in diagnostics:
        for fix in diagnostic.get("fixes", []):
            if not fix["certain"] or not WANTED.match(fix["title"]):
                continue
            # `json.` in front of a name, and nothing like `self.` or `T.Item`.
            if re.match(r"write `\w+\.", fix["title"]) and not all(re.fullmatch(r"(?!self\b)[a-z]\w*\.", edit["text"]) for edit in fix["edits"]):
                continue
            for edit in fix["edits"]:
                path = Path(edit["file"]).resolve()
                place = (edit["start"], edit["end"])
                found = IMPORT.fullmatch(edit["text"])
                if not found:
                    others.setdefault(path, {}).setdefault(place, set()).add(edit["text"])
                    continue
                before, module, names, after = found.groups()
                if place[0] != place[1]:
                    # It takes the place of another import.
                    others.setdefault(path, {}).setdefault(place, set()).add(edit["text"])
                    continue
                all_of = imports.setdefault(path, {}).setdefault(place, [before, after, {}])[2]
                all_of.setdefault(module, set()).update(part.strip() for part in (names or "").split(",") if part.strip())
                if not names:
                    all_of.setdefault(module + " ", set())
    changes = {}
    for path in [*imports, *others]:
        # Two names for the end of the same braces are both written, but only one change takes the place of something.
        edits = [
            (start, end, "".join(sorted(texts)) if start == end else min(texts))
            for (start, end), texts in others.get(path, {}).items()
        ]
        last = []
        for (start, end), (before, after, modules) in imports.get(path, {}).items():
            lines = [
                f"import {module.strip()}" if module.endswith(" ") or not names else f"import {module}.{{{', '.join(sorted(names))}}}"
                for module, names in sorted(modules.items())
                if names or module.endswith(" ") or module + " " not in modules
            ]
            if options.last_line:
                last += lines
            else:
                edits.append((start, end, before + "\n".join(lines) + after))
        changes[path] = (edits, last)
    return changes


def in_place(path, options):
    """A package or a file on its own, which is changed where it is."""
    count, found = 0, checked(path, options)
    # Whether a file was formatted before. Others are left as they are.
    was_formatted = {}
    for _ in range(100):
        edits = {} if options.list else wanted(found, options)
        edits = {file: change for file, change in edits.items() if file.is_relative_to(path)}
        if not edits:
            break
        for file, (changes, lines) in edits.items():
            if file not in was_formatted:
                was_formatted[file] = not options.last_line and formatted(file, options, "--check")
            text = Text.plain(file.read_text(encoding="utf-8"))
            text.change(changes)
            if lines:
                text.add_last_lines(lines)
            file.write_text(text.written(), encoding="utf-8")
            count += 1
        for file in edits:
            if was_formatted[file]:
                formatted(file, options)
        found = checked(path, options)
    return count, of_names(found)


def embedded(path, options):
    """The programs in another file, and how the file is put together from them and what is between them."""
    text = path.read_text(encoding="utf-8")
    parts, programs, at = [], [], 0

    def add(start, end, part):
        nonlocal at
        parts.extend([text[at:start], part])
        at = end

    line = lambda place: text.count("\n", 0, place) + 1
    if path.suffix == ".rs":
        for found in RUST_STRING.finditer(text):
            group = 2 if found[2] is not None else 3
            raw = found[group]
            if raw is None or "{{" in raw:
                continue
            chars = zip(raw, raw) if group == 2 else pieces_of_string(raw)
            whole = Text(chars, is_escaped=group == 3)
            if ITEM.search(whole.read()):
                between, files = whole.files()
                add(*found.span(group), between[0])
                parts.extend(between[1:])
                programs.append(Program(f"{path}:{line(found.start())}", files))
    elif path.suffix == ".mos":
        for found in COMMENT_FENCE.finditer(text):
            part = Text.comment(found[2], found[1])
            add(*found.span(2), part)
            programs.append(Program(f"{path}:{line(found.start())}", {"main.mos": part}, is_shown=True))
    elif path.suffix in (".md", ".typ"):
        package = None
        for found in FENCE.finditer(text):
            name, part = found[2], Text.plain(found[3])
            add(*found.span(3), part)
            if not name or package is None or name in package.files:
                program = Program(f"{path}:{line(found.start())}", {}, is_shown=True)
                programs.append(program)
                package = program if name else None
            (package or programs[-1]).files[name.removeprefix("src/") or "main.mos"] = part
    else:
        for found in re.finditer(r"^## [^\n]*\n(.*?)(?=^>>|^## |\Z)", text, re.S | re.M):
            files, (start, end) = {}, found.span(1)
            heads = [*FILE.finditer(text[start:end])]
            places = [(head[1].strip(), start + head.end()) for head in heads] or [("main.mos", start)]
            ends = [start + head.start() for head in heads[1:]] + [end]
            for (name, first), last in zip(places, ends):
                files[name] = part = Text.plain(text[first:last])
                add(first, last, part)
            if any(name.endswith(".mos") for name in files):
                programs.append(Program(f"{path}:{line(start)}", files))
    parts.append(text[at:])
    return parts, programs


def found_in(path):
    """The packages and files below a path."""
    if path.is_file() or (path / "mosaic.toml").is_file():
        yield path
        return
    for inner in sorted(path.iterdir()):
        if inner.name in SKIPPED or inner.name.startswith("."):
            continue
        if inner.is_dir():
            yield from found_in(inner)
        elif inner.suffix in (".mos", ".md", ".typ", ".rs") or inner.suffix == ".txt" and "## " in inner.read_text(encoding="utf-8")[:2000]:
            yield inner


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("paths", nargs="+", type=Path)
    parser.add_argument("--mosaic", type=lambda path: str(Path(path).resolve()), default=str(ROOT / "target/debug/mosaic"))
    parser.add_argument("--last-line", action="store_true")
    parser.add_argument("--list", action="store_true")
    parser.add_argument("--comments", action="store_true")
    parser.add_argument("--jobs", type=int, default=os.cpu_count(), help="how many programs are checked at the same time")
    options = parser.parse_args()
    changed, left = 0, 0
    with ThreadPoolExecutor(options.jobs) as pool:
        for path in (inner for path in options.paths for inner in found_in(path.resolve())):
            if path.is_dir() or path.suffix == ".mos" and not options.comments:
                count, open_ = in_place(path, options)
                places = [(path, open_)]
            else:
                parts, programs = embedded(path, options)
                programs = [*pool.map(lambda program: program.settle(options), programs)]
                count = sum(program.count for program in programs)
                places = [(program.place, program.left) for program in programs]
                if count:
                    path.write_text("".join(p if isinstance(p, str) else p.written() for p in parts), encoding="utf-8")
            if count:
                print(f"{path}: {count} changed")
            for place, messages in places:
                for message in messages:
                    print(f"  left in {place}: {message}")
                left += len(messages)
            changed += count
    print(f"{changed} changes, {left} mistakes in names left")


if __name__ == "__main__":
    main()
