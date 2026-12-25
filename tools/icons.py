#!/usr/bin/env python3
"""Writes std/icons/lucide.mos from the `lucide-static` npm package, and std/icons/all.mos with a list of what is in there.

    npm pack lucide-static && tar xzf lucide-static-*.tgz
    python3 -I tools/icons.py package std/icons/lucide.mos

    python3 -I tools/icons.py std/icons/lucide.mos            only the list

Every shape of an icon becomes part of one SVG path, so an icon is one string. The list has names, so no drawing is there twice.
"""

import json
import re
import sys
import textwrap
from pathlib import Path

KEYWORDS = set(
    "let var func return if else match case for in while break continue import export struct enum trait extend const "
    "true false none async await defer is spawn".split()
)
MEMBERS = {"name", "size", "path", "stroke", "mirrors"}

# Icons that mean a way through the app, not a side: their own names, the icons they are drawn like, and what they say.
FOLLOWING = {
    "arrow-back": ("arrow-left", "back, previous, return, leave"),
    "arrow-forward": ("arrow-right", "forward, next, continue, go on"),
    "chevron-back": ("chevron-left", "back, previous"),
    "chevron-forward": ("chevron-right", "forward, next, more, details"),
}
SIDES = {drawing: name for name, (drawing, _) in FOLLOWING.items()}


def ident(name) -> str:
    return name.replace("-", "_")


def num(value) -> str:
    """The shortest text for a number rounded to three decimals."""
    text = f"{float(value):.3f}".rstrip("0").rstrip(".")
    return "0" if text in ("-0", "") else text


def ellipse(cx, cy, rx, ry) -> str:
    cx, cy, rx, ry = map(float, (cx, cy, rx, ry))
    return f"M{num(cx - rx)} {num(cy)}a{num(rx)} {num(ry)} 0 1 0 {num(2 * rx)} 0a{num(rx)} {num(ry)} 0 1 0 {num(-2 * rx)} 0z"


def dot(cx, cy, r) -> str:
    """A filled dot smaller than the line is thick. Outlining such a small circle leaves a hole, so it is four crossing lines."""
    cx, cy, r = map(float, (cx, cy, r))
    d = r * 0.7071
    return (
        f"M{num(cx - r)} {num(cy)}h{num(2 * r)}M{num(cx)} {num(cy - r)}v{num(2 * r)}"
        f"M{num(cx - d)} {num(cy - d)}l{num(2 * d)} {num(2 * d)}M{num(cx - d)} {num(cy + d)}l{num(2 * d)} {num(-2 * d)}"
    )


def rect(a) -> str:
    x, y, w, h = (float(a.get(k, 0)) for k in ("x", "y", "width", "height"))
    rx = float(a.get("rx", a.get("ry", 0)))
    ry = float(a.get("ry", a.get("rx", 0)))
    rx, ry = min(rx, w / 2), min(ry, h / 2)
    if rx == 0:
        return f"M{num(x)} {num(y)}h{num(w)}v{num(h)}h{num(-w)}z"
    r = f"{num(rx)} {num(ry)} 0 0 1"
    return (
        f"M{num(x + rx)} {num(y)}h{num(w - 2 * rx)}a{r} {num(rx)} {num(ry)}v{num(h - 2 * ry)}a{r} {num(-rx)} {num(ry)}"
        f"h{num(2 * rx - w)}a{r} {num(-rx)} {num(-ry)}v{num(2 * ry - h)}a{r} {num(rx)} {num(-ry)}z"
    )


def shape(tag, a) -> str:
    if tag == "path":
        # A leading "m" is absolute only when it comes first, so it must not follow another shape as it is.
        d = a["d"].strip()
        return re.sub(r"^m", "M", d) if not re.match(r"^m\s*-?[\d.]+[\s,]*-?[\d.]+\s*-?[\d.]", d) else relative_start(d)
    if tag == "circle" and float(a["r"]) < 1:
        return dot(a["cx"], a["cy"], a["r"])
    if tag == "circle":
        return ellipse(a["cx"], a["cy"], a["r"], a["r"])
    if tag == "ellipse":
        return ellipse(a["cx"], a["cy"], a["rx"], a["ry"])
    if tag == "rect":
        return rect(a)
    if tag == "line":
        return f"M{num(a['x1'])} {num(a['y1'])}L{num(a['x2'])} {num(a['y2'])}"
    if tag in ("polyline", "polygon"):
        points = re.findall(r"-?[\d.]+", a["points"])
        pairs = [f"{num(points[i])} {num(points[i + 1])}" for i in range(0, len(points), 2)]
        return "M" + "L".join(pairs) + ("z" if tag == "polygon" else "")
    raise SystemExit(f"unknown shape <{tag}>")


