"""Writes src/decompose/table.txt: letters with accents, and the two signs of which they consist.
And src/decompose/classes.txt: the order of the signs behind a letter.

    python3 crates/mosaic_base/tools/decompose.py

From the Unicode Character Database (https://www.unicode.org/license.txt), as Python has it."""

import pathlib
import unicodedata

# What Apple leaves as it is isn't here. Korean syllables follow a rule.
ranges = [(0xC0, 0x1100), (0x1E00, 0x2000), (0x3040, 0xAC00), (0xFB1D, 0xFB50)]
lines = []
for first, end in ranges:
    for code in range(first, end):
        parts = unicodedata.decomposition(chr(code))
        if parts and not parts.startswith("<"):
            lines.append(f"{code:04X} {parts}\n")
source = pathlib.Path(__file__).resolve().parents[1] / "src/decompose"
(source / "table.txt").write_text("".join(lines))

# Apple's table is that of Unicode 3.2, and ends with the signs of 16 bits.
classes = []
for code in [*range(0xC0, 0xD800), *range(0xE000, 0x10000)]:
    of = unicodedata.ucd_3_2_0.combining(chr(code))
    if of and classes and classes[-1][1:] == [code - 1, of]:
        classes[-1][1] = code
    elif of:
        classes.append([code, code, of])
lines = [f"{first:04X} {last:04X} {of}\n" for first, last, of in classes]
(source / "classes.txt").write_text("".join(lines))
