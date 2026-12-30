#!/usr/bin/env python3
"""Takes new files for the server from the job that visits repositories, if they only add something to those that are there.

    python3 publish.py made.tar files

`files` is the folder with those that are there, and gets the new ones. The job that has made the archive has read what strangers write, so
here nothing of it is trusted, and nothing of it runs. At the end is a line that says what is new.
"""

import hashlib
import json
import re
import sys
import tarfile
import tomllib
import zlib
from pathlib import Path

PACKAGES = Path(__file__).resolve().parent / "packages"
# The same as in check.py, which `python3 -I` doesn't find.
LICENSE = re.compile(r"(?! )[A-Za-z0-9 .+()-]{1,60}(?<! )")
VERSION = r"(?:0|[1-9]\d{0,8})(?:\.(?:0|[1-9]\d{0,8})){2}"
PATH = re.compile(rf"state\.json|list\.json|[a-z][a-z0-9_]*/(?:versions\.json|{VERSION}\.tar\.gz)", re.ASCII)
HASH = re.compile(r"sha256:[0-9a-f]{64}")
# What a line about a version has. `mosaic` doesn't read a file with a line that has something else.
FORMS = {
    "version": re.compile(VERSION, re.ASCII),
    "hash": HASH,
    "archive": HASH,
    "tag": re.compile(r"v?\d{1,9}(?:\.\d{1,9}){0,2}", re.ASCII),
    "commit": re.compile(r"[0-9a-f]{40}|[0-9a-f]{64}"),
    "day": re.compile(r"\d{4}-\d\d-\d\d", re.ASCII),
}
FIELDS = {*FORMS, "size", "dependencies"}
# The limits of a version, as in Mosaic.
MOST_FILES = 20_000
MOST_IN_FILES = 256 << 20
LONGEST_PATH = 160
# With the heads of its files.
MOST_BYTES = MOST_IN_FILES + (MOST_FILES * 4 + 2) * 512
MOST_TOGETHER = 4 << 30


class Wrong(Exception):
    """Why nothing is taken, in a sentence without a point."""


def need(condition, why):
    if not condition:
        raise Wrong(why)


def read_made(place):
    """The new files, by their paths."""
    made, together = {}, 0
    with tarfile.open(place, "r:") as archive:
        for entry in archive:
            need(entry.isreg() and PATH.fullmatch(entry.name), f"{entry.name!r} doesn't belong there")
            need(entry.name not in made, f"{entry.name} is there twice")
            together += entry.size
            need(entry.size <= MOST_BYTES and together <= MOST_TOGETHER, f"{entry.name} is too large")
            made[entry.name] = archive.extractfile(entry).read()
    return made


def once(pairs):
    fields = dict(pairs)
    need(len(fields) == len(pairs), "a field is there twice")
    return fields


def parse(content):
    return json.loads(content, object_pairs_hook=once)


def by_name(items, key="name"):
    found = {item[key]: item for item in items}
    need(len(found) == len(items), "something is there twice")
    return found


def digest(content):
    return "sha256:" + hashlib.sha256(content).hexdigest()


def number(version):
    """Of `2.1.0`, and also of `v2.1` and `2`, as Mosaic reads them."""
    parts = [int(part) for part in version.removeprefix("v").split(".")]
    return tuple(parts + [0] * (3 - len(parts)))


def is_path(path):
    """Whether a file of a version can have this path: it stays in its folder, on every system, and isn't hidden."""
    parts = path.split("/")
    is_plain = path.isprintable() and not re.search(r'[\\:*?"<>|]', path) and len(path.encode()) <= LONGEST_PATH
    return is_plain and not any(part == "" or part.startswith(".") or part.endswith((" ", ".")) for part in parts)


