#!/usr/bin/env python3
"""Makes the small fonts in tests/fonts, for scripts and glyph formats that the bundled fonts don't have.

    pip install fonttools brotli
    python3 -I tools/subset_test_fonts.py SOURCE_DIR tests/fonts

SOURCE_DIR holds, from https://github.com/google/fonts/tree/main/ofl, NotoSansArabic.ttf, NotoSansHebrew.ttf,
NotoSansDevanagari.ttf, Amiri-Regular.ttf and Noto-COLRv1.ttf (notocoloremoji), and NotoColorEmoji.ttf with bitmaps,
from the Debian package fonts-noto-color-emoji, and NotoSansCJKjp-Regular.otf from
https://github.com/notofonts/noto-cjk/tree/main/Sans/OTF/Japanese. All are under the SIL Open Font License. Names of files
after the two directories limit it to those.
"""

import os
import sys

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

EMOJI = "😀👍❤👩👧\u200d\ufe0f\U0001f3fd"
# Brackets, quotation marks and dots, and a few characters to stand around them.
CJK = "東京水国あいアー!?Aaxy0139 .,()[]{}…·‧・\u3000、。，．：；！？‘’“”「」『』（）〔〕［］｛｝｟｠〈〉《》【】〖〗〘〙〚〛〝〞〟"
FONTS = {
    "NotoSansArabic.ttf": ("arabic.ttf", [*range(0x620, 0x653), *range(0x660, 0x66A), 0x60C, 0x61F, 0x20, 0x200C, 0x200D]),
    "NotoSansHebrew.ttf": ("hebrew.ttf", [*range(0x5B0, 0x5EB), 0x20, 0x28, 0x29]),
    "NotoSansDevanagari.ttf": ("devanagari.ttf", [ord(c) for c in "हिन्दीक्षरनमस्ते ।"]),
    "Amiri-Regular.ttf": ("ligatures.ttf", [ord(c) for c in "fixo- "]),
    "Noto-COLRv1.ttf": ("emoji-colr.ttf", [ord(c) for c in EMOJI]),
    "NotoColorEmoji.ttf": ("emoji-cbdt.ttf", [ord(c) for c in "😀👍\U0001f3fd"]),
    "NotoSansCJKjp-Regular.otf": ("cjk.otf", [ord(c) for c in CJK]),
}


def main():
    source, target, *only = sys.argv[1:]
    for file, (name, chars) in FONTS.items():
        if only and file not in only:
            continue
        font = TTFont(os.path.join(source, file), recalcTimestamp=False)
        if "fvar" in font:
            font = instancer.instantiateVariableFont(font, {a.axisTag: a.defaultValue for a in font["fvar"].axes})
        options = subset.Options()
        options.layout_features = ["*"]
        options.hinting = False
        options.glyph_names = False
        options.notdef_outline = True
        options.name_IDs = [0, 1, 2, 4, 6, 13, 14]
        options.name_languages = [0x409]
        options.drop_tables += ["DSIG", "gasp", "prep", "STAT", "SVG "]
        sub = subset.Subsetter(options)
        sub.populate(unicodes=chars)
        sub.subset(font)
        path = os.path.join(target, name)
        font.save(path)
        print(f"{name}: {os.path.getsize(path)} bytes, {font['maxp'].numGlyphs} glyphs")


main()
