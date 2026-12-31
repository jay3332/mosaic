#!/usr/bin/env python3
"""Makes the tables of appendix B from the sources, so that they can't go stale.

    python3 spec/properties.py            writes spec/src/generated/properties.typ
    python3 spec/properties.py --check    fails when that file isn't what the sources give

Names, types and defaults come from std/ui/views.mos, what a property affects, and whether it is inherited or can be
animated, from crates/mosaic_abi/src/lib.rs, and the types of arguments from std/core/style.mos and std/core/input.mos.
What is about things in space comes from std/ui/scene3d.mos. A property that is in only one of the first two, or of the
last two, is an error, so they can't drift apart unnoticed either.
"""

import argparse
import re
import sys
from pathlib import Path

SPEC = Path(__file__).resolve().parent
ROOT = SPEC.parent
VIEWS = ROOT / "std/ui/views.mos"
SPACE = ROOT / "std/ui/scene3d.mos"
ABI = ROOT / "crates/mosaic_abi/src/lib.rs"
STYLE = ROOT / "std/core/style.mos"
INPUT = ROOT / "std/core/input.mos"
OUTPUT = SPEC / "src/generated/properties.typ"

EDGES = ["top", "end", "bottom", "start"]
BORDER = ["width", "color", "style"]
CORNERS = ["top_start", "top_end", "bottom_end", "bottom_start"]

# Arguments that stand for several properties of the ABI.
SEVERAL = {
    "size": ["width", "height"],
    "offset_x": ["offset_x", "offset_x_part"],
    "offset_y": ["offset_y", "offset_y_part"],
    "pad": [f"pad_{e}" for e in EDGES],
    "pad_x": ["pad_start", "pad_end"],
    "pad_y": ["pad_top", "pad_bottom"],
    "border": [f"border_{e}_{part}" for part in BORDER for e in EDGES],
    **{f"{limit}_{size}": [f"{limit}_{size}", f"{limit}_{size}_size"] for limit in ["min", "max"] for size in ["width", "height"]},
    "border_x": [f"border_{e}_{part}" for part in BORDER for e in ["start", "end"]],
    "border_y": [f"border_{e}_{part}" for part in BORDER for e in ["top", "bottom"]],
    **{f"border_{e}": [f"border_{e}_{part}" for part in BORDER] for e in EDGES},
    "radius": [f"radius_{c}" for c in CORNERS],
    # What else they do is handlers for `shortcut` and `has_shortcut`, which nobody writes.
    "command": ["command_keys", "command_off"], "commands": ["command_keys", "command_off"],
    "position": ["scroll_goal", "scroll_x", "scroll_y", "scroll_name", "scroll_align"],
    "selection": ["selection_start", "selection_end", "caret_first"],
}

# Where the declared default only stands for "not set", and what is so instead. Chapters 10 and 11 say what that means.
UNSET = {
    "min_width": "unset", "max_width": "unset", "min_height": "unset", "max_height": "unset",
    "aspect": "unset", "align_self": "unset", "line_gap": "gap", "focus_group": "unset", "stroke_width": "its own",
    "value_now": "unset", "value_min": "unset", "value_max": "unset", "shared": "unset", "href": "unset", "id": "unset",
    "size": "unset", "enter": "none", "exit": "none", "border_x": "border", "border_y": "border",
    "border_top": "border_y", "border_bottom": "border_y", "border_start": "border_x", "border_end": "border_x", "pad_x": "pad", "pad_y": "pad", "pad_top": "pad_y",
    "pad_bottom": "pad_y", "pad_start": "pad_x", "pad_end": "pad_x", "caret_color": "color", "label": "unset",
    "position": "unset", "selection": "unset", "selection_color": "theme", "placeholder_color": "color", "level": "unset", "hint": "unset", "value_text": "unset",
}  # fmt: skip
# In views.mos and the design, but not in the ABI so far. As soon as it is there, this script asks to take it out here.
AHEAD = {}
# In the ABI, which has the numbers of a design at once, but not in views.mos so far. As soon as a view takes it, this script asks to take it out here.
BEHIND = {"loop", "stagger", "shared_at", "field_keys"}
INHERITED = ["color", "font", "text_align", "focus_ring", "direction"]
# What the sources don't describe because the name says it, for a reader who has only the table.
MEANING = {
    "border": "A line along every edge, inside the box.",
    "border_x": "A line along the start and end edges, inside the box.",
    "border_y": "A line along the top and bottom edges, inside the box.",
    **{f"border_{e}": f"A line along the {e} edge, inside the box." for e in EDGES},
    "pad": "Space between the edges and the content.",
    "pad_x": "Space at the start and the end.",
    "pad_y": "Space at the top and the bottom.",
    "radius": "How round the corners are.",
    "columns": "Number, least width or list of the columns.",
    "rows": "Height of each row from the top.",
    "axis": "The direction in which the content scrolls.",
    "align": "Placement of the children across the main axis, or both ways in a `Box`; in an `Image`, that of the picture.",
    "checked": "Whether something with a check mark is on.",
    "role": "What the view is, for assistive technology.",
    "anchor": "What the layer is placed next to.",
    "blend": "How colors mix with what is behind.",
    "fit": "How a picture fills its box.",
    "input": "What kind of text is expected, for keyboards and automatic filling.",
    "live": "Whether changes inside are read aloud.",
    "overflow": "What happens to text without room.",
    "sticky": "Edge of the enclosing `Scroll` to stick to.",
    "transform_origin": "The point that `scale` and `rotate` keep still.",
    "source": "The picture.",
}  # fmt: skip


