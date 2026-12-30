#!/usr/bin/env python3
"""Prints include/mosaic/abi.h from crates/mosaic_abi/src/lib.rs, which decides the numbers."""
import re
import sys
from pathlib import Path

PREFIXES = {
    "NodeKind": "NODE", "EventId": "ON", "Align": "ALIGN", "Justify": "JUSTIFY", "Axis": "AXIS", "Sticky": "STICKY", "ScrollGoal": "GOAL", "ScrollAlign": "SCROLL_ALIGN",
    "Overflow": "OVERFLOW",
    "TextAlign": "TEXT_ALIGN", "Repeat": "REPEAT", "LineStyle": "LINE", "Cursor": "CURSOR", "Blend": "BLEND", "Fit": "FIT", "Anchor": "ANCHOR",
    "Role": "ROLE", "Tristate": "TRISTATE", "Live": "LIVE", "InputKind": "INPUT", "Interaction": "IS", "TextWrap": "WRAP", "TextDirection": "TEXT", "Cue": "CUE", "Tap": "TAP", "Spoken": "SPOKEN", "NoLocation": "NO_LOCATION",
}

ENUMS = r"named_enum! \{(?:\s*///[^\n]*)*\s*pub enum (\w+) \{(.*?)\n    \}\n\}"


def constant(name):
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).upper()


def enums(source):
    macro = source.index("macro_rules! props")
    return re.findall(ENUMS, source[:macro] + source[source.index("\nprops! {"):], re.S)


def lines(prefix, names):
    out, line = [], " "
    for i, name in enumerate(names):
        item = f" MOS_{prefix}_{constant(name)}" + (" = 0" if i == 0 else "") + ","
        if len(line) + len(item) > 140:
            out.append(line)
            line = " "
        line += item
    return "\n".join([*out, line])


def names(source):
    """tests/names.h, for the scene that writes down what it is told."""
    print("// Names of properties, events and the like in Mosaic. Made by tools/abi.py.\n#include <stdint.h>\n")
    props = source[source.index("\nprops! {"):]
    props = re.findall(r"^    \w+ = \"(\w+)\": (\w+)", props[: props.index("\n}\n")], re.M)
    print("enum { " + ", ".join("KIND_" + constant(k) for k in dict.fromkeys(kind for _, kind in props)) + " };")
    print("static const struct {\n  const char *name;\n  uint8_t kind;\n} prop_names[] = {")
    for name, kind in props:
        print(f'    {{"{name}", KIND_{constant(kind)}}},')
    print("};")
    for name, body in enums(source):
        words = re.findall(r"^        \w+ = \"(\w+)\"", body, re.M)
        print(f"static const char *const {PREFIXES[name].lower()}_names[] = {{" + ", ".join(f'"{w}"' for w in words) + ", 0};")


def main():
    source = (Path(__file__).resolve().parents[2].parent / "mosaic_abi/src/lib.rs").read_text()
    if "--names" in sys.argv:
        return names(source)
    print("// Numbers of node kinds, properties, events and enum cases. Made by tools/abi.py from crates/mosaic_abi: change it there.")
    print("#ifndef MOSAIC_ABI_H\n#define MOSAIC_ABI_H\n")
    props = source[source.index("\nprops! {"):]
    props = props[: props.index("\n}\n")]
    print("enum { // PropId\n" + lines("P", re.findall(r"^    (\w+) = \"", props, re.M)) + "\n};\n")
    for name, body in enums(source):
        print(f"enum {{ // {name}\n" + lines(PREFIXES[name], re.findall(r"^        (\w+) = \"", body, re.M)) + "\n};\n")
    print("#endif")


main()
