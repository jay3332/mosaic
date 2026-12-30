#!/usr/bin/env python3
"""Finds out which crates end up in a program with which features on which systems, and collects their licenses.

    tools/notices.py            writes src/notices/crates.rs and src/notices/licenses.txt
    tools/notices.py --check    fails if they aren't up to date

Run it when a dependency was added, removed or updated. All crates must have been downloaded: `cargo fetch`.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parents[1]
ROOT = HERE.parents[1]
FOLDER = HERE / "src/notices"
# The names of the bits, as in src/notices/mod.rs.
SYSTEMS = {
    "LINUX": "x86_64-unknown-linux-gnu",
    "WINDOWS": "x86_64-pc-windows-msvc",
    "MACOS": "aarch64-apple-darwin",
    "IOS": "aarch64-apple-ios",
    "ANDROID": "aarch64-linux-android",
    "WEB": "wasm32-unknown-unknown",
}
# Features with what they need to have an effect. What a set adds to the sets inside of it belongs to it.
SETS = [
    ["runtime"],
    ["terminal"],
    ["headless"],
    ["shaping", "runtime"],
    ["picture-emoji", "runtime"],
    ["png", "runtime"],
    ["jpeg", "runtime"],
    ["webp", "runtime"],
    ["gif", "runtime"],
    ["svg", "runtime"],
    ["kernels"],
    ["space"],
    ["sound"],
    ["desktop"],
    ["desktop", "x11"],
    ["desktop", "wayland"],
    ["desktop", "gpu", "x11", "wayland"],
    ["desktop", "accessibility"],
    ["desktop", "accessibility", "x11"],
]
PREFERRED = ["MIT", "Zlib", "Unicode-3.0", "BSD-3-Clause", "BSD-2-Clause", "ISC", "0BSD", "Apache-2.0"]
MIT = (ROOT / "LICENSE").read_text().split("\n\n", 2)[2]


def cargo(*arguments):
    return subprocess.run(["cargo", *arguments], cwd=ROOT, check=True, capture_output=True, text=True).stdout


def crates_in(features, target):
    out = cargo("tree", "-p", "mosaic_rt", "--no-default-features", "--features", ",".join(features), "--target", target,
                "-e", "normal,no-proc-macro", "--prefix", "none", "--format", "{p}")
    found = {re.match(r"(\S+) v(\S+)", line).groups() for line in out.splitlines() if line}
    return {(name, version) for name, version in found if not name.startswith("mosaic_")}


def license_of(package):
    """The license that we choose, and its text."""
    expression = package["license"] or ""
    offered = re.split(r"\s+OR\s+|/", expression.replace("(", "").replace(")", ""))
    if "AND" in expression:
        sys.exit(f"{package['name']}: look at its license by hand: {expression}")
    chosen = next((name for name in PREFERRED if name in offered), None)
    if not chosen:
        sys.exit(f"{package['name']}: a license that nobody has looked at yet: {expression}")
    folder = Path(package["manifest_path"]).parent
    files = sorted(f for f in folder.iterdir() if re.match(r"(?i)(licen[sc]e|copying|unlicense)", f.name) and f.is_file())
    words = {"MIT": "permission is hereby granted, free of charge", "Zlib": "in no event will the authors be held liable", "Unicode-3.0": "unicode license v3",
             "BSD-3-Clause": "neither the name", "BSD-2-Clause": "redistribution and use", "ISC": "permission to use, copy, modify", "0BSD": "permission to use, copy, modify", "Apache-2.0": "apache license"}
    for file in files:
        text = file.read_text("utf-8", "replace").replace("\r\n", "\n").strip()
        if words[chosen] in re.sub(r"\s+", " ", text.lower()):
            return chosen, text
    if chosen == "MIT":
        # The package has no file. The license wants the names of the authors with the text.
        authors = ", ".join(re.sub(r"\s*<.*?>", "", a) for a in package["authors"]) or f"the authors of {package['name']}"
        return chosen, f"Copyright (c) {authors}\n\n{MIT.strip()}"
    sys.exit(f"{package['name']}: found no text of {chosen}")


def main():
    uses = {}
    for system, target in SYSTEMS.items():
        known = {}
        for features in sorted(SETS, key=len):
            for crate in crates_in(features, target):
                # Only what the feature adds: nothing if a smaller set has it.
                if not any(set(other) <= set(features) for other in known.get(crate, [])):
                    known.setdefault(crate, []).append(features)
        for crate, sets in known.items():
            for features in sets:
                uses.setdefault(crate, {}).setdefault(tuple(f for f in features if f != "runtime"), []).append(system)
    packages = {(p["name"], p["version"]): p for p in json.loads(cargo("metadata", "--format-version", "1"))["packages"]}
    texts, rows = [], []
    for crate in sorted(uses):
        chosen, text = license_of(packages[crate])
        if text not in texts:
            texts.append(text)
        when = ", ".join(f"({' | '.join(systems)}, &{json.dumps(list(features))})" for features, systems in sorted(uses[crate].items()))
        rows.append(f"    Crate {{\n        name: \"{crate[0]}\",\n        version: \"{crate[1]}\",\n        license: \"{chosen}\",\n        text: {texts.index(text)},\n        uses: &[{when}],\n    }},\n")
    table = "//! Made by `tools/notices.py`. Do not edit.\n\n#[allow(clippy::wildcard_imports)]\nuse super::*;\n\npub(super) const CRATES: &[Crate] = &[\n" + "".join(rows) + "];\n"
    table = subprocess.run(["rustfmt", "--edition", "2024"], input=table, check=True, capture_output=True, text=True).stdout
    made = {FOLDER / "crates.rs": table, FOLDER / "licenses.txt": "\n\f\n".join(texts) + "\n"}
    old = [str(path) for path, text in made.items() if not path.exists() or path.read_text() != text]
    if "--check" in sys.argv:
        sys.exit(f"not up to date: {', '.join(old)}" if old else 0)
    for path, text in made.items():
        path.write_text(text)
    print(f"{len(rows)} crates, {len(texts)} texts")


main()
