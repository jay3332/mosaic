#!/usr/bin/env python3
"""Writes src/compose.bin: which characters are one letter with a sign, and in which order signs stand behind a letter.

    pip install unicodedata2 && python3 crates/mosaic_syntax/tools/compose.py

From the Unicode Character Database (https://www.unicode.org/license.txt), as unicodedata2 has it. The numbers are
written with seven bits in each byte, the lowest first, and the highest bit says that more follow:

    how many characters there are
    for each: the distance to the one before it, times two, plus one if it is never made of its parts;
              the distance of its first part to that of the one before it, times two, and one less if it is negative;
              its second part less 0x2ff, or 0
    for each run of signs with the same class: the distance to the end of the one before it, its length, the class
"""

import pathlib

import unicodedata2 as unicode


def number(n):
    out = bytearray()
    while n >= 128:
        out.append(n & 127 | 128)
        n >>= 7
    out.append(n)
    return bytes(out)


letters = []
last, last_first = 0, 0
for code in range(0x110000):
    parts = unicode.decomposition(chr(code))
    # Korean syllables follow a rule.
    if not parts or parts.startswith("<") or 0xAC00 <= code < 0xD7A4:
        continue
    first, second, *_ = [int(p, 16) for p in parts.split()] + [0]
    never = unicode.normalize("NFC", chr(code)) != chr(code)
    step = first - last_first
    letters.append(number((code - last) * 2 + never))
    letters.append(number(step * 2 if step >= 0 else -step * 2 - 1))
    letters.append(number(second and second - 0x2FF))
    last, last_first = code, first

runs = []
for code in range(0x110000):
    of = unicode.combining(chr(code))
    if of and runs and runs[-1][1:] == [code - 1, of]:
        runs[-1][1] = code
    elif of:
        runs.append([code, code, of])
classes, end = [], 0
for first, last, of in runs:
    classes += [number(first - end), number(last - first), number(of)]
    end = last

path = pathlib.Path(__file__).resolve().parents[1] / "src/compose.bin"
path.write_bytes(b"".join([number(len(letters) // 3), *letters, *classes]))
print(f"Unicode {unicode.unidata_version}: {len(letters) // 3} characters, {len(runs)} runs of signs")
