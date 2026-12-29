#!/usr/bin/env python3
"""Makes the fixed shaders for Vulkan: the texts that mosaic_gpu and mosaic_3d have for OpenGL become SPIR-V, packed into
one file for each of them, and one for the tests.

    python3 ci/spirv.py <folder>            writes the files
    python3 ci/spirv.py --check <folder>    only compares them

The folder has the tools `glslang`, `spirv-opt` and `spirv-val`, for example `x86_64/bin` in the SDK of Vulkan. The files
come from version 1.4.370; others may write different words for the same.

The files are in the repository, because most who build Mosaic don't have these tools. They begin with a hash of the
texts and of this program, and a test in each crate says when it isn't right any more. Then run this again.

A module of SPIR-V has five words before its instructions, of which only the number of its names changes. Each
instruction becomes a few bytes, since most of its words are names that were made shortly before. What the modules have
in common is only there once. Together that makes them seven times smaller. `crates/mosaic_gpu/src/vulkan/packed.rs`
unpacks them, and says how. Needs Python 3.8 and nothing else.
"""

import argparse
import re
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

# What stands before each text. The device gives the numbers and the textures these places.
BOTH = """#version 450
layout(set=0,binding=0,std140) uniform Numbers{vec4 target;vec4 u[16];};
layout(set=0,binding=1) uniform sampler2D t0;
layout(set=0,binding=2) uniform sampler2D t1;
layout(set=0,binding=3) uniform sampler2D t2;
layout(set=0,binding=4) uniform sampler2D t3;
layout(set=0,binding=5) uniform sampler2D t4;
"""
HELP = {
    "vert": """#define gl_VertexID gl_VertexIndex
#define gl_InstanceID gl_InstanceIndex
out gl_PerVertex{vec4 gl_Position;};
vec4 place(vec2 p){return vec4(p.x*target.x-1.,1.-p.y*target.y,0.,1.);}
""",
    "frag": "vec2 pixel(){return gl_FragCoord.xy;}\n",
}

# The steps of the optimizer that make modules smaller. The usual ones put functions into others and make them larger, and
# drivers do that themselves.
STEPS = """
    --preserve-interface --strip-debug --eliminate-dead-functions --convert-local-access-chains --eliminate-local-single-block
    --eliminate-local-single-store --eliminate-dead-code-aggressive --ssa-rewrite --local-redundancy-elimination
    --eliminate-dead-code-aggressive --merge-blocks --compact-ids
""".split()


class Module:
    """One part of a shader: the files with its text, what is defined, whether nobody reads what it gives, and which of its
    attributes are whole numbers of 16 bits. OpenGL turns these into numbers with a point on their way to the shader. Not
    every card can do that with Vulkan, so the shader does it."""

    def __init__(self, texts, defined="", unread=False, short=""):
        self.texts, self.defined, self.unread, self.short = texts.split(), defined, unread, short.split()


SURFACE = "shade.glsl shadow.glsl scene.frag"
# The file, the folder with the texts, and the modules in their order, which `renderer.rs` and `mosaic_3d` know. The first
# vertex shader in front of a fragment shader is the one that gives it what it reads.
FILES = [
    (
        "crates/mosaic_gpu/src/shaders",
        [
            Module("quad.vert", short="area"),
            Module("quad.frag"),
            Module("quad.frag", "BEHIND"),
            Module("blur.vert"),
            Module("blur.frag"),
        ],
    ),
    (
        "crates/mosaic_3d/src/gpu",
        [
            Module("scene.vert", short="normal tangent color"),
            Module(SURFACE),
            Module(SURFACE, "SOLID"),
            Module(SURFACE, "HOLES SOLID"),
            Module(SURFACE, "TINT"),
            Module(SURFACE, "SHADOW"),
            Module(SURFACE, "FADING"),
            Module(SURFACE, "HOLES FADING"),
            # Without a fragment shader. What casts shadows and has no holes only needs its depths.
            Module("caster.vert", short="color", unread=True),
            Module("caster.vert", short="color"),
            # And with holes, there still is nothing that takes a color.
            Module("caster.frag", "HOLES", unread=True),
            Module("behind.vert"),
            Module("shade.glsl behind.frag"),
        ],
    ),
    (
        "crates/mosaic_gpu/tests/shaders",
        [
            Module("space.vert"),
            Module("space.frag"),
            Module("full.vert"),
            Module("full.frag"),
            Module("full.vert", unread=True),
            Module("sign.frag"),
            Module("sides.vert"),
            Module("sides.frag"),
            Module("shapes.vert"),
            Module("shapes.frag"),
        ],
    ),
]
NAME = "packed.spv"


