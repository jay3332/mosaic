#!/usr/bin/env python3
"""Gives every example in the skills to `mosaic check` and `mosaic fmt --check`: the fenced blocks marked `mosaic`, and the programs, `.mos`.

    python3 skills/check.py                  all skills
    python3 skills/check.py a.md b.mos …     only these files
    python3 skills/check.py --mosaic PATH    with this command, instead of building the one of the repository

A block is a whole program, or, when it has what only stands in a component, the inside of one. Warnings count like errors,
because agents copy what they see here. What is wrong only because the checker isn't finished stands in `KNOWN`.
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
from textwrap import indent

SKILLS = Path(__file__).resolve().parent
ROOT = SKILLS.parent

# The file, the code, a part of the line that it is about, and why the example is right. One that doesn't come up any more is a mistake,
# so that this list gets shorter.
KNOWN = []

# The lines that the inside of a component gets before it.
IMPORTS = re.compile(r"\A(import std\.\w+(\.\{[^}]*\})?\n)+\n")

BEFORE = "component Example {\n"
# A component needs something to show, and a block about its other members has nothing.
AFTER = {False: "}\n", True: '  Text("")\n}\n'}


class Block:
    """An example: its file, the number of the line after the fence, and its lines."""

    def __init__(self, path, first, lines):
        self.path, self.first, self.lines = path, first, lines


def blocks(path):
    """The examples of a file. The fence may be indented, as in a list."""
    if path.suffix == ".mos":
        yield Block(path, 1, path.read_text(encoding="utf-8").splitlines())
        return
    fence, block = None, None
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        found = re.match(r"( *)(```+)\s*(\S*)\s*$", line)
        if fence is None and found:
            fence = found[2]
            depth = len(found[1])
            block = Block(path, number + 1, []) if found[3] == "mosaic" else None
        elif fence is not None and found and found[2] == fence and not found[3]:
            if block:
                yield block
            fence = None
        elif block and fence is not None:
            block.lines.append(line[depth:] if not line[:depth].strip() else line)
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


def check(mosaic, block):
    """The problems of an example, with their lines in it."""

    def with_imports(file):
        """Gives the inside of a component the imports from the library that it can't have itself. Says how many lines these are."""
        text = file.read_text(encoding="utf-8")
        subprocess.run([mosaic, "fix", file], capture_output=True)
        fixed = file.read_text(encoding="utf-8")
        if IMPORTS.sub("", fixed, count=1) != text:
            file.write_text(text, encoding="utf-8")
        return file.read_text(encoding="utf-8").count("\n") - text.count("\n")

    def ask(before, after):
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder, "example.mos")
            lines = "\n".join(block.lines) + "\n"
            file.write_text(before + (indent(lines, "  ") if before else lines) + after, encoding="utf-8")
            first = before.count("\n") + (with_imports(file) if before else 0)
            problems = []
            for command in (["check", "--limit", "all"], ["fmt", "--check"]):
                answer = subprocess.run([mosaic, *command, "--json", file], capture_output=True, encoding="utf-8")
                try:
                    problems += json.loads(answer.stdout)["diagnostics"]
                except (ValueError, KeyError):
                    sys.exit(f"{shown(block.path)}:{block.first}: no answer\n{answer.stdout}{answer.stderr}")
        for problem in problems:
            problem["line"] -= first
        return problems

    def has(problems, code):
        return any(problem["code"] == code for problem in problems)

    whole = ask("", "")
    if not has(whole, "syntax.misplaced"):
        return whole
    inside = ask(BEFORE, AFTER[False])
    if has(inside, "component.root"):
        inside = ask(BEFORE, AFTER[True])
    # Something can also be in the wrong place in a whole program.
    return min(inside, whole, key=len)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("files", nargs="*", type=Path, help="only these, instead of all skills")
    parser.add_argument("--mosaic", metavar="PATH", help="the command to check with")
    arguments = parser.parse_args()
    files = [path.resolve() for path in arguments.files] or sorted([*SKILLS.rglob("*.md"), *SKILLS.rglob("*.mos")])
    mosaic = shutil.which(arguments.mosaic or built()) or sys.exit("check.py: there is no such command")

    examples = [block for path in files for block in blocks(path)]
    with ThreadPoolExecutor(os.cpu_count()) as pool:
        answers = list(pool.map(lambda block: check(mosaic, block), examples))
    wrong, seen = 0, set()
    for block, problems in zip(examples, answers):
        for problem in problems:
            at = min(max(problem["line"], 1), len(block.lines))
            line = block.lines[at - 1]
            known = [
                number
                for number, (path, code, part, _) in enumerate(KNOWN)
                if SKILLS / path == block.path and code == problem["code"] and part in line
            ]
            if known:
                seen.update(known)
                continue
            wrong += 1
            print(f"{shown(block.path)}:{block.first + at - 1}: {problem['severity']}[{problem['code']}]: {problem['message']}")
            print(f"    {line.strip()}")
    for number, (path, code, part, reason) in enumerate(KNOWN):
        if number in seen:
            print(f"known: skills/{path}: {code} at `{part}`: {reason}")
        elif SKILLS / path in files:
            wrong += 1
            print(f"skills/{path}: {code} at `{part}` doesn't come up any more. Take it out of `KNOWN` in skills/check.py")
    print(f"{len(examples)} examples in {len({block.path for block in examples})} files, {wrong or 'no'} problems")
    sys.exit(wrong > 0)


if __name__ == "__main__":
    main()