def relative_start(d) -> str:
    """`m1 2 3 4` draws a relative line after moving; keep that when the move becomes absolute."""
    match = re.match(r"^m\s*(-?(?:\d+\.?\d*|\.\d+))[\s,]*(-?(?:\d+\.?\d*|\.\d+))\s*", d)
    rest = d[match.end() :]
    return f"M{match[1]} {match[2]}{'l' if re.match(r'[-.\d]', rest) else ''}{rest}"


def path_of(shapes) -> str:
    path = "".join(shape(tag, attributes) for tag, attributes, *_ in shapes)
    return re.sub(r"\s+", " ", path).strip()


def aliases(package, nodes) -> dict:
    """Former names: files in `icons/` with the same drawing as an icon that has another name."""

    def body(name):
        text = (package / "icons" / f"{name}.svg").read_text()
        return re.sub(r"\s+", " ", text[text.index(">", text.index("<svg")) :])

    by_body = {body(name): name for name in nodes}
    out = {}
    for file in sorted((package / "icons").glob("*.svg")):
        if file.stem not in nodes and (name := by_body.get(body(file.stem))):
            out.setdefault(name, []).append(file.stem)
    return out


def write_list(icons):
    """The list of all icons, beside the file with their drawings."""
    names = re.findall(r"^  const (\w+): IconData = ", icons.read_text(), re.MULTILINE)
    lines = [
        "//! All icons in one list, for a program that lets people choose one. Made by tools/icons.py.",
        "//!",
        "//! A program gets the drawings of the icons that it names, and this names all of them. They are a third of a megabyte, so the module is only",
        "//! there for those who import it. `name` is what Lucide calls an icon, such as `arrow-down` for `.arrow_down`.",
        "//!",
        "//! ```mosaic",
        "//! import std.icons.all.{icons}",
        "//!",
        "//! component Icons {",
        '//!   state wanted = ""',
        "//!   Column {",
        '//!     SearchField(value: bind wanted, label: "Icons")',
        "//!     for icon in icons.filter(it => it.name.contains(wanted)).take(50) { Icon(icon, label: icon.name) }",
        "//!   }",
        "//! }",
        "//! ```",
        "",
        "/// Every icon, in the order of their names.",
        "export const icons: List<IconData> = [",
        *textwrap.wrap(" ".join(f".{name}," for name in names), 110, initial_indent="  ", subsequent_indent="  "),
        "]",
    ]
    out = icons.with_name("all.mos")
    out.write_text("\n".join(lines) + "\n")
    print(f"{len(names)} names, {out.stat().st_size} bytes")


def main():
    if len(sys.argv) == 2:
        write_list(Path(sys.argv[1]))
        return
    package, out = Path(sys.argv[1]), Path(sys.argv[2])
    nodes = json.loads((package / "icon-nodes.json").read_text())
    tags = json.loads((package / "tags.json").read_text())
    version = json.loads((package / "package.json").read_text())["version"]
    other_names = aliases(package, nodes)
    lines = [
        f"//! Icons from Lucide {version} (https://lucide.dev), ISC license; some from Feather, MIT license. Made by tools/icons.py.",
        "",
        "export extend IconData {",
    ]
    paths = {name: path_of(shapes) for name, shapes in nodes.items()}
    for name in sorted([*nodes, *FOLLOWING]):
        if name in FOLLOWING:
            drawing, about = FOLLOWING[name]
            lines.append(f"  /// {about}; points as `.{ident(drawing)}` and to the other side where lines begin on the right")
            lines.append(f'  const {ident(name)}: IconData = IconData("{name}", path: "{paths[drawing]}", mirrors: true)')
            continue
        own = ident(name)
        if own in KEYWORDS or own in MEMBERS or own[0].isdigit():
            own = f"{own}_icon"
        about = ", ".join(tags.get(name, [])[:8])
        also = ", ".join(ident(n) for n in other_names.get(name, []))
        side = f"always points to the {name.split('-')[-1]}, while `.{ident(SIDES[name])}` follows the line" if name in SIDES else ""
        lines.append(f"  /// {'; '.join(part for part in (about, f'formerly {also}' if also else '', side) if part)}")
        lines.append(f'  const {own}: IconData = IconData("{name}", path: "{paths[name]}")')
    lines.append("}")
    out.write_text("\n".join(lines) + "\n")
    print(f"{len(nodes)} icons and {len(FOLLOWING)} that follow the line, {out.stat().st_size} bytes")
    write_list(out)


main()
