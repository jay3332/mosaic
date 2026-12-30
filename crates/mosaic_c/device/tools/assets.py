#!/usr/bin/env python3
"""Draws the letters and icons of a program ahead of time, as C for assets.h.

    assets.py PROGRAM.c OUT.c --font 14:400=all --font 52:680=-0123456789 --icons 16

The icons are those that the C of the program has. A font names its size, its weight and its characters: `all` is ASCII and every
character in the texts of the program. Needs Pillow with FreeType.
"""
import argparse
import math
import re
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

FONT = Path(__file__).resolve().parents[4] / "assets/fonts/Inter.ttf"
FINE = 8  # pixels of a drawing for each pixel of the result, in both directions


def packed(rows):
    """Rows of 0 to 15, two in a byte."""
    out = bytearray()
    for row in rows:
        row = row + [0] * (len(row) % 2)
        out += bytes(a << 4 | b for a, b in zip(row[::2], row[1::2]))
    return out


def shrink(image):
    return image.resize((image.width // FINE, image.height // FINE), Image.BOX)


def rows_of(image):
    data = list(image.getdata())
    return [[(v * 15 + 127) // 255 for v in data[y * image.width:(y + 1) * image.width]] for y in range(image.height)]


def draw_font(size, weight, chars):
    font = ImageFont.truetype(str(FONT), size * FINE, layout_engine=ImageFont.Layout.BASIC)
    font.set_variation_by_axes([min(max(size, 14), 32), weight])
    ascent, descent = font.getmetrics()
    glyphs, bits = [], bytearray()
    for char in ["\0", *sorted(set(chars))]:
        if char == "\0":  # for what isn't there: a box
            box, advance = (FINE, -size * FINE * 7 // 10, size * FINE // 2, 0), size * FINE * 6 // 10
        else:
            box, advance = font.getbbox(char, anchor="ls"), font.getlength(char)
        x0, y0 = math.floor(box[0] / FINE), math.floor(box[1] / FINE)
        width, height = math.ceil(box[2] / FINE) - x0, math.ceil(box[3] / FINE) - y0
        if char.isspace() or width <= 0 or height <= 0:
            x0 = y0 = width = height = 0
        bits += bytes(-len(bits) % 4)
        at = len(bits) // 4
        if width:
            image = Image.new("L", (width * FINE, height * FINE))
            draw = ImageDraw.Draw(image)
            if char == "\0":
                draw.rectangle((0, 0, image.width - 1, image.height - 1), outline=255, width=FINE)
            else:
                draw.text((-x0 * FINE, -y0 * FINE), char, 255, font, anchor="ls")
            bits += packed(rows_of(shrink(image)))
        glyphs.append((ord(char), at, round(advance * 64 / FINE), x0, y0, width, height))
    return round(ascent * 64 / FINE), round(descent * 64 / FINE), glyphs, bits


NUMBER = re.compile(r"[-+]?(?:\d*\.\d+|\d+)(?:e[-+]?\d+)?")


def arc(p, rx, ry, turn, large, sweep, q):
    """Points on an arc of SVG, by appendix F.6 of its specification."""
    if not rx or not ry or p == q:
        return [q]
    c, s = math.cos(math.radians(turn)), math.sin(math.radians(turn))
    dx, dy = (p[0] - q[0]) / 2, (p[1] - q[1]) / 2
    x, y = c * dx + s * dy, c * dy - s * dx
    grow = math.sqrt(max(1, (x / rx) ** 2 + (y / ry) ** 2))
    rx, ry = rx * grow, ry * grow
    k = math.sqrt(max(0, (rx * ry) ** 2 / ((rx * y) ** 2 + (ry * x) ** 2) - 1)) * (-1 if large == sweep else 1)
    cx, cy = k * rx * y / ry, -k * ry * x / rx
    from_, to = math.atan2((y - cy) / ry, (x - cx) / rx), math.atan2((-y - cy) / ry, (-x - cx) / rx)
    if sweep and to < from_:
        to += 2 * math.pi
    if not sweep and to > from_:
        to -= 2 * math.pi
    mx, my = c * cx - s * cy + (p[0] + q[0]) / 2, s * cx + c * cy + (p[1] + q[1]) / 2
    out = []
    for i in range(1, 25):
        a = from_ + (to - from_) * i / 24
        out.append((mx + c * rx * math.cos(a) - s * ry * math.sin(a), my + s * rx * math.cos(a) + c * ry * math.sin(a)))
    return out


def lines_of(path):
    """The strokes of a path as lists of points."""
    strokes, at, start, last = [], (0, 0), (0, 0), None
    for command, rest in re.findall(r"([MmLlHhVvCcSsQqAaZz])([^MmLlHhVvCcSsQqAaZz]*)", path):
        kind, is_relative = command.upper(), command.islower()
        if kind == "A":  # its two flags may stand without spaces
            numbers = []
            while rest.strip(" ,"):
                for i in range(7):
                    rest = rest.lstrip(" ,")
                    found = re.match("[01]", rest) if i in (3, 4) else NUMBER.match(rest)
                    numbers.append(float(found[0]))
                    rest = rest[found.end():]
        else:
            numbers = [float(n) for n in NUMBER.findall(rest)]
        if kind == "Z":
            strokes[-1].append(start)
            at = start
            continue
        size = {"M": 2, "L": 2, "H": 1, "V": 1, "C": 6, "S": 4, "Q": 4, "A": 7}[kind]
        for i in range(0, len(numbers), size):
            n = numbers[i:i + size]
            o = at if is_relative else (0, 0)
            if kind == "H":
                points = [(n[0] + o[0], at[1])]
            elif kind == "V":
                points = [(at[0], n[0] + o[1])]
            elif kind == "A":
                points = arc(at, n[0], n[1], n[2], n[3] != 0, n[4] != 0, (n[5] + o[0], n[6] + o[1]))
            else:
                points = [(x + o[0], y + o[1]) for x, y in zip(n[::2], n[1::2])]
            if kind in "CSQ":
                if kind == "S":
                    points.insert(0, (2 * at[0] - last[0], 2 * at[1] - last[1]) if last else at)
                last = points[-2]
                control = [at, *points]
                points = []
                for k in range(1, 17):
                    level = control
                    while len(level) > 1:
                        level = [(a[0] + (b[0] - a[0]) * k / 16, a[1] + (b[1] - a[1]) * k / 16) for a, b in zip(level, level[1:])]
                    points += level
            else:
                last = None
            if kind == "M" and i == 0:
                start = points[0]
                strokes.append([start])
            else:
                strokes[-1] += points
            at = points[-1]
    return strokes


def draw_icon(path, view, stroke, size):
    scale = size * FINE / view
    image = Image.new("L", (size * FINE, size * FINE))
    draw = ImageDraw.Draw(image)
    wide = stroke * scale
    for points in lines_of(path):
        points = [(x * scale, y * scale) for x, y in points]
        for a, b in zip(points, points[1:]):
            draw.line((a, b), 255, round(wide))
        for x, y in points:
            draw.ellipse((x - wide / 2, y - wide / 2, x + wide / 2, y + wide / 2), 255)
    return packed(rows_of(shrink(image)))


def path_hash(text):
    h = 2166136261
    for b in text.encode():
        h = (h ^ b) * 16777619 & 0xFFFFFFFF
    return h


def numbers(values, per_line=24):
    values = [str(v) for v in values]
    return "\n".join("  " + ", ".join(values[i:i + per_line]) + "," for i in range(0, len(values), per_line))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("program", type=Path)
    parser.add_argument("out", type=Path)
    parser.add_argument("--font", action="append", default=[])
    parser.add_argument("--icons", type=int, action="append", default=[])
    args = parser.parse_args()
    code = args.program.read_text()
    literals = {n: bytes(t, "utf-8").decode("unicode_escape").encode("latin-1").decode("utf-8")
                for n, t in re.findall(r'MOS_LITERAL\((\w+), \d+, \d+, "((?:[^"\\]|\\.)*)"\)', code)}
    everything = {chr(c) for c in range(32, 127)} | {"…"} | {c for t in literals.values() for c in t if "\u00a0" <= c < "\u2e80"}
    out = ['// Made by tools/assets.py.', '#include "assets.h"', ""]
    fonts, icons = [], []
    for font in args.font:
        name, chars = font.split("=", 1)
        size, weight = map(int, name.split(":"))
        ascent, descent, glyphs, bits = draw_font(size, weight, everything if chars == "all" else chars)
        assert len(bits) < 65536 * 4, "a font has at most 256 kB"
        name = f"font_{size}_{weight}"
        out += [f"static const uint16_t {name}_codes[] = {{", numbers([g[0] for g in glyphs]), "};"]
        out += [f"static const mcu_glyph {name}_glyphs[] = {{", numbers(["{%d, %d, %d, %d, %d, %d}" % g[1:] for g in glyphs], 6), "};"]
        out += [f"static const uint8_t {name}_bits[] = {{", numbers(bits), "};"]
        fonts.append(f"  {{{size * 64}, {weight}, {len(glyphs)}, {(path_hash('system') << 2) & 255}, {ascent}, {descent}, {name}_codes, {name}_glyphs, {name}_bits}},")
    found = re.findall(r"IconData \w+ = \{MOS_STR\(\w+\), ([\d.]+), MOS_STR\((\w+)\), ([\d.]+)", code)
    for view, path, stroke in sorted(set(found), key=lambda x: x[1]):
        for size in args.icons:
            name = f"icon_{len(icons)}"
            out += [f"static const uint8_t {name}[] = {{", numbers(draw_icon(literals[path], float(view), float(stroke), size)), "};"]
            icons.append(f"  {{{path_hash(literals[path])}u, {size}, {name}}}, // {literals[path]}")
    corners = [16 * r - int(2 * math.sqrt(64 * r * r - (8 * (r - y) - 2 * i - 1) ** 2)) for r in range(1, 17) for y in range(r) for i in range(4)]
    out += ["const uint8_t mcu_corners[] = {", numbers(corners), "};"]
    out += ["const mcu_font mcu_fonts[] = {", *fonts, "};", "const mcu_icon mcu_icons[] = {", *(icons or ["  {0, 0, 0},"]), "};"]
    out += [f"const uint16_t mcu_font_count = {len(fonts)}, mcu_icon_count = {len(icons)};", ""]
    args.out.write_text("\n".join(out))


main()
