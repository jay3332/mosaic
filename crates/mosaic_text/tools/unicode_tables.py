#!/usr/bin/env python3
"""Generates src/unicode/tables.rs from the Unicode Character Database.

    python3 -I tools/unicode_tables.py UCD_DIR > src/unicode/tables.rs

UCD_DIR holds the files named in `read(...)` calls below, all from one version, without subdirectories:
https://www.unicode.org/Public/18.0.0/ucd/

Every property the crate needs is packed into one record per character, and one sorted list of runs finds the
record, so a character costs one lookup however many properties are used. A trie would be a little faster and
almost twice as large; an index of pages keeps the search down to a few steps.
"""

import collections
import re
import sys

ROOT = sys.argv[1]
LIMIT = 0x110000
RECORD_BITS = 10
PAGE_BITS = 7
INDEXED = 0x20000


def read(name):
    with open(f"{ROOT}/{name}", encoding="utf-8") as f:
        for line in f:
            body = line.split("#", 1)[0].strip()
            if body:
                yield [part.strip() for part in body.split(";")]


def missing(name):
    """The `@missing` defaults, which come in comments, widest first."""
    with open(f"{ROOT}/{name}", encoding="utf-8") as f:
        for line in f:
            m = re.match(r"#\s*@missing:\s*([0-9A-F]+)\.\.([0-9A-F]+)\s*;\s*([^#\s]+)\s*(?:;\s*(\S+))?", line)
            if m:
                yield int(m[1], 16), int(m[2], 16), m[4] or m[3]


def span(text):
    lo, _, hi = text.partition("..")
    return range(int(lo, 16), int(hi or lo, 16) + 1)


def prop(name, default, use_missing=False):
    out = [default] * LIMIT
    if use_missing:
        for lo, hi, value in missing(name):
            out[lo : hi + 1] = [value] * (hi + 1 - lo)
    for fields in read(name):
        for c in span(fields[0]):
            out[c] = fields[1]
    return out


def binary(name, wanted):
    out = bytearray(LIMIT)
    for fields in read(name):
        if fields[1] == wanted:
            for c in span(fields[0]):
                out[c] = 1
    return out


version = re.search(r"-(\d+)\.(\d+)\.(\d+)\.txt", open(f"{ROOT}/LineBreak.txt", encoding="utf-8").readline())
gc = prop("DerivedGeneralCategory.txt", "Cn")
lb = prop("LineBreak.txt", "XX", True)
eaw = prop("EastAsianWidth.txt", "N", True)
gcb = prop("GraphemeBreakProperty.txt", "Other")
wb = prop("WordBreakProperty.txt", "Other")
script = prop("Scripts.txt", "Unknown")
bidi = prop("DerivedBidiClass.txt", "L", True)
ext_pict = binary("emoji-data.txt", "Extended_Pictographic")
emoji_pres = binary("emoji-data.txt", "Emoji_Presentation")
ignorable = binary("DerivedCoreProperties.txt", "Default_Ignorable_Code_Point")
incb = ["None"] * LIMIT
for fields in read("DerivedCoreProperties.txt"):
    if fields[1] == "InCB":
        for c in span(fields[0]):
            incb[c] = fields[2]

BIDI_LONG = {
    "Left_To_Right": "L", "Right_To_Left": "R", "Arabic_Letter": "AL", "European_Terminator": "ET",
    "Boundary_Neutral": "BN",
}
bidi = [BIDI_LONG.get(b, b) for b in bidi]

# Line breaking classes after rule LB1, plus the distinctions the rules make inside a class.
LB = """AL AK AP AS B2 BA BB BK CB CL CM CP CR EB EM EX GL H2 H3 HH HL HY ID IN IS JL JT JV LF NL NS NU OP PO PR QU RI
        SP SY VF VI WJ ZW ZWJ DottedCircle""".split()
GCB = "Other CR LF Control Extend ZWJ Regional_Indicator Prepend SpacingMark L V T LV LVT".split()
INCB = "None Consonant Extend Linker".split()
WB = """Other CR LF Newline Extend ZWJ Format Katakana Hebrew_Letter ALetter Single_Quote Double_Quote MidNumLet
        MidLetter MidNum Numeric ExtendNumLet WSegSpace Regional_Indicator""".split()
BIDI = "L R AL AN BN B CS EN ES ET FSI LRE LRI LRO NSM ON PDF PDI RLE RLI RLO S WS".split()

aliases = {f[2]: f[1] for f in read("PropertyValueAliases.txt") if f[0] == "sc"}
script_count = collections.Counter(script)
SCRIPTS = ["Unknown", "Common", "Inherited"] + sorted(
    set(script_count) - {"Unknown", "Common", "Inherited"}, key=lambda s: aliases[s]
)
script_index = {s: i for i, s in enumerate(SCRIPTS)}
assert len(SCRIPTS) <= 256


def line_class(c):
    k = lb[c]
    if c == 0x25CC:
        return "DottedCircle"
    if k in ("AI", "SG", "XX"):
        return "AL"
    if k == "SA":
        return "CM" if gc[c] in ("Mn", "Mc") else "AL"
    if k == "CJ":
        return "NS"
    return k