def read_archive(packed):
    """The files in the archive of a version, by their paths. Only an archive as Mosaic makes it is read."""
    unpacker = zlib.decompressobj(zlib.MAX_WBITS | 16)
    tar = unpacker.decompress(packed, MOST_BYTES + 1)
    need(len(tar) <= MOST_BYTES, "it is too large")
    need(unpacker.eof and not unpacker.unused_data, "it is damaged")
    files, together, long, at = {}, 0, None, 0
    while (head := tar[at : at + 512]).strip(b"\0"):
        need(len(head) == 512 and not head[345:].strip(b"\0"), "it is damaged")
        total = sum(head) - sum(head[148:156]) + 8 * 32
        need(int(head[148:156].strip(b"\0 "), 8) == total, "it is damaged")
        size, kind = int(head[124:136].strip(b"\0 "), 8), head[156:157]
        content = tar[at + 512 : at + 512 + size]
        need(size >= 0 and len(content) == size, "it is damaged")
        at += 512 + (size + 511) // 512 * 512
        if kind == b"L" and long is None and size <= LONGEST_PATH + 1:
            long = content
            continue
        need(kind == b"0", "it has something that isn't a file")
        path = (long or head[:100]).split(b"\0")[0].decode()
        long, together = None, together + size
        need(is_path(path), f"the path {path!r} can't be used")
        need(not files or path.encode() > last.encode(), "its files aren't in the order of their paths")
        files[path], last = content, path
        need(len(files) <= MOST_FILES and together <= MOST_IN_FILES, "it has too much")
    need(long is None and not tar[at:].strip(b"\0") and len(tar) >= at + 512, "it is damaged")
    folded = {path.casefold() for path in files}
    need(len(folded) == len(files), "two of its files are one on some systems")
    return files


def look_into(name, version, release, packed):
    """Compares an archive with what the line about it says, and with the package that it should be."""
    files = read_archive(packed)
    lines = "".join(f"{hashlib.sha256(content).hexdigest()}  {path}\n" for path, content in files.items())
    need(digest(lines.encode()) == release["hash"], "its files have another hash")
    need("mosaic.toml" in files, "it has no mosaic.toml")
    package = tomllib.loads(files["mosaic.toml"].decode())
    need(package["name"] == name, "it is another package")
    need(number(package["version"]) == number(version), "its mosaic.toml has another version")


def proposed(name):
    """What the list says about a package. Nothing if it isn't there any more, or can't be read."""
    try:
        entry = tomllib.loads((PACKAGES / f"{name}.toml").read_text(encoding="utf-8"))
        withdrawn = {number(version): why.strip() for version, why in entry.get("withdrawn", {}).items()}
        return {
            "about": entry["about"].strip(), "git": entry["git"], "words": entry.get("words", []),
            "license": license_of(name), "withdrawn": withdrawn,
        }
    except (OSError, ValueError, KeyError, AttributeError, TypeError):
        return {"withdrawn": {}}


def license_of(name):
    """What the file beside it says. Nothing if there is none, or if `mosaic` refuses it."""
    try:
        text = (PACKAGES / f"{name}.license").read_text(encoding="utf-8").strip()
    except (OSError, ValueError):
        return None
    return text if LICENSE.fullmatch(text) else None


def new_versions(name, names, made, old, new):
    """Compares the `versions.json` of a package with the one from before, and gives its new versions. `names`: all packages in the list."""
    entry = proposed(name)
    before, after = by_name(old["versions"], "version"), by_name(new["versions"], "version")
    need(new["name"] == name and new["format"] == 1, f"{name}/versions.json is about something else")
    for version, release in before.items():
        need(version in after, f"{name} {version} is gone")
        now = dict(after[version])
        now.pop("withdrawn", None)
        need(now == {key: value for key, value in release.items() if key != "withdrawn"}, f"{name} {version} has changed")
    for version, release in after.items():
        known = (before.get(version, {}).get("withdrawn"), entry["withdrawn"].get(number(version)))
        is_known = "withdrawn" not in release or release["withdrawn"] is not None and release["withdrawn"] in known
        need(is_known, f"nobody has said why {name} {version} is withdrawn")
    added = [version for version in after if version not in before]
    for version in added:
        release = after[version]
        need(release.keys() - {"withdrawn"} == FIELDS, f"the line about {name} {version} has other fields")
        for field, form in FORMS.items():
            need(form.fullmatch(release[field]), f"`{field}` of {name} {version} is wrong")
        need(number(release["tag"]) == number(version), f"{name} {version} has the tag of another version")
        for other in release["dependencies"]:
            need(other.keys() == {"name", "version"} and FORMS["version"].fullmatch(other["version"]) and other["name"] in names,
                 f"{name} {version} needs something that isn't in the list")
        path = f"{name}/{version}.tar.gz"
        content = made.get(path)
        need(content is not None, f"{path} is missing")
        need(len(content) == release["size"] and digest(content) == release["archive"], f"{path} is another file")
        try:
            look_into(name, version, release, content)
        except (Wrong, KeyError, TypeError, ValueError, AttributeError, zlib.error) as why:
            raise Wrong(f"{path} can't be used: {why}") from None
    order = [number(version) for version in after]
    need(order == sorted(order, reverse=True), f"the versions of {name} aren't in their order")
    if added:
        need(new["git"] == entry.get("git"), f"{name} comes from another repository than the list says")
    if new["git"] != old["git"] and before:
        last = max(number(version)[0] for version in before)
        need(added and min(number(version)[0] for version in added) > last, f"{name} was given to somebody else")
    return added