def fail(message):
    sys.exit(f"spec/properties.py: {message}")


def braces(text, start):
    """The text between the `{` at or after `start` and its `}`."""
    open_at = text.index("{", start)
    depth = 0
    for at in range(open_at, len(text)):
        depth += (text[at] == "{") - (text[at] == "}")
        if depth == 0:
            return text[open_at + 1 : at]
    fail("a brace isn't closed")


def abi_properties():
    text = ABI.read_text(encoding="utf-8")
    found = {}
    pattern = re.compile(r'((?:\s*///[^\n]*\n)*)\s*(\w+) = "(\w+)": (\w+), (\w+)((?:, \w+)*);')
    start = re.search(r"^props! \{", text, re.M)
    if not start:
        fail("props! is gone from mosaic_abi")
    body = braces(text, start.start())
    for docs, _, name, kind, affects, flags in pattern.findall(body):
        docs = " ".join(line.strip()[3:].strip() for line in docs.strip().splitlines())
        flags = [f.strip() for f in flags.split(",") if f.strip()]
        found[name] = {"docs": docs, "kind": kind, "affects": affects.lower(), "flags": flags}
    if len(found) != len(re.findall(r"^\s+\w+ = \"", body, re.M)):
        fail("a line of props! isn't understood")
    return found


def abi_parts():
    """The parts of a view that properties move with, by name."""
    text = ABI.read_text(encoding="utf-8")
    names = dict(re.findall(r'^\s*(\w+) = "(\w+)":', text, re.M))
    body = braces(text, text.index("pub const fn part(self)"))
    arms = re.findall(r"((?:\|?\s*Self::\w+\s*)+)=> Part::(\w+)", body)
    if len(arms) != 4:
        fail("the parts of a view aren't understood")
    return {names[variant]: part.lower() for arm, part in arms for variant in re.findall(r"Self::(\w+)", arm)}


def abi_events():
    text = ABI.read_text(encoding="utf-8")
    body = braces(text, text.index("pub enum EventId"))
    return {name: docs.strip() for docs, name in re.findall(r'///([^\n]*)\n\s*\w+ = "(\w+)"', body)}


def components(path, needed):
    """Properties and events of every `intrinsic component`."""
    text = path.read_text(encoding="utf-8")
    out = {}
    for m in re.finditer(r"^(?:export )?intrinsic component (\w+)", text, re.M):
        docs, properties, events = [], [], []
        for line in braces(text, m.end()).splitlines():
            line = line.strip()
            if line.startswith("///"):
                docs.append(line[3:].strip())
                continue
            p = re.fullmatch(r"property (\w+): (.+?)(?: = (.+))?", line)
            e = re.fullmatch(r"event (\w+)(\?)?\((.*)\)", line)
            if p:
                properties.append((p[1], p[2], p[3], " ".join(docs)))
            elif e:
                events.append((e[1], bool(e[2]), e[3], " ".join(docs)))
            elif line and not line.startswith("//"):
                fail(f"{path.name}: not understood: {line}")
            docs = []
        out[m[1]] = (properties, events)
    if needed not in out:
        fail(f"{needed} is gone from {path.name}")
    return out


def written(name):
    """The properties of a component of `scene3d` that is written in Mosaic around a view of its own."""
    text = SPACE.read_text(encoding="utf-8")
    body = braces(text, text.index(f"\nexport component {name} "))
    found = re.findall(r"((?:\s*///[^\n]*\n)*)\s*property (\w+): (.+?)(?: = (.+))?\n", body)
    if len(found) != len(re.findall(r"^\s*property ", body, re.M)):
        fail(f"a property of {name} isn't understood")
    return [(n, t, d or None, " ".join(line.strip()[3:].strip() for line in docs.strip().splitlines())) for docs, n, t, d in found]


