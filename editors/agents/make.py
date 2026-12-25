#!/usr/bin/env python3
"""Brings the plugin in this folder up to date: copies the skills from `skills/`, and writes the version of Mosaic into its descriptions.

    python3 editors/agents/make.py            after a change in `skills/` or of the version
    python3 editors/agents/make.py --check    only says what is old, and ends with 1 then

The copies are there because programs for agents only take the folder of a plugin, and nothing that lies beside it or that a link leads to.
A test in `mosaic_mcp` says when they are old.
"""

import re
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
WITH_VERSION = [
    ".codex-plugin/plugin.json",
    ".plugin/plugin.json",
    "../vscode/agents/mosaic/.cursor-plugin/plugin.json",
    "../../gemini-extension.json",
]


def skills():
    """The files of all skills, by their path in `skills/`."""
    found = {}
    for guide in sorted((ROOT / "skills").glob("*/SKILL.md")):
        for file in sorted(guide.parent.rglob("*")):
            name = file.relative_to(ROOT / "skills")
            if file.is_file() and not any(part.startswith(".") for part in name.parts):
                found[name] = file.read_bytes()
    return found


def main():
    check = sys.argv[1:] == ["--check"]
    if sys.argv[1:] and not check:
        sys.exit(__doc__)
    old = []

    wanted, copies = skills(), HERE / "skills"
    there = {file.relative_to(copies): file.read_bytes() for file in copies.rglob("*") if file.is_file()}
    old += [f"skills/{name}" for name in sorted(wanted.keys() | there.keys()) if wanted.get(name) != there.get(name)]
    if old and not check:
        shutil.rmtree(copies, ignore_errors=True)
        for name, text in wanted.items():
            (copies / name).parent.mkdir(parents=True, exist_ok=True)
            (copies / name).write_bytes(text)

    version = re.search(r'^version = "(.+)"$', (ROOT / "Cargo.toml").read_text(), re.M)[1]
    for name in WITH_VERSION:
        file = HERE / name
        text = file.read_text()
        new = re.sub(r'"version": "[^"]*"', f'"version": "{version}"', text)
        if new != text:
            old.append(name)
            if not check:
                file.write_text(new)

    for name in old:
        print("old" if check else "wrote", name)
    if check and old:
        sys.exit("Run `python3 editors/agents/make.py`.")


main()
