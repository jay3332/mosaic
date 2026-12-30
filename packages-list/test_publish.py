#!/usr/bin/env python3
"""Tests publish.py with files that a job could make which somebody has taken over."""

import gzip
import io
import json
import sys
import tarfile
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import publish
from publish import digest

GIT = "https://github.com/ana/charts"


def tar_of(entries, form=tarfile.GNU_FORMAT):
    """An archive. Each entry has a path, a content, and perhaps another kind."""
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode="w", format=form) as archive:
        for path, content, *kind in entries:
            entry = tarfile.TarInfo(path)
            entry.size = len(content)
            if kind:
                entry.type, entry.linkname, entry.size = kind[0], "/etc/passwd", 0
            archive.addfile(entry, io.BytesIO(content))
    return out.getvalue()


def files_of(name, version, more=()):
    manifest = f'name = "{name}"\nversion = "{version}"\n'.encode()
    return sorted([("mosaic.toml", manifest), (f"src/{name}.mos", version.encode()), *more])


def write_json(value):
    return json.dumps(value).encode()


class Server:
    """What a job makes, and what is there."""

    def __init__(self, folder):
        self.folder, self.number = Path(folder), 0
        self.packages, self.made = {}, {}
        (self.folder / "packages").mkdir()
        (self.folder / "files").mkdir()
        publish.PACKAGES = self.folder / "packages"

    def propose(self, name, git=GIT, more=""):
        text = f'about = "About {name}"\ngit = "{git}"\n{more}'
        (publish.PACKAGES / f"{name}.toml").write_text(text)

    def add(self, name, version, entries=None, git=GIT, packed=None):
        """Adds a version, and gives the line about it, which can be changed before `finish`."""
        entries = files_of(name, version) if entries is None else entries
        packed = gzip.compress(tar_of(entries), mtime=0) if packed is None else packed
        lines = "".join(f"{digest(content)[7:]}  {path}\n" for path, content, *_ in entries)
        release = {
            "version": version, "hash": digest(lines.encode()), "size": len(packed), "archive": digest(packed),
            "dependencies": [], "tag": f"v{version}", "commit": "1" * 40, "day": "2026-05-15",
        }
        package = self.packages.setdefault(name, {"format": 1, "name": name, "git": git, "since": 0, "versions": []})
        package["git"] = git
        package["versions"].insert(0, release)
        self.made[f"{name}/{version}.tar.gz"] = packed
        return release

    def finish(self):
        """Writes the JSON files as they belong to the rest."""
        self.number += 1
        items = []
        for name, package in sorted(self.packages.items()):
            self.made[f"{name}/versions.json"] = write_json(package)
            item = {"name": name, "about": f"About {name}", "git": package["git"], "words": []}
            offered = [one["version"] for one in package["versions"] if "withdrawn" not in one]
            items.append(item | ({"version": offered[0]} if offered else {}))
        self.made["list.json"] = write_json({"format": 1, "packages": items})
        self.state()

    def state(self):
        hashes = [{"name": name, "versions": digest(self.made[f"{name}/versions.json"])} for name in sorted(self.packages)]
        state = {"format": 1, "number": self.number, "day": "2026-05-15", "list": digest(self.made["list.json"])}
        self.made["state.json"] = write_json(state | {"packages": hashes})

    def take(self):
        place = self.folder / "made.tar"
        place.write_bytes(tar_of(self.made.items()))
        told = publish.take(publish.read_made(place), self.folder / "files")
        self.made = {}
        return told

    def there(self):
        files = self.folder / "files"
        return {str(place.relative_to(files)): place.read_bytes() for place in files.rglob("*") if place.is_file()}


