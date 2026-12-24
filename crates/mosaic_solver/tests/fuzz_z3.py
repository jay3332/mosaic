#!/usr/bin/env python3
"""Compares the solver with Z3 on random problems.

    pip install z3-solver
    python3 crates/mosaic_solver/tests/fuzz_z3.py [--seed N] [--count N] [--shape NAME] [--jobs N]

`count` is the number of problems per shape; each gives one to five questions. Exits with 1 if any answer differs and
prints the question. Questions that either solver can't decide are counted, not failed.
"""

import argparse
import collections
import multiprocessing
import pathlib
import subprocess
import sys

import z3


def questions(stream):
    head, lines = None, []
    for line in stream:
        if head is None:
            head = line.split()
        elif line.startswith("(end)"):
            yield head[0], head[1], "".join(lines)
            head, lines = None, []
        else:
            lines.append(line)


def compare(question):
    answer, shape, script = question
    if answer == "unknown":
        return answer, shape, "skipped", script
    solver = z3.Solver()
    solver.set("timeout", 5000)
    solver.from_string(script)
    return answer, shape, str(solver.check()), script


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--count", type=int, default=1000)
    parser.add_argument("--shape", default=None)
    parser.add_argument("--jobs", type=int, default=2)
    parser.add_argument("--program", default=None, help="a compiled `fuzz` example, instead of building it")
    options = parser.parse_args()

    if options.program:
        command = [options.program]
    else:
        manifest = pathlib.Path(__file__).resolve().parent.parent / "Cargo.toml"
        command = ["cargo", "run", "--release", "--manifest-path", str(manifest), "--example", "fuzz", "--"]
    command += [str(options.seed), str(options.count)] + ([options.shape] if options.shape else [])

    tally = collections.defaultdict(collections.Counter)
    wrong = 0
    with subprocess.Popen(command, stdout=subprocess.PIPE, text=True) as program:
        with multiprocessing.Pool(options.jobs) as pool:
            for answer, shape, expected, script in pool.imap(compare, questions(program.stdout), chunksize=32):
                tally[shape][answer] += 1
                if expected == "unknown":
                    tally[shape]["z3 unknown"] += 1
                elif expected not in ("skipped", answer):
                    wrong += 1
                    print(f"WRONG ({shape}): got {answer}, but Z3 says {expected}\n{script}(check-sat)\n")
    for shape, counts in tally.items():
        print(f"{shape:20}", ", ".join(f"{count} {name}" for name, count in sorted(counts.items())))
    total = sum(count for counts in tally.values() for name, count in counts.items() if name != "z3 unknown")
    print(f"{total} questions, {wrong} wrong")
    if program.returncode != 0:
        print(f"the program failed with {program.returncode}")
    sys.exit(1 if wrong or program.returncode or not total else 0)


if __name__ == "__main__":
    main()
