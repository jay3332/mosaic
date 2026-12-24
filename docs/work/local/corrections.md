# Corrections
Status: working
Updated: 2026-12-24 23:30 UTC
Paths: `mosaic_ir`, `mosaic_paint`, `mosaic_scene`, `mosaic_interp`, `mosaic_layout`, `mosaic_text`, `mosaic_fuzz`, and in `mosaic_check` only the places that [`hunt-arm64.md`](hunt-arm64.md) names

What the hunt on arm64 found, corrected: one commit for each mistake, with a test that fails without it.

## Done
Nothing yet. The order is that of the report.

### arm64 and x86-64

The same numbers give the same results on both. No difference was found.

Both programs were built from the same source on the Mac, one for each processor, and the one for x86-64 ran through Rosetta:

| What | Numbers | Result |
| --- | --- | --- |
| Layout: place and size of every view, by their bits | 100,000 random trees from 5000000 | 200 of 200 hashes are the same |
| Painter: all pixels, 80 × 64 | 20,000 random pictures from 5000000 | 200 of 200 hashes are the same |
| Text: size of each paragraph, number and place of every glyph, by their bits | 6,000 random paragraphs, each at two widths, with the bundled fonts | 200 of 200 hashes are the same |
| Optimizer, `opt_random` with `release` | 3,000 programs from 5000000 | All pass on both. What the programs give wasn't compared between the two |
| The model against the interpreter | 4,883 programs from 1000000 | All do what the model does except 1003095, with the same message on both: a program without an end, which stops with `turn.endless` after another number of rounds with `release`, as 5021409 does |
| `mosaic_fuzz`, `pure` and `mistakes` | 1,000 each from 5000000 | The whole output is the same, without the times |

Each hash of the first three is made of 500 trees, 100 pictures or 30 paragraphs. The tests that print them were only in a copy outside of the repository, with some of the corrections marked *tried*.

These numbers also ran here on arm64, and on the other machine or through Rosetta:

| What | Result |
| --- | --- |
| Painter, `exact` with `MOSAIC_RANDOM=20000` | The same 8 of 14 tests, the same greatest differences (94, 15.13, 19.92, 12.83, 5.23, 4.15, 3.09, 2.64) and the same number of pixels above 5 |
| The model, 1000000 to 1004882, with the interpreter as it is on the shared branch | The same 18 programs differ |
| Painter, `exact` with 3000 rounds | The same 44 pixels with the same values |
| `opt_random` 1012762, `pure` 1108122, `ui` 1001314 | The same result |

What this doesn't show:
- Rosetta may not offer every instruction that a real x86-64 processor has, so kernels of the painter for newer ones may not have run.
- Both were programs for macOS. Layout, text and pictures as hashes weren't compared with Linux or Windows.
- `ui`, `changed` and `grammar` of `mosaic_fuzz`, the scene and the prover weren't compared.

For about an hour and a half Rosetta started no new programs on this Mac, not even one line that prints something. Later it worked again by itself. Nothing in Mosaic caused that, as far as I can tell.

## How it was tested

## Questions
None.

## For others
Nothing yet.