class Taking(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.server = Server(folder.name)
        self.server.propose("charts")
        self.server.add("charts", "1.0.0")
        self.server.finish()

    def refused(self, why):
        before = self.server.there()
        with self.assertRaises(publish.Wrong) as wrong:
            self.server.take()
        self.assertIn(why, str(wrong.exception))
        self.assertEqual(self.server.there(), before)

    def test_what_is_right(self):
        server = self.server
        self.assertEqual(server.take(), "State 1: charts 1.0.0")
        server.propose("charts", more='[withdrawn]\n"1.0" = "loses data"\n')
        server.packages["charts"]["versions"][0]["withdrawn"] = "loses data"
        long = "src/" + "a" * 120 + ".mos"
        server.add("charts", "1.1.0", files_of("charts", "1.1.0", [(long, b"x")]))
        server.finish()
        self.assertEqual(server.take(), "State 2: charts 1.1.0")
        self.assertEqual(len(server.there()), 5)
        # To somebody else, with the next first number.
        server.propose("charts", "https://github.com/bo/charts")
        server.add("charts", "2.0.0", git="https://github.com/bo/charts")
        server.finish()
        self.assertEqual(server.take(), "State 3: charts 2.0.0")

    def test_archives(self):
        manifest = files_of("charts", "1.0.0")[0]
        file, link, hard, folder = (tarfile.REGTYPE, tarfile.SYMTYPE, tarfile.LNKTYPE, tarfile.DIRTYPE)
        for entries, why in [
            ([("../x", b""), manifest], "the path '../x'"),
            ([("/etc/x", b""), manifest], "the path '/etc/x'"),
            ([manifest, ("src/../../x", b"")], "the path 'src/../../x'"),
            ([(".git/config", b""), manifest], "the path '.git/config'"),
            ([manifest, ("src\\x", b"")], "can't be used"),
            ([manifest, ("x\ny", b"")], "can't be used"),
            ([manifest, ("x", b"", link)], "isn't a file"),
            ([manifest, ("x", b"", hard)], "isn't a file"),
            ([manifest, ("x", b"", folder)], "isn't a file"),
            ([manifest, ("x", b"1"), ("x", b"2")], "in the order"),
            ([("X", b""), manifest, ("x", b"")], "one on some systems"),
            ([("src/charts.mos", b"")], "it has no mosaic.toml"),
            (files_of("other", "1.0.0"), "it is another package"),
            (files_of("charts", "1.0.1"), "has another version"),
        ]:
            with self.subTest(why=why, path=entries[-1][0]):
                self.server.packages.clear()
                self.server.number = 0
                self.server.add("charts", "1.0.0", entries)
                self.server.finish()
                self.refused(why)

    def test_archives_that_are_damaged(self):
        tar = tar_of(files_of("charts", "1.0.0"))
        whole = gzip.compress(tar, mtime=0)
        self.addCleanup(setattr, publish, "MOST_BYTES", publish.MOST_BYTES)
        publish.MOST_BYTES = 50_000
        turned = tar.replace(b"mosaic.toml", b"mosaic.tomm", 1)
        for packed, why in [
            (whole[:-9], "damaged"),
            (whole + b"x", "damaged"),
            (whole + whole, "damaged"),
            (b"hello", "can't be used"),
            (gzip.compress(turned), "damaged"),
            (gzip.compress(tar[:700]), "damaged"),
            (gzip.compress(bytes(100_000)), "too large"),
        ]:
            with self.subTest(why=why, size=len(packed)):
                self.server.packages.clear()
                self.server.number = 0
                self.server.add("charts", "1.0.0", packed=packed)
                self.server.finish()
                self.refused(why)

    def test_what_the_first_job_says_about_a_version(self):
        for field, value, why in [
            ("hash", digest(b"x"), "its files have another hash"),
            ("archive", digest(b"x"), "is another file"),
            ("size", 1, "is another file"),
            ("hash", "sha256:x", "`hash` of charts 1.0.0 is wrong"),
            ("commit", "main", "`commit` of charts 1.0.0 is wrong"),
            ("tag", "v1.0.1", "has the tag of another version"),
            ("tag", "v1.0.0\n", "`tag` of charts 1.0.0 is wrong"),
            ("day", "today", "`day` of charts 1.0.0 is wrong"),
            ("dependencies", [{"name": "stranger", "version": "1.0.0"}], "isn't in the list"),
            ("withdrawn", "because", "nobody has said why"),
            ("withdrawn", None, "nobody has said why"),
            ("more", 1, "has other fields"),
        ]:
            with self.subTest(field=field, value=value):
                self.server.packages.clear()
                self.server.number = 0
                self.server.add("charts", "1.0.0")[field] = value
                self.server.finish()
                self.refused(why)

    def test_what_is_there_stays(self):
        server = self.server
        server.take()
        whole = json.dumps(server.packages)

        def again(change, why):
            server.packages, server.number, server.made = json.loads(whole), 1, {}
            change()
            server.finish()
            self.refused(why)

        def other_archive():
            server.made["charts/1.0.0.tar.gz"] = b"x"

        def other_line():
            server.packages["charts"]["versions"][0]["commit"] = "2" * 40

        def less():
            server.packages["charts"]["versions"] = []

        def older():
            server.number = 0

        def other_owner(git):
            server.packages["charts"]["git"] = git
            server.add("charts", "1.1.0", git=git)

        again(other_archive, "nobody has asked for charts/1.0.0.tar.gz")
        again(other_line, "charts 1.0.0 has changed")
        again(less, "charts 1.0.0 is gone")
        again(lambda: server.packages.clear(), "a package is gone")
        again(older, "it isn't the next state")
        again(lambda: other_owner("https://github.com/eve/charts"), "another repository than the list says")
        server.propose("charts", "https://github.com/bo/charts")
        again(lambda: other_owner("https://github.com/bo/charts"), "was given to somebody else")

    def test_packages(self):
        server = self.server
        server.add("sounds", "1.0.0", git="https://github.com/eve/sounds")
        server.number = 0
        server.finish()
        self.refused("sounds comes from another repository than the list says")
        server.propose("chart5", "https://github.com/eve/chart5")
        del server.packages["sounds"], server.made["sounds/1.0.0.tar.gz"], server.made["sounds/versions.json"]
        server.propose("ch_arts", "https://github.com/eve/charts")
        server.add("ch_arts", "1.0.0", git="https://github.com/eve/charts")
        server.number = 0
        server.finish()
        self.refused("names that look alike")

    def test_other_files(self):
        server = self.server
        for path in ["../x", "/x", "index.html", "charts/x.tar.gz", "charts/1.0.tar.gz", ".git/config", "charts/../state.json"]:
            with self.subTest(path=path):
                server.made[path] = b"x"
                self.refused("doesn't belong there")
                del server.made[path]
        server.made["charts/1.0.1.tar.gz"] = b"x"
        self.refused("nobody has asked for charts/1.0.1.tar.gz")
        place = server.folder / "made.tar"
        for entries, why in [
            ([("state.json", b"", tarfile.SYMTYPE)], "doesn't belong there"),
            ([("state.json", b"1"), ("state.json", b"2")], "is there twice"),
        ]:
            place.write_bytes(tar_of(entries))
            with self.assertRaisesRegex(publish.Wrong, why):
                publish.read_made(place)

    def test_json(self):
        server = self.server
        state = server.made["state.json"]
        list_file = server.made["list.json"]
        for path, content, why in [
            ("list.json", list_file + b" ", "list.json isn't the one in state.json"),
            ("charts/versions.json", server.made["charts/versions.json"] + b" ", "isn't the one in state.json"),
            ("state.json", state.replace(b'"format": 1', b'"format": 1, "format": 1'), "a field is there twice"),
        ]:
            with self.subTest(path=path):
                kept = server.made[path]
                server.made[path] = content
                self.refused(why)
                server.made[path] = kept
        server.made["list.json"] = list_file.replace(b"About charts", b"Free money")
        server.state()
        self.refused("says something else about charts")
        server.made["list.json"] = list_file.replace(b'"words": []', b'"words": [], "license": "MIT"')
        server.state()
        self.refused("says something else about charts")
        (publish.PACKAGES / "charts.license").write_text("<b>MIT</b>")
        self.refused("says something else about charts")
        server.made["list.json"] = list_file.replace(b'"1.0.0"', b'"9.0.0"')
        server.state()
        self.refused("has another version of charts")
        server.made["list.json"] = list_file.replace(b'"words": []', b'"words": [], "license": "MIT"')
        server.state()
        (publish.PACKAGES / "charts.license").write_text("MIT\n")
        self.assertEqual(server.take(), "State 1: charts 1.0.0")


if __name__ == "__main__":
    unittest.main()
