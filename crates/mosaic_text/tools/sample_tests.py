#!/usr/bin/env python3
"""Picks a small part of the Unicode test files for tests/data.

    python3 -I tools/sample_tests.py UCD_DIR tests/data

UCD_DIR holds the files of one Unicode version (auxiliary/*.txt and BidiCharacterTest.txt, or all in one directory).
The tests run on the complete files when $MOSAIC_UCD names such a directory.
"""

import os
import sys

# How many of each kind of case to keep: one in N of the generated ones, and everything written by hand.
FILES = {
    "LineBreakTest.txt": 14,
    "GraphemeBreakTest.txt": 1,
    "WordBreakTest.txt": 3,
    "BidiCharacterTest.txt": 45,
}
NOTICE = """# A sample of {name} of Unicode {version}, made by tools/sample_tests.py.
# © Unicode, Inc. Used under the Unicode License v3, https://www.unicode.org/license.txt
"""


def main():
    source, target = sys.argv[1:]
    for name, step in FILES.items():
        path = os.path.join(source, name)
        if not os.path.exists(path):
            path = os.path.join(source, "auxiliary", name)
        lines = open(path, encoding="utf-8").read().splitlines()
        version = lines[0].split("-")[-1].removesuffix(".txt")
        cases = []
        for line in lines:
            case = line.split("#")[0].strip()
            if case:
                cases.append(case)
        # Generated cases combine two or three characters; longer ones are real examples.
        def long(case):
            count = case.count("÷") + case.count("×") - 1 if "÷" in case else len(case.split(";")[0].split())
            return count > 5 and "÷" in case

        kept = [c for i, c in enumerate(cases) if i % step == 0 or long(c)]
        with open(os.path.join(target, name), "w", encoding="utf-8") as out:
            out.write(NOTICE.format(name=name, version=version))
            out.write("\n".join(kept) + "\n")
        print(name, len(kept), "of", len(cases))


main()
