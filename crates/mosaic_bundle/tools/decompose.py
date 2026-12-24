"""Writes src/macos/decompose.txt: letters with accents, and the two signs of which disk images want them to consist.

    python3 crates/mosaic_bundle/tools/decompose.py

From the Unicode Character Database (https://www.unicode.org/license.txt), as Python has it."""

import pathlib
import unicodedata

# What Apple leaves as it is isn't here. Korean syllables follow a rule.
ranges = [(0xC0, 0x1100), (0x1E00, 0x2000), (0x3040, 0xAC00)]
lines = []
for first, end in ranges:
    for code in range(first, end):
        parts = unicodedata.decomposition(chr(code))
        if parts and not parts.startswith("<"):
            lines.append(f"{code:04X} {parts}\n")
to = pathlib.Path(__file__).resolve().parents[1] / "src/macos/decompose.txt"
to.write_text("".join(lines))
