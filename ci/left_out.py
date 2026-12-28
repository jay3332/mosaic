#!/usr/bin/env python3
"""Says what tests have left out that no computer may leave out.

    python3 ci/left_out.py said.txt     reads what `cargo test` has printed, and ends with 1 if there is something

Tests say it with `left_out` in `ci/left_out.rs`, and `ci/left_out.txt` has what may be missing. A test that can't run proves
nothing, so everything else counts as a failure.
"""

import re
import sys
from fnmatch import fnmatchcase
from pathlib import Path

# It can stand behind the name of the test, if tests run one after the other.
LINE = re.compile(r"left out: ([\w:]+|a test): (.*)$", re.M)


def allowed():
    lines = (Path(__file__).parent / "left_out.txt").read_text("utf-8").splitlines()
    return [line for line in lines if line and not line.startswith("#")]


ALLOWED = allowed()


def may_be_missing(why):
    # `fnmatch` would read brackets as a choice of letters.
    return any(fnmatchcase(why.replace("[", "("), pattern.replace("[", "(")) for pattern in ALLOWED)


def left_out(text):
    """What the tests of a program have left out: for each the reasons, each once."""
    tests = {}
    for test, why in LINE.findall(text):
        whys = tests.setdefault(test, [])
        if why not in whys:
            whys.append(why)
    return tests


if __name__ == "__main__":
    tests = left_out(Path(sys.argv[1]).read_text("utf-8", "replace"))
    wrong = [f"left out: {test}: {why}" for test, whys in tests.items() for why in whys if not may_be_missing(why)]
    print("\n".join(wrong) if wrong else f"{len(tests)} tests left something out that may be missing")
    sys.exit(1 if wrong else 0)
