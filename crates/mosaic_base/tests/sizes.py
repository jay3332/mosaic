"""Compares what two states have built: files, sections and symbols."""
import collections
import re
import subprocess
import sys
from pathlib import Path

W = Path(sys.argv[1])


def run(*command):
    return subprocess.run(command, capture_output=True, text=True).stdout


def symbols(path):
    all_ = collections.Counter()
    for line in run("nm", "-S", "-C", "--defined-only", str(path)).splitlines():
        m = re.match(r"[0-9a-f]+ ([0-9a-f]+) \w (.*)$", line)
        if m:
            all_[re.sub(r"::h[0-9a-f]{16}|\.llvm\.\d+", "", m[2])] += int(m[1], 16)
    return all_


def sections(path):
    out = {}
    for line in run("size", "-A", "-d", str(path)).splitlines():
        parts = line.split()
        if len(parts) == 3 and parts[1].isdigit():
            out[parts[0]] = int(parts[1])
    return out


for target in ("terminal", "linux"):
    for level in ("size", "balanced"):
        for example in ("hello", "dashboard"):
            name = f"{example}-{target}-{level}"
            files = []
            for side in ("before", "after"):
                folder = W / f"out-{side}" / name
                programs = [p for p in folder.rglob("*") if p.is_file() and p.read_bytes()[:4] == b"\x7fELF" and p.suffix != ".AppImage"]
                files.append(programs[0].stat().st_size if programs else 0)
            print(f"== {name}: {files[0]} -> {files[1]} bytes, {files[1] - files[0]:+d}")
            old, new = (W / f"{side}-{name}" for side in ("before", "after"))
            if not (old.exists() and new.exists()):
                print("   no symbols"); continue
            a, b = sections(old), sections(new)
            print("   " + ", ".join(f"{s} {b.get(s, 0) - a.get(s, 0):+d}" for s in sorted(a | b) if a.get(s, 0) != b.get(s, 0) and s not in (".symtab", ".strtab")))
            a, b = symbols(old), symbols(new)
            rows = sorted(((b[n] - a[n], n) for n in a.keys() | b.keys() if a[n] != b[n]), key=lambda r: -abs(r[0]))
            print(f"   {len(rows)} symbols differ, {sum(r[0] for r in rows):+d} bytes")
            if example == "hello":
                for by, n in rows[:45]:
                    print(f"   {by:+6d} {n[:150]}")
