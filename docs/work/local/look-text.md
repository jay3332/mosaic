# A second look at `mosaic_text`
Status: ready
Updated: 2026-12-25 01:55 UTC
Paths: this report, and corrections in `crates/mosaic_text`

On [the fourth machine](machine-4.md).

## Done

I have read all of the crate but its tables, as somebody who wants a program to hang or to stop: with texts, orders of calls, sizes and fonts that nobody expects. Ten mistakes, each corrected with a test that fails without the correction (`tests/strange.rs`, and two in `shape/cells.rs`). Times are from a container with 4 cores and nothing else running, release builds.

### Texts

1. **A long word takes minutes.** A line that ends inside of a word was found by measuring until it is too wide, and this sum was then taken for the width of all that is left. So everything that is left was placed again for each line, and shaped again where letters depend on each other. *See it:* 8,000 times `=` in `font.code` at 100 px took 4.8 s, 32,000 connected Arabic letters 8 s, 128,000 Latin ones 0.5 s, or 5.8 s at width 0. *For people:* a base64 text, a minified file or a line of a log in a text view, and the app doesn't answer any more. Now it is linear: at most 30 ms for all of these.
2. **The same for a word in many styles**, as an editor makes them: 64,000 parts took 470 ms, now 20 ms.
3. **A question between a change and the next layout stops the program.** After `update`, a paragraph still had the lines of its old text. Asking for a caret, a selection, a click or an arrow key then read past the end of the new text, or answered with places in the old one. *See it:* 1,400 of 60,000 random orders of calls. *For people:* typing fast in a field whose text the program changes at the same moment. Now there are no lines until the next layout, and arrow keys, *Home* and *End* go by characters and paragraphs until then. No failure in 1,000,000 of them.
4. **Arrow keys in lines that aren't shown** (`max_lines`) went through the text from the start for each character of a cluster: 16,000 accents took 2.7 s, now 0.4 ms.
5. **In a terminal, a skin tone or a variation selector at the start of a text** was never sent, and in text from the right it stopped the program. Only in terminals that add up widths.

### Fonts

A program may load fonts from the network. In a font, the same bytes can be named as often as it likes, so a small one can ask for a lot.

6. **Names:** one of 450 kB took 5.7 s and 2 GB to register.
7. **Half widths** (`halt`): one of 20 kB took a minute and 7.5 GB as soon as a text had a Chinese bracket.
8. **Rules for letters:** one of 147 kB whose rule turns every glyph into the next one took 88 s at the first letter, one with 30,000 rules 29 s. Without the feature `shaping`, one of 250 kB took more than a minute for one line.
9. **Characters past the last one** in a table stopped programs that check sums.

   All of these have a limit now. I have counted what the rules of 239 real fonts need, among them Roboto, DejaVu, Unifont, WenQuanYi and Material Symbols: the largest takes a tenth of what is allowed.
10. **Directories:** `.fonts` is often a link to the other directory of the user, and all fonts in it were then read twice. Links that lead back multiplied them. After a second `add_directory`, all files of the system were listed again. A pipe named like a font would have blocked the program forever. And a paragraph that goes from one `FontDb` to another showed wrong letters, because both databases could have the same `generation`.

### What held

- **Fonts with random damage:** more than 1,000,000 of them, made of ten fonts, 93% still accepted, each with letters, outlines, color, pictures and carets: no panic, no number that isn't finite, nothing over 8 ms with the shaper. Also: layers that contain themselves, glyphs of glyphs, 0 or 65,535 units per em, a font that turns each glyph into 100, two hundred times over.
- **Orders and numbers:** 1,000,000 random orders of calls, half of them with nonsense: sizes and widths that are negative, infinite or not a number, selections from the end to the start, places far past the end.
- **Weights in motion:** each weight of a font that is used stays, with 4 kB. All 801 of them are 3 MB, so an animation can't fill the memory.
- **Control characters:** a text can't send a command to a terminal, neither with `ESC` nor with its form in one character. There is a test for it now.
- Deep brackets and embeddings, very many short lines, empty parts, cuts inside of emoji.

### What I left as it is

- Thousands of *different* styles in one paragraph are looked up one by one: 16,000 take 90 ms, 64,000 1.3 s. No program has them.
- One letter typed into a single word of 64,000 Arabic letters takes 434 ms, because all of it is shaped again. For 64,000 Latin ones it is 21 ms.

## How it was tested

- **Nothing looks different:** a program with both versions of the crate has laid out 52,000 random texts with 616,000 lines, in all scripts, and compared every number: the same to the last digit. The same for three texts in two looks in each of 239 fonts, and for what `FontDb::system` chooses for seven families.
- **Speed and size:** a mixed text of 2,400 characters takes as long as before (0.3 ms the first time, 14 µs for another width), and a program with it is 1 kB smaller.
- `mosaic_text` with all of its sets of features, `mosaic_scene`, `mosaic_layout` and `mosaic_tui`: all tests pass with the shared branch taken in. `MOSAIC_ROUNDS=20000` for those with random texts.

## Questions

None.

## For others

- For everybody who uses the crate: `Paragraph::lines` is empty after `update` until the next `layout`. `mosaic_scene` already treats it that way.