def record(c):
    # Hangul syllables repeat every 28 characters, which would make 798 runs. They are stored as LVT; the lookup
    # turns every 28th into LV.
    if 0xAC00 <= c <= 0xD7A3:
        c = 0xAC01
    flags = [
        ext_pict[c],
        eaw[c] in ("F", "W", "H"),
        gc[c] == "Pi",
        gc[c] == "Pf",
        gc[c] == "Cn",
        emoji_pres[c],
        ignorable[c],
        gc[c] in ("Mn", "Me", "Mc"),
        gc[c] == "Ps",
        gc[c] == "Pe",
    ]
    # An unassigned code point matters only when it is reserved for a pictograph (LB30b).
    flags[4] = flags[4] and flags[0]
    bits = LB.index(line_class(c))
    bits |= GCB.index(gcb[c]) << 6
    bits |= INCB.index(incb[c]) << 10
    bits |= WB.index(wb[c]) << 12
    bits |= BIDI.index(bidi[c]) << 17
    for i, f in enumerate(flags):
        bits |= int(bool(f)) << (22 + i)
    return bits, script_index[script[c]]


assert len(LB) <= 64 and len(GCB) <= 16 and len(WB) <= 32 and len(BIDI) <= 32

records, values, runs = {}, [], []
last = None
for c in range(LIMIT):
    r = record(c)
    if r != last:
        if r not in records:
            records[r] = len(values)
            values.append(r)
        runs.append(c << RECORD_BITS | records[r])
        last = r
assert len(values) <= 1 << RECORD_BITS

# For each page of the first two planes, the run that its first character is in. A lookup searches only between
# the runs of two neighboring pages.
index = []
at = 0
for page in range(INDEXED >> PAGE_BITS):
    while at + 1 < len(runs) and runs[at + 1] >> RECORD_BITS <= page << PAGE_BITS:
        at += 1
    index.append(at)
while at + 1 < len(runs) and runs[at + 1] >> RECORD_BITS <= INDEXED:
    at += 1
index.append(at)

out = sys.stdout


def array(name, doc, ty, data, width=20):
    out.write(f"/// {doc}\npub(super) static {name}: [{ty}; {len(data)}] = [\n")
    for i in range(0, len(data), width):
        out.write("    " + ", ".join(str(x) for x in data[i : i + width]) + ",\n")
    out.write("];\n")


def consts(module, doc, names):
    out.write(f"/// {doc}\npub(crate) mod {module} {{\n")
    for i, n in enumerate(names):
        n = re.sub(r"(?<=[a-z])(?=[A-Z])|(?<=[A-Z])(?=[A-Z][a-z])", "_", n).upper()
        out.write(f"    pub const {n}: u8 = {i};\n")
    out.write("}\n")


out.write("// Generated by tools/unicode_tables.py from the Unicode Character Database. Do not edit.\n")
out.write("// Unicode data files are used under the Unicode License V3: https://www.unicode.org/license.txt\n")
out.write("#![allow(dead_code, missing_docs)]\n\n")
out.write(f"/// Version of the character data.\npub const UNICODE_VERSION: (u8, u8, u8) = ({version[1]}, {version[2]}, {version[3]});\n")
consts("lb", "Line breaking classes after rule LB1.", LB)
consts("gcb", "Grapheme cluster classes.", GCB)
consts("incb", "Indic conjunct classes.", INCB)
consts("wb", "Word classes.", WB)
consts("bc", "Bidirectional classes.", BIDI)
out.write(f"/// Low bits of a run that hold its record; the rest is its first character.\npub(super) const RECORD_BITS: u32 = {RECORD_BITS};\n")
out.write(f"/// Characters per page of `INDEX`.\npub(super) const PAGE_BITS: u32 = {PAGE_BITS};\n")
out.write(f"/// First character that `INDEX` doesn't cover.\npub(super) const INDEXED: u32 = {INDEXED:#x};\n")
array("INDEX", "Run that contains the first character of each page, and of `INDEXED`.", "u16", index)
array("RUNS", "Runs of characters with the same record, in order.", "u32", runs, 12)
array("RECORDS", "Packed properties; see `Props`.", "u32", [v[0] for v in values], 10)
array("RECORD_SCRIPTS", "Script of each record.", "u8", [v[1] for v in values])
out.write(f"/// ISO 15924 codes, by script number.\npub(super) static SCRIPT_TAGS: [[u8; 4]; {len(SCRIPTS)}] = [\n")
for i in range(0, len(SCRIPTS), 8):
    out.write("    " + ", ".join(f'*b"{aliases[s]}"' for s in SCRIPTS[i : i + 8]) + ",\n")
out.write("];\n")
total = 2 * len(index) + 4 * len(runs) + 5 * len(values) + 4 * len(SCRIPTS)
print(f"{len(values)} records, {len(runs)} runs, {total} bytes", file=sys.stderr)
