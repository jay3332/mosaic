#!/usr/bin/env python3
"""Makes the bundled fonts in assets/fonts from the full ones.

    pip install fonttools brotli
    python3 -I tools/subset_fonts.py SOURCE_DIR ../../assets/fonts

SOURCE_DIR holds the variable fonts from https://github.com/google/fonts/tree/main/ofl, renamed as in FONTS. The bundled
ones work as well, for a change that only takes something away.
Every variation axis is kept. The .ttf files are for our own renderer, the .woff2 files for browsers.
"""

import os
import sys

from fontTools import subset
from fontTools.ttLib import TTFont

FONTS = {
    "Inter.ttf": "Inter",
    "Inter-Italic.ttf": "Inter-Italic",
    "JetBrainsMono.ttf": "JetBrainsMono",
    "JetBrainsMono-Italic.ttf": "JetBrainsMono-Italic",
}

RANGES = [
    (0x0000, 0x024F),  # Latin, Latin Extended-A and -B
    # Letters of Azerbaijani, Hausa, Ewe, Twi and other African languages, from the phonetic block.
    *((c, c) for c in (0x0253, 0x0254, 0x0256, 0x0257, 0x0259, 0x025B, 0x0260, 0x0263, 0x0268, 0x0269, 0x0272)),
    *((c, c) for c in (0x0275, 0x0280, 0x0283, 0x0289, 0x028A, 0x028B, 0x0292, 0x0294)),
    (0x02B0, 0x036F),  # Modifier letters, combining marks
    (0x0370, 0x052F),  # Greek, Cyrillic
    (0x1E00, 0x1FFF),  # Latin Extended Additional, Greek Extended
    (0x2000, 0x20CF),  # Punctuation, superscripts and subscripts, currency
    (0x2100, 0x218F),  # Letterlike symbols, number forms
    (0x2190, 0x22FF),  # Arrows, mathematics
    (0x2300, 0x23FF),  # Technical symbols, among them the keys of a keyboard
    (0x2500, 0x25FF),  # Box drawing, blocks, geometric shapes
    (0x2600, 0x27FF),  # Symbols, check marks and crosses, long arrows
    (0xFB00, 0xFB06),  # Ligatures
    (0xFEFF, 0xFEFF),
    (0xFFFC, 0xFFFD),
]

# What a shaper applies by itself, and equal-width digits.
FEATURES = "abvm blwm calt ccmp clig curs kern liga locl mark mkmk rclt rlig rvrn tnum zero".split()


def without_replacements(font):
    """Takes out what draws other characters than those that were written: an arrow for `->`, and `5×5` for `5x5`.

    What stays in `calt` only moves signs to the height of the capitals and digits beside them, as the colon in 12:30.
    """
    table = font["GSUB"].table
    lookups = table.LookupList.Lookup
    letter = font.getBestCmap()[ord("x")]

    def parts(lookup):
        return [getattr(part, "ExtSubTable", part) for part in lookup.SubTable]

    def joins(lookup):
        """Whether it makes one sign out of several, by itself or with another lookup."""
        return any(
            hasattr(part, "ligatures") or any(joins(lookups[rule.LookupListIndex]) for rule in rules(part))
            for part in parts(lookup)
        )

    def rules(part):
        return getattr(part, "SubstLookupRecord", [])

    for record in table.FeatureList.FeatureRecord:
        if record.FeatureTag != "calt":
            continue
        feature = record.Feature
        feature.LookupListIndex = [i for i in feature.LookupListIndex if not joins(lookups[i])]
        feature.LookupCount = len(feature.LookupListIndex)
        for i in feature.LookupListIndex:
            lookup = lookups[i]
            stays = [not any(letter in glyphs.glyphs for glyphs in part.InputCoverage) for part in parts(lookup)]
            lookup.SubTable = [part for part, stay in zip(lookup.SubTable, stays) if stay]
            lookup.SubTableCount = len(lookup.SubTable)


def main():
    source, target = sys.argv[1:]
    for file, name in FONTS.items():
        options = subset.Options()
        options.layout_features = FEATURES
        options.hinting = False
        options.glyph_names = False
        options.notdef_outline = True
        options.name_IDs = [0, 1, 2, 3, 4, 5, 6, 13, 14, 16, 17, 25]
        options.name_languages = [0x409]
        options.drop_tables += ["DSIG", "gasp", "prep"]
        font = TTFont(os.path.join(source, file), recalcTimestamp=False)
        if name.startswith("Inter"):
            without_replacements(font)
        sub = subset.Subsetter(options)
        sub.populate(unicodes=[c for lo, hi in RANGES for c in range(lo, hi + 1)])
        sub.subset(font)
        # The runtime reads metrics from hhea and OS/2 only; names of variations are not shown to people.
        for flavor, ext in ((None, "ttf"), ("woff2", "woff2")):
            font.flavor = flavor
            path = os.path.join(target, f"{name}.{ext}")
            font.save(path)
            print(f"{path}: {os.path.getsize(path)} bytes, {len(font.getGlyphOrder())} glyphs")


main()