def take(made, files):
    """Looks at everything, and then writes it. Gives what is new."""

    def old(path, otherwise):
        place = files / path
        return parse(place.read_bytes()) if place.is_file() else otherwise

    def there(path):
        content = made.get(path)
        return content if content is not None else (files / path).read_bytes()

    need("state.json" in made, "there is no new state.json")
    before = old("state.json", {"number": 0, "packages": []})
    state = parse(made["state.json"])
    need(state["format"] == 1 and state["number"] == before["number"] + 1, "it isn't the next state")
    need(digest(there("list.json")) == state["list"], "list.json isn't the one in state.json")
    hashes, old_hashes = by_name(state["packages"]), by_name(before["packages"])
    items = by_name(parse(there("list.json"))["packages"])
    old_items = by_name(old("list.json", {"packages": []})["packages"])
    need(hashes.keys() == items.keys(), "state.json and list.json have other packages")
    need(old_hashes.keys() <= hashes.keys(), "a package is gone")
    looks = {name.replace("_", "").replace("0", "o").replace("1", "l") for name in items}
    need(len(looks) == len(items), "two packages have names that look alike")

    used, told = {"state.json", "list.json"}, []
    for name, item in items.items():
        path = f"{name}/versions.json"
        need(PATH.fullmatch(path), f"{name!r} isn't a name")
        content = there(path)
        need(digest(content) == hashes[name]["versions"], f"{path} isn't the one in state.json")
        releases = parse(content)
        need(releases.keys() == {"format", "name", "git", "since", "versions"}, f"{path} has other fields")
        added = new_versions(name, items.keys(), made, old(path, {"versions": [], "git": None}), releases)
        used |= {path} | {f"{name}/{version}.tar.gz" for version in added}
        told += [f"{name} {version}" for version in sorted(added, key=number)]
        need(item["git"] == releases["git"], f"list.json has another repository for {name}")
        offered = [one["version"] for one in releases["versions"] if "withdrawn" not in one]
        need(item.get("version") == max(offered, key=number, default=None), f"list.json has another version of {name}")
        said = [tuple(one.get(key) for key in ("about", "words", "license")) for one in (item, old_items.get(name, {}), proposed(name))]
        need(said[0] in said[1:], f"list.json says something else about {name}")
    need(made.keys() <= used, f"nobody has asked for {', '.join(sorted(made.keys() - used))}")
    for path in made:
        need(path.endswith(".json") or not (files / path).exists(), f"{path} is there already")

    for path, content in made.items():
        place = files / path
        place.parent.mkdir(exist_ok=True)
        place.write_bytes(content)
    more = f" and {len(told) - 20} more" if len(told) > 20 else ""
    return f"State {state['number']}: {', '.join(told[:20]) or 'no new version'}{more}"


def main(made, files):
    try:
        print(take(read_made(made), Path(files)))
    except Wrong as why:
        sys.exit(f"nothing is taken: {why}")
    except (KeyError, TypeError, ValueError, AttributeError, OSError, RecursionError, tarfile.TarError) as error:
        sys.exit(f"nothing is taken: {type(error).__name__}: {error}")


if __name__ == "__main__":
    main(*sys.argv[1:])
