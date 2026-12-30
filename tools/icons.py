#!/usr/bin/env python3
"""Writes std/icons/lucide.mos from the `lucide-static` npm package, and std/icons/all.mos with a list of what is in there.

    npm pack lucide-static && tar xzf lucide-static-*.tgz
    python3 -I tools/icons.py package std/icons/lucide.mos
    mosaic fmt std/icons/lucide.mos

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
MEMBERS = {"name", "size", "path", "stroke", "fill_rule", "mirrored"}

# Icons that are shown the other way round where the layout runs from right to left. Each one was looked at both ways.
#
# In: what points along a line; undo, reply and send; the sound of a loudspeaker; lists and lines of text that begin at one side.
# Out: what has `left` or `right` in its name, because it shows that side everywhere; what looks wrong the other way round, even beside
# something that points, such as letters, digits, check marks, notes and clocks; the signs of players, which are the same everywhere; pictures
# of things, such as a page or a truck; `decimals_…`, because numbers run from left to right in every language.
MIRRORED = set(
    """
    align_end_vertical align_horizontal_distribute_end align_horizontal_distribute_start align_horizontal_justify_end
    align_horizontal_justify_start align_start_vertical arrow_down_narrow_wide arrow_down_wide_narrow arrow_up_narrow_wide
    arrow_up_wide_narrow between_horizontal_end between_horizontal_start chevron_first chevron_last circle_list clipboard_list
    delete diagram_flow_horizontal external_link file_input file_output file_symlink folder_input folder_output folder_symlink
    forward gallery_horizontal_end layout_list list list_chevrons_down_up list_chevrons_up_down list_collapse list_end
    list_indent_decrease list_indent_increase list_minus list_plus list_sort_ascending list_sort_descending list_start
    list_tree list_x list_x_corner log_in log_out logs mail_send message_circle_reply message_square_reply
    message_square_share milestone phone_forwarded phone_incoming phone_missed phone_outgoing redo redo_2 redo_dot reply
    reply_all send send_horizontal square_list table_of_contents text_align_end text_align_justify_end
    text_align_justify_start text_align_start text_cursor_input text_initial text_quote text_wrap trending_down trending_up
    trending_up_down undo undo_2 undo_dot volume volume_1 volume_2 volume_off volume_x
    """.split()
)

# Drawings of Lucide with a second name, which says where they point along a line and not to which side. These are mirrored, too.
ALONG_A_LINE = {
    "arrow_back": ("arrow-left", "Back along the line, such as to the page before this one"),
    "arrow_forward": ("arrow-right", "On along the line, such as to the next page"),
    "chevron_back": ("chevron-left", "Back along the line, such as to the month before this one"),
    "chevron_forward": ("chevron-right", "On along the line, such as into what a row of a list leads to"),
}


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


def identifier(name) -> str:
    """The name of an icon in Mosaic."""
    ident = name.replace("-", "_")
    if ident in KEYWORDS or ident in MEMBERS or ident[0].isdigit():
        return f"{ident}_icon"
    return ident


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
        "//! import std.icons.{icons}",
        "//! import std.ui.{SearchField}",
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
    unknown = MIRRORED - {identifier(name) for name in nodes}
    if unknown:
        raise SystemExit(f"these icons are gone, so look for their new names: {', '.join(sorted(unknown))}")
    for name, second in ALONG_A_LINE.items():
        if name in {identifier(name) for name in nodes}:
            raise SystemExit(f"Lucide has an icon called {name} now")
        nodes[name.replace("_", "-")] = nodes[second[0]]
    follows = {side: name for name, (side, _) in ALONG_A_LINE.items()}
    for name, shapes in sorted(nodes.items()):
        path = "".join(shape(tag, attributes) for tag, attributes, *_ in shapes)
        path = re.sub(r"\s+", " ", path).strip()
        ident = identifier(name)
        if ident in ALONG_A_LINE:
            side, about = ALONG_A_LINE[ident]
            other = side.replace("left", "?").replace("right", "left").replace("?", "right")
            lines.append(f"  /// {about}: `.{identifier(side)}`, and `.{identifier(other)}` where lines begin on the right.")
        else:
            about = ", ".join(tags.get(name, [])[:8])
            also = ", ".join(n.replace("-", "_") for n in other_names.get(name, []))
            text = f"{about}{'; ' if about and also else ''}{f'formerly {also}' if also else ''}"
            if name in follows:
                text += f"; points to this side in every language, while `.{follows[name]}` follows the direction of the writing"
            lines.append(f"  /// {text}")
        is_mirrored = ident in MIRRORED or ident in ALONG_A_LINE
        lines.append(f'  const {ident}: IconData = IconData("{name}", path: "{path}"{', mirrored: true' if is_mirrored else ''})')
    lines.append("}")
    out.write_text("\n".join(lines) + "\n")
    print(f"{len(nodes)} icons and {len(FOLLOWING)} that follow the line, {out.stat().st_size} bytes")
    write_list(out)


main()
