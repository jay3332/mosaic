# The first picture of 1,000 rows

Status: ready
Updated: 2026-12-25 13:02 UTC
Paths: `crates/mosaic_text`; measured only: `crates/mosaic_layout`, `crates/mosaic_scene`

On [the third machine](machine-3.md), a container with 4 cores where other tests run. So this counts instructions with valgrind, and measures times only beside each other. The numbers of the Mac are still missing.

## Done

**Texts in many fonts of systems take a quarter to two thirds of the instructions.** Most text is put together from the widths and the kerning of its letters, without the shaper. That was left out for every font that has the table `kern` for older programs, and for every font with a feature that is always on in any script. Now both are asked only for the script that the shaper takes for this text: Latin, or signs and digits alone. Instructions for each new text of a few words:

| Font | Before | Now |
| --- | --- | --- |
| Liberation Sans | 16,723 | 4,293 |
| DejaVu Sans | 9,116 | 5,704 |
| FreeSans | 9,403 | 6,094 |
| Inter, which is bundled | 5,220 | 5,243 |
| Carlito | 5,843 | 5,863 |
| JetBrains Mono | 4,261 | 4,283 |

The last three went this way already, and pay about 22 instructions, 0.4%, for the question. No result has changed: see below.

**Where the time of 1,000 rows goes.** They take 5.5 ms here at best, at a scale of 1, with a new window and its first picture. The goal is 5 ms. The empty window is 0.3 ms of that. It is 57 million instructions; the board says 49, from an older state. This branch changes nothing about it, because the rows are in Inter. In shares of the instructions:

| Part | Share |
| --- | --- |
| What a view shows: texts, their natural widths | 21%, of that shaping and widths 16% |
| Creating the rows | 16% |
| Painting | 14% |
| Reserving and freeing memory, inside of the others | 14% |
| Styles | 13% |

A row of five views takes 24 reservations of memory. I found nothing in this list that is done for each row and could be done once: fonts, plans for shaping, words and styles are kept already. What I found beyond that saves 1% to 2% each: slots and short lists of children inside of the node, a faster search for the glyph of a character, and a place that is worked out twice. I did none of these, because each makes the code harder to read for about a tenth of a millisecond or less.

**Scrolling** is far below a frame: 0.25 ms for 40 px in a list of 10,000 views or in a lazy one with 1,000,000 rows, and 0.5 to 0.9 ms for a jump to other rows, at a scale of 1.

## How it was tested

| Command | Result |
| --- | --- |
| `cargo test -p mosaic_text -p mosaic_layout -p mosaic_scene` | All pass, with the random tests that compare with shaping each run at once |
| `cargo clippy -p mosaic_text --all-targets --no-deps -- -D warnings`, `cargo fmt -p mosaic_text --check` | Nothing |
| `speed` with `hash`, before and after: 60,000 texts of words and 60,000 with signs, sizes and other scripts, in each of 14 fonts | The same glyphs, places and lines |

Two new tests change the tables of Inter: `kern` beside the newer kerning, `kern` where the newer table has no kerning, `kern` alone, kerning for Latin alone as in Liberation Sans, and a feature that is always on for text without letters as in DejaVu Sans. Each compares with the shaper.

Counted with `valgrind --tool=callgrind`: `speed` in `mosaic_text` with two numbers of texts, so that the start doesn't count, and `bench "create 1,000 rows"` in `mosaic_scene`.

## Questions

None.

## For others

- **The Mac**: `cargo run --release -p mosaic_text --example speed -- 100000 "<font>"` before and after this branch, with the fonts that macOS and Windows bring. Those with Apple's own tables (`morx`, `kerx`) still go through the shaper every time. And `bench` in `mosaic_scene` on a quiet core, for the 5 ms.

## To go on

Nothing is open. If the Mac misses the 5 ms, begin with the reservations of memory: 24 for each row.
