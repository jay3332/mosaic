#!/usr/bin/env python3
"""Writes std/icons/lucide.mos from the `lucide-static` npm package.

    npm pack lucide-static && tar xzf lucide-static-*.tgz
    python3 -I tools/icons.py package std/icons/lucide.mos

Every shape of an icon becomes part of one SVG path, so an icon is one string.
"""

import json
import re
import sys
from pathlib import Path

KEYWORDS = set(
    "let var func return if else match case for in while break continue import export struct enum trait extend const "
    "true false none async await defer is spawn".split()
)
MEMBERS = {"name", "size", "path", "stroke", "fill_rule", "mirrored"}

# Icons that are shown the other way round where the layout runs from right to left. Each one was looked at both ways.
#
# In: what points to a side, or has a side in its name, because Mosaic only knows start and end; undo, reply and send; the sound of a
# loudspeaker; lists and lines of text that begin at one side.
# Out: what looks wrong the other way round, even beside something that points, such as letters, digits, check marks, notes and clocks;
# the signs of players, which are the same everywhere; pictures of things, such as a page or a truck; the buttons of a mouse; `pilcrow_left`
# and `pilcrow_right`, which stand for the two directions themselves; `decimals_…`, because numbers run from left to right in every language.
# `clock_arrow_left` and the like are in, because the arrow says what is meant.
MIRRORED = set(
    """
    align_end_vertical align_horizontal_distribute_end align_horizontal_distribute_start align_horizontal_justify_end
    align_horizontal_justify_start align_start_vertical arrow_big_left arrow_big_left_dash arrow_big_right arrow_big_right_dash
    arrow_down_left arrow_down_narrow_wide arrow_down_right arrow_down_wide_narrow arrow_left arrow_left_from_line
    arrow_left_to_line arrow_right arrow_right_from_line arrow_right_to_line arrow_up_left arrow_up_narrow_wide arrow_up_right
    arrow_up_wide_narrow between_horizontal_end between_horizontal_start calendar_arrow_left calendar_arrow_right
    calendar_chevrons_left calendar_chevrons_right chevron_first chevron_last chevron_left chevron_right chevrons_left
    chevrons_right circle_arrow_down_left_exit circle_arrow_down_right_exit circle_arrow_left circle_arrow_right
    circle_arrow_up_left_exit circle_arrow_up_right_exit circle_chevron_left circle_chevron_right circle_chevrons_left
    circle_chevrons_right circle_list clipboard_list clock_arrow_left clock_arrow_right columns_2_plus_left columns_2_plus_right
    corner_down_left corner_down_right corner_left_down corner_left_up corner_right_down corner_right_up corner_up_left
    corner_up_right delete diagram_flow_horizontal external_link file_input file_output file_symlink flag_triangle_left
    flag_triangle_right folder_input folder_output folder_symlink forward gallery_horizontal_end handle_bottom_right
    house_arrow_left house_arrow_right layout_arrow_right layout_list layout_panel_left line_dot_left_horizontal
    line_dot_right_horizontal list list_chevrons_down_up list_chevrons_up_down list_collapse list_end list_indent_decrease
    list_indent_increase list_minus list_plus list_sort_ascending list_sort_descending list_start list_tree list_x list_x_corner
    log_in log_out logs mail_send margin_left margin_right message_circle_reply message_square_reply message_square_share milestone
    move_down_left move_down_right move_left move_right move_up_left move_up_right package_arrow_bend_up_left panel_left
    panel_left_close panel_left_dashed panel_left_open panel_right panel_right_close panel_right_dashed panel_right_open
    panels_left_bottom panels_right_bottom panels_top_left phone_forwarded phone_incoming phone_missed phone_outgoing redo redo_2
    redo_dot reply reply_all route_arrow_right send send_horizontal shield_arrow_right_enter square_arrow_down_left
    square_arrow_down_left_enter square_arrow_down_left_exit square_arrow_down_right square_arrow_down_right_enter
    square_arrow_down_right_exit square_arrow_left square_arrow_left_enter square_arrow_left_exit square_arrow_right
    square_arrow_right_enter square_arrow_right_exit square_arrow_up_left square_arrow_up_left_enter square_arrow_up_left_exit
    square_arrow_up_right square_arrow_up_right_enter square_arrow_up_right_exit square_chevron_left square_chevron_right
    square_chevrons_left square_chevrons_right square_list square_padding_left square_padding_right square_text_align_bottom_left
    square_text_align_bottom_right square_text_align_middle_left square_text_align_middle_right square_text_align_top_left
    square_text_align_top_right stairs_arrow_down_left stairs_arrow_up_right table_of_contents text_align_end text_align_justify_end
    text_align_justify_start text_align_start text_cursor_input text_initial text_quote text_wrap toggle_left toggle_right
    trending_down trending_up trending_up_down undo undo_2 undo_dot user_round_arrow_left volume volume_1 volume_2 volume_off
    volume_x
    """.split()
)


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


def main():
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
    for name, shapes in sorted(nodes.items()):
        path = "".join(shape(tag, attributes) for tag, attributes, *_ in shapes)
        path = re.sub(r"\s+", " ", path).strip()
        ident = identifier(name)
        about = ", ".join(tags.get(name, [])[:8])
        also = ", ".join(n.replace("-", "_") for n in other_names.get(name, []))
        lines.append(f"  /// {about}{'; ' if about and also else ''}{f'formerly {also}' if also else ''}")
        lines.append(f'  const {ident}: IconData = IconData("{name}", path: "{path}"{', mirrored: true' if ident in MIRRORED else ''})')
    lines.append("}")
    out.write_text("\n".join(lines) + "\n")
    print(f"{len(nodes)} icons, {out.stat().st_size} bytes")


main()
