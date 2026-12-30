#!/usr/bin/env python3
"""Checks the files in packages/, by the rules that `mosaic search` has and those in the README.

    python3 check.py                         all files, without a network
    python3 check.py packages/charts.toml …  all files, and the repositories of these
"""

import os
import re
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

PACKAGES = Path(__file__).resolve().parent / "packages"
KEYS = {"about", "git", "words", "withdrawn"}
NAME = re.compile(r"[a-z][a-z0-9_]*")
ADDRESS = re.compile(r"https://[A-Za-z0-9][A-Za-z0-9.-]*(:[0-9]+)?(/[A-Za-z0-9._~-]+)+/?")
# A short name of SPDX, such as `MIT` or `MIT OR Apache-2.0`.
LICENSE = re.compile(r"(?! )[A-Za-z0-9 .+()-]{1,60}(?<! )")
# Names of devices on Windows, which can't be folders there.
DEVICE = re.compile(r"con|prn|aux|nul|com[1-9]|lpt[1-9]")
# `v2.1.0`, and also `2.1` and `v2`, as Mosaic reads them.
VERSION = re.compile(r"v?(\d{1,9})(?:\.(\d{1,9}))?(?:\.(\d{1,9}))?")
MOST_BYTES = 16 * 1024
LONGEST_ABOUT = 200
SECONDS = 120


class Wrong(Exception):
    """What is wrong with a package, in a sentence without a point."""


def read(place):
    """The entry in a file."""
    if not NAME.fullmatch(place.stem):
        raise Wrong("a name has lower-case letters, digits and `_`, and starts with a letter")
    if DEVICE.fullmatch(place.stem):
        raise Wrong("the name is the one of a device on Windows")
    if place.is_symlink() or not place.is_file() or place.stat().st_size > MOST_BYTES:
        raise Wrong(f"it isn't a file of at most {MOST_BYTES // 1024} kB")
    try:
        entry = tomllib.loads(place.read_text(encoding="utf-8"))
    except (tomllib.TOMLDecodeError, UnicodeDecodeError) as error:
        raise Wrong(f"it can't be read: {error}") from None
    for key in entry:
        if key not in KEYS:
            raise Wrong(f"`{key}` has no meaning here")
    for key in ("about", "git"):
        if not isinstance(entry.get(key), str):
            raise Wrong(f"`{key}` is missing, or isn't a text")
    about = entry["about"].strip()
    if not 1 <= len(about) <= LONGEST_ABOUT:
        raise Wrong(f"`about` has 1 to {LONGEST_ABOUT} letters")
    if not about.isprintable():
        raise Wrong("`about` is a single line of letters that can be seen")
    if not ADDRESS.fullmatch(entry["git"]):
        raise Wrong("`git` isn't an address such as `https://github.com/ana/charts`")
    words = entry.get("words", [])
    if not isinstance(words, list) or not all(isinstance(word, str) for word in words):
        raise Wrong("`words` is a list of texts")
    withdrawn = entry.get("withdrawn", {})
    if not isinstance(withdrawn, dict) or not all(
        VERSION.fullmatch(version) and isinstance(why, str) and 1 <= len(why.strip()) <= LONGEST_ABOUT and why.isprintable()
        for version, why in withdrawn.items()
    ):
        raise Wrong('`withdrawn` has a reason for each version: `"2.0.1" = "loses data"`')
    return entry


def read_license(place):
    """The license of a package, which stands beside it. Older versions of `mosaic` refuse a key that they don't know, and skip this file."""
    if not place.with_suffix(".toml").exists():
        raise Wrong(f"there is no `{place.stem}.toml` that it belongs to")
    if place.is_symlink() or not place.is_file() or place.stat().st_size > MOST_BYTES or not LICENSE.fullmatch(text := place.read_text(encoding="utf-8", errors="replace").strip()):
        raise Wrong("it has a short name such as `MIT` or `MIT OR Apache-2.0`, and nothing else")
    return text


def looks(name):
    """What names have in common that people take for one another."""
    return name.replace("_", "").replace("0", "o").replace("1", "l")


def same(address):
    """What two addresses of one repository have in common."""
    return address.lower().rstrip("/").removesuffix(".git")


def git(*arguments):
    """What Git answers. It asks nobody for a password, and only goes to addresses with `https`."""
    settings = {"GIT_TERMINAL_PROMPT": "0", "GIT_ALLOW_PROTOCOL": "https"}
    try:
        done = subprocess.run(
            ["git", *arguments],
            env=os.environ | settings,
            stdin=subprocess.DEVNULL,
            capture_output=True,
            timeout=SECONDS,
            check=True,
        )
    except subprocess.TimeoutExpired:
        raise Wrong(f"its repository didn't answer within {SECONDS} seconds") from None
    except subprocess.CalledProcessError as error:
        lines = error.stderr.decode(errors="replace").strip().splitlines()
        raise Wrong(f"Git says: {lines[0] if lines else 'nothing'}") from None
    return done.stdout.decode(errors="replace")


def visit(name, address):
    """Whether the newest version of the package can be used under this name."""
    versions = {}
    for line in git("ls-remote", "--tags", "--refs", "--", address).splitlines():
        tag = line.partition("\trefs/tags/")[2]
        if found := VERSION.fullmatch(tag):
            versions[tuple(int(part or 0) for part in found.groups())] = tag
    if not versions:
        raise Wrong("its repository has no tag with a version, such as `v1.0.0`")
    tag = versions[max(versions)]
    with tempfile.TemporaryDirectory() as folder:
        # Nothing of it is written as files.
        git("clone", "--quiet", "--bare", "--depth=1", f"--branch={tag}", "--", address, folder)
        try:
            text = git(f"--git-dir={folder}", "show", "HEAD:mosaic.toml")
        except Wrong:
            raise Wrong(f"there is no `mosaic.toml` at the top of `{tag}`") from None
    try:
        package = tomllib.loads(text)
    except tomllib.TOMLDecodeError as error:
        raise Wrong(f"the `mosaic.toml` of `{tag}` can't be read: {error}") from None
    if package.get("name") != name:
        raise Wrong(f"the package is called `{package.get('name')}` in the `mosaic.toml` of `{tag}`")
    version = VERSION.fullmatch(str(package.get("version")))
    if not version or tuple(int(part or 0) for part in version.groups()) != max(versions):
        raise Wrong(f"the `mosaic.toml` of `{tag}` has the version `{package.get('version')}`. Repair it, and give it the next tag")


def main(wanted):
    wanted = {Path(place).resolve() for place in wanted}
    mistakes, count, addresses, names = 0, 0, {}, {}
    for place in sorted(PACKAGES.iterdir()):
        if place.name == ".gitkeep":
            continue
        count += 1
        try:
            if place.suffix == ".license":
                read_license(place)
                continue
            if place.suffix != ".toml":
                raise Wrong("only files such as `charts.toml` and `charts.license` belong here")
            address = read(place)["git"]
            if addresses.setdefault(same(address), place.name) != place.name:
                raise Wrong(f"`{addresses[same(address)]}` has the same address")
            if names.setdefault(looks(place.stem), place.name) != place.name:
                raise Wrong(f"people take its name for the one of `{names[looks(place.stem)]}`")
            if place in wanted:
                visit(place.stem, address)
        except Wrong as why:
            mistakes += 1
            print(f"packages/{place.name}: {why}")
    for place in sorted(wanted):
        if place.parent != PACKAGES or not place.exists():
            mistakes += 1
            print(f"{place.name}: there is no such file in packages/")
    print(f"{count} files, {mistakes} mistakes")
    return 1 if mistakes else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
