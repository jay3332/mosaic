#!/usr/bin/env python3
"""Compares the layout engine with chapter 11 of the specification, as `layout.py` transcribes it, on random trees.

    python3 spec/model/check_layout.py [FIRST [COUNT [grids] [limits]]]

With `grids`, half of the containers are a `Grid`. With `limits`, some limits are a percentage or the size of the content.
Prints the smallest tree whose boxes differ and what each side says about it.
"""

import json
import subprocess
import sys
from pathlib import Path

from layout import check

ROOT = Path(__file__).resolve().parents[2]
PLAIN = {
    "min_width": None, "max_width": None, "min_height": None, "max_height": None, "fill": 0, "aspect": 0, "pad": [0] * 4, "border": [0] * 4,
    "gap": 0, "line_gap": None, "columns": ["count", 1], "rows": [], "column_span": 1, "row_span": 1, "align": None, "align_self": None, "justify": "Start",
    "axis": "v", "words": [], "lh": 0, "ascent": 0, "cut": False, "picture": [0, 0], "program": "Masonry", "hidden": False,
    "clip": False, "one_line": None, "uses_width": False, "uses_height": False,
}


def main():
    first, count, *more = sys.argv[1:] + ["1", "3000"][len(sys.argv) - 1 :]
    trees = subprocess.Popen(
        ["cargo", "run", "--quiet", "--release", "-p", "mosaic_layout", "--example", "trees", "--", first, count, *more],
        cwd=ROOT, stdout=subprocess.PIPE, text=True,
    )
    wrong = total = 0
    smallest = None
    for line in trees.stdout:
        total += 1
        tree, views, bad = check(line)
        if bad:
            wrong += 1
            if smallest is None or len(views) < len(smallest[1]):
                smallest = tree, views, bad
    if trees.wait() != 0 or total != int(count):
        sys.exit(f"the engine printed {total} of {count} trees")
    print(f"{total} random layouts, {wrong} differ")
    if smallest:
        tree, views, bad = smallest
        print(f"seed {tree['seed']}, window {tree['window']}, right to left: {tree['rtl']}")
        for i, view in enumerate(views):
            print(i, json.dumps({k: v for k, v in view.d.items() if k not in PLAIN or PLAIN[k] != v}))
        for view, spec, *engine in bad[:6]:
            print(f"  view {views.index(view)}: specification {spec}, engine {engine}")
        sys.exit(1)


if __name__ == "__main__":
    main()