def types(path):
    """Enums with their cases and structs with their fields, without functions and constants."""
    text = path.read_text(encoding="utf-8")
    text = re.sub(r"^\s*//.*\n", "", text, flags=re.M)
    out = []
    for m in re.finditer(r"^export (enum|struct) (\w+)", text, re.M):
        body = braces(text, m.end())
        # Bodies of members are cut out.
        body = re.sub(r"^\s*(?:static |mutating )?(?:func|computed|const) .*?(?=^\s*(?:static|func|computed|const|case)\b|\Z)",
                      "", body, flags=re.M | re.S)
        if m[1] == "enum":
            parts = [c.strip() for c in re.findall(r"\bcase (\w+(?:\([^)]*\))?)", body)]
        else:
            parts = [line.strip().rstrip(",") for line in body.splitlines() if line.strip()]
        out.append((m[2], m[1], parts))
    return out


def raw(text):
    fence = "`" if "`" not in text else "```"
    return f"{fence}{text}{fence}" if fence == "`" else f"``` {text} ```"


def prose(text):
    """Documentation in Markdown as Typst."""
    text = re.sub(r"\[`(\w+)`\]", r"`\1`", text)
    text = re.sub(r"\[(\w+)\]", r"`\1`", text)
    pieces = re.split(r"(`[^`]*`)", text)
    return "".join(p if p.startswith("`") else re.sub(r"([\\#$*_@<>\[\]~])", r"\\\1", p) for p in pieces)


