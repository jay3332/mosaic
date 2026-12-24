#!/usr/bin/env python3
"""Builds the specification with the `typst` Python package, for machines without the `typst` command.

    python3 spec/build.py                       dist/index.pdf
    python3 spec/build.py --check               also fails on warnings and on references that lead nowhere
    python3 spec/build.py --only 04             one chapter, dist/04.pdf
    python3 spec/build.py --only 04 --png DIR   its pages as pictures
    python3 spec/build.py --plain               without highlighting, for when the syntax file is broken
"""

import argparse
import json
import re
import sys
from pathlib import Path

try:
    import typst
except ImportError:
    sys.exit("install Typst (https://typst.app) or its Python package: pip install typst")

SPEC = Path(__file__).resolve().parent


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="fail on warnings and unresolved references")
    parser.add_argument("--only", metavar="NN", help="one chapter or appendix, by the start of its file's name")
    parser.add_argument("--png", metavar="DIR", type=Path, help="write pages as pictures instead of a PDF")
    parser.add_argument("--ppi", type=float, default=90)
    parser.add_argument("--output", type=Path, help="the PDF file")
    parser.add_argument("--plain", action="store_true", help="no syntax highlighting")
    args = parser.parse_args()

    inputs = {}
    if args.only:
        inputs["only"] = args.only
    if args.plain:
        inputs["plain"] = "true"
    options = {"root": str(SPEC), "font_paths": [str(SPEC / "assets" / "fonts")], "sys_inputs": inputs}
    source = str(SPEC / "src" / "index.typ")

    if args.png:
        args.png.mkdir(parents=True, exist_ok=True)
        output = args.png / "{p}.png"
        options |= {"format": "png", "ppi": args.ppi}
    else:
        output = args.output or SPEC / "dist" / f"{args.only or 'index'}.pdf"
        output.parent.mkdir(parents=True, exist_ok=True)
    try:
        _, warnings = typst.compile_with_warnings(source, output=str(output), **options)
    except typst.TypstError as error:
        sys.exit(describe(error))
    for warning in warnings:
        print(describe(warning, "warning"), file=sys.stderr)

    options.pop("format", None)
    options.pop("ppi", None)
    failed = bool(warnings)
    if args.check:
        found = json.loads(typst.query(source, "<unresolved>", field="value", **options))
        for name in sorted(set(found)):
            print(f"leads nowhere: {name}", file=sys.stderr)
        for selector, what in (("<term>", "term"), ("<grammar-name>", "production")):
            values = json.loads(typst.query(source, selector, field="value", **options))
            keys = [v["key"] if isinstance(v, dict) else v for v in values]
            for key in sorted({k for k in keys if keys.count(k) > 1}):
                print(f"defined twice: {what} `{key}`", file=sys.stderr)
                failed = True
        failed = failed or bool(found)
        for file in sorted((SPEC / "src" / "chapters").glob("*.typ")):
            for number, line in enumerate(file.read_text().splitlines(), 1):
                if re.search(r'#(?:[sS]ec|nt|code-ref|rule)\("[^"]*"\);|#(?:t|term)(?:\("[^"]*"\))?\[[^\]]*\];', line):
                    print(f"{file.name}:{number}: Typst drops this `;`", file=sys.stderr)
                    failed = True
    print(output)
    return 1 if args.check and failed else 0


def describe(problem, word="error"):
    lines = [f"{word}: {getattr(problem, 'message', problem)}"]
    lines += [f"  hint: {hint}" for hint in getattr(problem, "hints", None) or []]
    lines += [str(getattr(problem, "diagnostic", "") or "")]
    return "\n".join(line for line in lines if line)


if __name__ == "__main__":
    sys.exit(main())
