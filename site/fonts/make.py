#!/usr/bin/env python3
"""Makes the font files of the site smaller: only the characters that the pages have, and only the weights that they use.

    pip install fonttools brotli
    python3 site/fonts/make.py

It takes the fonts from the repository of Google Fonts. All three are under the SIL Open Font License, which is beside them.
"""

import io
import urllib.request
from pathlib import Path
from urllib.parse import quote

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

SOURCE = 'https://raw.githubusercontent.com/google/fonts/main/ofl/'
HERE = Path(__file__).parent
ASCII = ''.join(map(chr, range(0x20, 0x7F)))
LETTERS = 'ßáãäåçéêíñóöøüÄÖÜÉ'


def make(name, path, characters, features, limits=None):
    folder = path.split('/')[0]
    with urllib.request.urlopen(SOURCE + quote(path)) as answer:
        font = TTFont(io.BytesIO(answer.read()))
    if limits:
        font = instancer.instantiateVariableFont(font, limits)
        data = io.BytesIO()
        font.save(data)
        font = TTFont(io.BytesIO(data.getvalue()))
    options = subset.Options()
    options.layout_features = features
    options.hinting = False
    options.name_IDs = [0, 1, 2, 13, 14]
    options.notdef_outline = True
    subsetter = subset.Subsetter(options)
    subsetter.populate(unicodes=[ord(c) for c in characters])
    subsetter.subset(font)
    font.flavor = 'woff2'
    font.save(HERE / f'{name}.woff2')
    with urllib.request.urlopen(f'{SOURCE}{folder}/OFL.txt') as answer:
        (HERE / f'{name}-OFL.txt').write_bytes(answer.read())
    print(name, (HERE / f'{name}.woff2').stat().st_size)


make('familjen', 'familjengrotesk/FamiljenGrotesk[wght].ttf', ASCII + LETTERS + '\u00a0‘’“”–—…·×÷©°²³•−←↑→↓', ['kern', 'mark', 'tnum', 'ccmp', 'locl'])
make('redditmono', 'redditmono/RedditMono[wght].ttf', ASCII + LETTERS + '\u00a0…“”·×°•€←↑→↓', ['ccmp'], {'wght': (400, 700)})
# Formulas have slanted letters, which are characters of their own.
slanted = ''.join(map(chr, range(0x1D434, 0x1D468))) + 'ℎ𝛤𝛥𝛼𝛽𝜋𝜌𝜎𝜏'
make('math', 'stixtwomath/STIXTwoMath-Regular.ttf', ASCII + slanted + '\u00a0¬·×ΓΔαβπρστ…′″↦⇐⇒⇓⇝∀∃∈∉−∧∨∩∪∼≃≅≠≤≥⊆⊕⊢⊣⊨⋀⌊⌋⌈⌉⟨⟩⟶⩽∞∅√₀₁₂₃₄₅₆₇₈₉₊₋⁰¹²³⁴⁵⁶⁷⁸⁹⁻', [])