def generate():
    abi, all_components, space = abi_properties(), components(VIEWS, "View"), components(SPACE, "ScenePart")
    if known := sorted(set(abi) & set(AHEAD)):
        fail(f"mosaic_abi has it now, so it isn't ahead any more: {', '.join(known)}")
    abi |= AHEAD
    part_of = abi_parts()
    universal = all_components["View"][0]
    rows, reached = {}, set()

    def add(owner, name, kind, default, docs):
        targets = SEVERAL.get(name) or [name]
        for target in targets:
            if target not in abi:
                fail(f"`{name}` of `{owner}` is in the library, but `{target}` isn't in mosaic_abi")
            reached.add(target)
        infos = [abi[t] for t in targets]
        affects = "layout" if any(i["affects"] == "layout" for i in infos) else infos[0]["affects"]
        docs = docs or MEANING.get(name) or (infos[0]["docs"] if len(infos) == 1 else "")
        # The type is in its own column.
        docs = re.sub(r"\s*\bAn? \[`\w+`\]\.", "", docs).strip()
        docs = re.sub(r"^An? \[`\w+`\]: (\w)", lambda m: m[1].upper(), docs)
        if not docs:
            fail(f"nothing says what `{name}` means")
        # The `gap` of a `Layer` is another space than that of a `Row`.
        key = (name, kind, default, docs)
        row = rows.setdefault(name, {})
        old = row.get(key)
        if old:
            old["owners"].append(owner)
        else:
            row[key] = {
                "owners": [owner],
                "affects": affects,
                "moves": sorted({part_of[t] for t in targets if "animatable" in abi[t]["flags"]}, reverse=True),
                "inherited": any("inherited" in i["flags"] for i in infos),
                "docs": docs,
            }

    for owner, (properties, _) in all_components.items():
        for name, kind, default, docs in properties:
            if name == "children":
                continue
            add("every view" if owner == "View" else owner, name, kind, default, docs)
    in_space = [(name, *own) for name in ("Scene3D", "Light", "Line") for own in written(name)]
    for owner, (properties, _) in space.items():
        for name, kind, default, docs in properties:
            if name == "children":
                continue
            if name not in abi:
                fail(f"`{name}` of `{owner}` is in scene3d.mos, but not in mosaic_abi")
            reached.add(name)
            # What a scene, a light and a line are made of is only for the module.
            if owner not in ("SceneView", "Lamp", "Stroke"):
                in_space.append((owner, name, kind, default, docs or abi[name]["docs"]))
    if known := sorted(BEHIND & reached):
        fail(f"a view has it now, so it isn't behind any more: {', '.join(known)}")
    if missing := sorted(set(abi) - reached - BEHIND):
        fail(f"in mosaic_abi, but no view takes it: {', '.join(missing)}")
    names = {name for name, *_ in universal}
    for name in [*UNSET, *INHERITED, *MEANING]:
        if name not in rows:
            fail(f"`{name}` in this script is not a property any more")

    out = [
        "// Made by spec/properties.py from std/ui/{views,scene3d}.mos, std/core/{style,input}.mos and",
        "// crates/mosaic_abi/src/lib.rs.",
        "// Don't edit: run `python3 spec/properties.py`.",
        '#import "../lib/spec.typ": *',
        "",
        "#let properties = {",
        "  set text(size: 8pt)",
        "  set par(justify: false)",
        "  table(",
        "    columns: (86pt, 57pt, 53pt, 56pt, 50pt, 1fr),",
        "    inset: (x: 3.5pt, y: 3.2pt),",
        "    align: left,",
        "    table.header[Property][Type][Default][Taken by][Affects][Meaning],",
    ]
    for name in sorted(rows):
        for (_, kind, default, _), row in sorted(rows[name].items(), key=lambda r: r[1]["owners"]):
            if default is None:
                shown = "[_required_]"
            elif name in UNSET:
                shown = UNSET[name]
                shown = f"[{raw(shown)}]" if shown in names or shown in rows else f"[_{shown}_]"
            elif name in INHERITED:
                shown = "[_inherited_]"
            else:
                shown = f"[{raw(default)}]"
            owners = "every view" if row["owners"] == ["every view"] else ", ".join(f"`{o}`" for o in row["owners"])
            affects = row["affects"] + (f", moves ({' and '.join(row['moves'])})" if row["moves"] else "") + (", inherited" if row["inherited"] else "")
            out.append(
                f"    [{raw(name)}], [{raw(kind)}], {shown}, [{owners}], [{affects}], [{prose(row['docs'])}],"
            )
    out += ["  )", "}", ""]

    documented, order, events = abi_events(), [], {}
    for name, *_ in space["SceneView"][1]:
        # Only the module hears it.
        documented.pop(name, None) or fail(f"event `{name}` is in scene3d.mos, but not in mosaic_abi")
    for owner, (_, declared) in all_components.items():
        for name, optional, params, docs in declared:
            if name not in documented:
                fail(f"event `{name}` is in views.mos, but not in mosaic_abi")
            if name not in events:
                order.append(name)
            events.setdefault(name, []).append((owner, optional, params, docs))
    # To the scene, a `Scroll` has an event of its own, and so have commands.
    if missing := sorted(set(documented) - set(events) - {"scroll", "shortcut", "has_shortcut"}):
        fail(f"events in mosaic_abi that no view has: {', '.join(missing)}")
    out += [
        "#let events = {",
        "  set text(size: 8pt)",
        "  set par(justify: false)",
        "  table(",
        "    columns: (80pt, 118pt, 58pt, 1fr),",
        "    inset: (x: 3.5pt, y: 3.2pt),",
        "    table.header[Event][Parameters][Sent to][Meaning],",
    ]
    for name in sorted(order):
        # A field and a `Scroll` say different things with `change`.
        for params in dict.fromkeys(use[2] for use in events[name]):
            uses = [use for use in events[name] if use[2] == params]
            owners = "every view" if uses[0][0] == "View" else ", ".join(f"`{u[0]}`" for u in uses)
            out.append(f"    [{raw(name)}], [{raw(params) if params else ''}], [{owners}], [{prose(uses[0][3] or documented[name])}],")
    out += ["  )", "}", ""]

    out += [
        "#let things = {",
        "  set text(size: 8pt)",
        "  set par(justify: false)",
        "  table(",
        "    columns: (62pt, 62pt, 66pt, 62pt, 1fr),",
        "    inset: (x: 3.5pt, y: 3.2pt),",
        "    align: left,",
        "    table.header[Argument][Type][Default][Taken by][Meaning],",
    ]
    for owner, name, kind, default, docs in sorted(in_space, key=lambda row: (row[1], row[0])):
        if name == "children":
            continue
        shown = "[_required_]" if default is None else "[_unset_]" if name in UNSET else f"[{raw(default)}]"
        taken_by = "every thing" if owner == "ScenePart" else f"`{owner}`"
        out.append(f"    [{raw(name)}], [{raw(kind)}], {shown}, [{taken_by}], [{prose(docs)}],")
    out += ["  )", "}", ""]

    listed = sorted(types(STYLE) + types(INPUT))
    if len(listed) < 25:
        fail("the types of arguments aren't understood")
    out += type_table("argument-types", listed)
    out += type_table("space-types", sorted(types(SPACE)))
    return "\n".join(out)


def type_table(name, listed):
    """The lines of a table with types and what they consist of."""
    out = [
        f"#let {name} = {{",
        "  set text(size: 8pt)",
        "  set par(justify: false)",
        "  table(",
        "    columns: (80pt, 34pt, 1fr),",
        "    inset: (x: 3.5pt, y: 3.2pt),",
        "    table.header[Type][Kind][Cases, or fields with their defaults],",
    ]
    for name, kind, parts in listed:
        shown = ", ".join(raw(p) for p in parts)
        out.append(f"    [{raw(name)}], [{kind}], [{shown}],")
    return out + ["  )", "}", ""]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="only compare")
    args = parser.parse_args()
    made = generate()
    if args.check:
        if not OUTPUT.exists() or OUTPUT.read_text(encoding="utf-8") != made:
            fail("appendix B is out of date: run python3 spec/properties.py")
        print("appendix B is up to date")
        return
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    OUTPUT.write_text(made, encoding="utf-8")
    print(OUTPUT)


if __name__ == "__main__":
    main()