def run(*command):
    done = subprocess.run([str(word) for word in command], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    if done.returncode:
        sys.exit(f"{' '.join(map(str, command))}\n{done.stdout}")


def with_places(text, part, places, module):
    """Gives a number to everything that goes from one part of a shader to the next. The fragment shader finds that of the
    vertex shader in `places` by its name."""
    out = []
    for line in text.split("\n"):
        code = line.split("//")[0].rstrip()
        attribute = re.fullmatch(r"layout\(location *= *(\d+)\) in (\w+) (\w+);", code)
        value = re.fullmatch(r"((?:flat |centroid )?)(in|out) (\w+) (\w+);", code)
        if attribute and attribute[3] in module.short:
            place, kind, name = attribute.groups()
            code = f"layout(location={place}) in i{kind} {name}_;\n#define {name} {kind}({name}_)"
        elif value and module.unread and value[2] == "out":
            code = f"{value[3]} {value[4]};"
        elif value and part == "frag" and value[2] == "out":
            code = f"layout(location=0) {code}"
        elif value:
            number = places[value[4]] if part == "frag" else places.setdefault(value[4], len(places))
            code = f"layout(location={number}) {code}"
        out.append(code)
    return "\n".join(out)


def compiled(tools, folder, modules):
    """The words of each module."""
    out, places = [], {}
    for module in modules:
        part = module.texts[-1].split(".")[1]
        text = "".join((ROOT / folder / name).read_text(encoding="utf-8") for name in module.texts)
        if part == "vert":
            places = {}
        defined = "".join(f"#define {name}\n" for name in module.defined.split())
        text = BOTH + HELP[part] + defined + with_places(text, part, places, module)
        with tempfile.TemporaryDirectory() as place:
            source, made, small = (Path(place) / name for name in (f"it.{part}", "made.spv", "small.spv"))
            source.write_text(text, encoding="utf-8")
            run(tools / "glslang", "-V", "--target-env", "vulkan1.1", "-S", part, "-o", made, source)
            run(tools / "spirv-opt", *STEPS, made, "-o", small)
            run(tools / "spirv-val", "--target-env", "vulkan1.1", small)
            data = small.read_bytes()
        out.append(struct.unpack(f"<{len(data) // 4}I", data))
    return out


def number(value):
    """Seven bits in each byte, the lowest first. The highest bit says that there are more."""
    out = bytearray()
    while value > 127:
        out.append(value & 127 | 128)
        value >>= 7
    out.append(value)
    return bytes(out)


def packed(words):
    """A module as bytes: how many words its instructions have, how many names there are, and the instructions.

    Each begins with 8 * its number + how many words it has, or 7 and then how many if there are more. A word is twice its
    value, or twice the distance to the last new name and one, whichever is shorter.
    """
    assert words[:2] == (0x07230203, 0x00010300), "it isn't SPIR-V 1.3"
    names = words[3]
    out = bytearray(number(len(words) - 5) + number(names))
    at, last = 5, 0
    while at < len(words):
        count, operation = words[at] >> 16, words[at] & 0xFFFF
        out += number(operation << 3 | min(count, 7))
        if count > 6:
            out += number(count)
        operands = words[at + 1 : at + count]
        for word in operands:
            far = (last - word) & 0xFFFFFFFF
            # Distances below zero get the odd numbers.
            far = far * 2 if far < 1 << 31 else ((1 << 32) - far) * 2 - 1
            out += min(number(word * 2), number(far * 2 + 1), key=len)
        for word in operands:
            # New names count up. Two may be skipped, where a type is new, too.
            if word < names and last < word < last + 3:
                last = word
        at += count
    return bytes(out)


def together(data):
    """The bytes without those that were there before: how many are new, these, and then how many to repeat, less 4, and how
    far back they are, again and again until all are there."""
    seen, out = {}, bytearray(number(len(data)))
    at = new = 0

    def longest(at):
        length, back, best = 0, 0, 0
        for start in reversed(seen.get(data[at : at + 4], [])[-256:]):
            some = 4
            while at + some < len(data) and data[start + some] == data[at + some]:
                some += 1
            spared = some - len(number(at - start))
            if spared > best:
                length, back, best = some, at - start, spared
        return length, back

    def note(at):
        if at + 4 <= len(data):
            seen.setdefault(data[at : at + 4], []).append(at)

    while at < len(data):
        length, back = longest(at)
        note(at)
        # One byte later there may be more to repeat.
        if not length or longest(at + 1)[0] > length + 1:
            at += 1
            continue
        out += number(at - new) + data[new:at] + number(length - 4) + number(back)
        for other in range(at + 1, at + length):
            note(other)
        at += length
        new = at
    if new < len(data):
        out += number(len(data) - new) + data[new:]
    return bytes(out)


def hashed(folder, modules):
    """The hash FNV-1a of this program and the texts, in the order in which they are first used."""
    texts = [Path(__file__)] + [ROOT / folder / name for name in dict.fromkeys(name for m in modules for name in m.texts)]
    value = 0xCBF29CE484222325
    for text in texts:
        for byte in text.read_bytes().replace(b"\r\n", b"\n"):
            value = (value ^ byte) * 0x100000001B3 & 0xFFFFFFFFFFFFFFFF
    return struct.pack("<Q", value)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("tools", type=Path, help="the folder with glslang, spirv-opt and spirv-val")
    parser.add_argument("--check", action="store_true", help="write nothing, and fail if a file isn't right")
    asked = parser.parse_args()
    wrong = []
    for folder, modules in FILES:
        words = compiled(asked.tools, folder, modules)
        data = hashed(folder, modules) + together(b"".join(map(packed, words)))
        place = ROOT / folder / NAME
        print(f"{folder}/{NAME}: {len(words)} modules, {sum(map(len, words)) * 4} bytes, {len(data)} packed")
        if not asked.check:
            place.write_bytes(data)
        elif not place.exists() or place.read_bytes() != data:
            wrong.append(f"{folder}/{NAME}")
    if wrong:
        sys.exit("not what the texts give: " + ", ".join(wrong))


if __name__ == "__main__":
    main()
