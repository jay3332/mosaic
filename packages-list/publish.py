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
from pathlib import Path

PACKAGES = Path(__file__).resolve().parent / "packages"
VERSION = r"(?:0|[1-9]\d{0,8})(?:\.(?:0|[1-9]\d{0,8})){2}"
PATH = re.compile(rf"state\.json|list\.json|[a-z][a-z0-9_]*/(?:versions\.json|{VERSION}\.tar\.gz)", re.ASCII)
MOST_BYTES = 300 << 20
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
    return tuple(int(part) for part in version.split("."))


def proposed(name):
    """What the list says about a package. Nothing if it isn't there any more, or can't be read."""
    try:
        entry = tomllib.loads((PACKAGES / f"{name}.toml").read_text(encoding="utf-8"))
        return {"about": entry["about"].strip(), "git": entry["git"], "words": entry.get("words", []),
                "withdrawn": entry.get("withdrawn", {})}
    except (OSError, ValueError, KeyError, AttributeError):
        return {"withdrawn": {}}


def new_versions(name, made, old, new):
    """Compares the `versions.json` of a package with the one from before, and gives its new versions."""
    entry = proposed(name)
    before, after = by_name(old["versions"], "version"), by_name(new["versions"], "version")
    need(new["name"] == name and new["format"] == 1, f"{name}/versions.json is about something else")
    for version, release in before.items():
        need(version in after, f"{name} {version} is gone")
        now = dict(after[version])
        reason = now.pop("withdrawn", None)
        need(now == {key: value for key, value in release.items() if key != "withdrawn"}, f"{name} {version} has changed")
        known = (None, release.get("withdrawn"), entry["withdrawn"].get(version))
        need(reason in known, f"nobody has said why {name} {version} is withdrawn")
    added = [version for version in after if version not in before]
    for version in added:
        path = f"{name}/{version}.tar.gz"
        content = made.get(path)
        need(content is not None, f"{path} is missing")
        need(len(content) == after[version]["size"] and digest(content) == after[version]["archive"], f"{path} is another file")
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

    used, told = {"state.json", "list.json"}, []
    for name, item in items.items():
        path = f"{name}/versions.json"
        need(PATH.fullmatch(path), f"{name!r} isn't a name")
        content = there(path)
        need(digest(content) == hashes[name]["versions"], f"{path} isn't the one in state.json")
        releases = parse(content)
        added = new_versions(name, made, old(path, {"versions": [], "git": None}), releases)
        used |= {path} | {f"{name}/{version}.tar.gz" for version in added}
        told += [f"{name} {version}" for version in sorted(added, key=number)]
        need(item["git"] == releases["git"], f"list.json has another repository for {name}")
        offered = [one["version"] for one in releases["versions"] if "withdrawn" not in one]
        need(item.get("version") == max(offered, key=number, default=None), f"list.json has another version of {name}")
        about = [(one.get("about"), one.get("words")) for one in (old_items.get(name, {}), proposed(name))]
        need((item["about"], item["words"]) in about, f"list.json says something else about {name}")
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
    except (KeyError, TypeError, ValueError, AttributeError, OSError, tarfile.TarError) as error:
        sys.exit(f"nothing is taken: {type(error).__name__}: {error}")


if __name__ == "__main__":
    main(*sys.argv[1:])
