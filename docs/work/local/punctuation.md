# Chinese and Japanese punctuation
Status: working
Updated: 2026-12-25 00:14 UTC
Paths: as on the board

## Done

- **The rule** is section 12.3 of the specification: which signs open, close or stand in the middle, which one gets half as wide next to which, and that the last sign of a line does if the line doesn't fit otherwise.
- **`mosaic_text` follows it.** With the feature `halt` of the font, or without: then a sign loses its empty side, up to half of its width. That matters for the Chinese fonts of macOS, because PingFang and Songti have no `halt`. `chws` isn't needed, since the same rule also has to work between two fonts or `Span`s, where a font can't help. In a terminal nothing changes.
- **`css-mapping.md`** says what browsers do. Only Chromium has it. Firefox 152 and Safari 26.3 set all signs in full.
- **Strokes in the wrong place, an error of mine in `mac-text`.** The comparison with Core Text showed that some glyphs of PingFang were drawn wrong, among them 》, ｖ, ｣, 聋 and 匹: a stroke stood beside its place or was too long. My last report said "4 characters are off by 0.24 px at 16 px", and that was wrong: it was 56 characters at weight 400 and more in bold, some by several px. The order of moves and turns in the table `hvgl` isn't in Apple's manual, so I found it by trying all of them. Now **all 47,098 glyphs in 9 weights and 2 sizes are as in Core Text: 0 of 847,764 differ, before it was 3,306**.

## How it was tested

On an M1 Max with macOS 26.3, with other work running at the same time.

- **The rule**: `tests/punctuation.rs`, 12 tests with exact numbers, with a font that has `halt` and with the same font without it. The font, `cjk.otf`, is a small part of Noto Sans CJK (OFL).
- **Any text**: the random test of the crate has these signs now. 4 million texts passed in the end. It found three errors on the way.
- **Chromium 159**: `CHROMIUM=<path of the browser> cargo test -p mosaic_text --test chromium` compares 20,000 random texts: places of all characters, and line ends. 14,836 are the same. In 4,531 the two may break lines at other places for reasons that have nothing to do with this, and these aren't compared further. 633 are cases where Chromium differs from the rule, each with a name in the test. Without `CHROMIUM` it says so and does nothing.
- **Core Text**: `tests/core_text.rs`, 7 settings of languages, on the Mac and in the simulator of iOS 26.5. Core Text leaves the signs alone if neither Chinese nor Japanese is among the languages of the user, so the test applies the rule to its line and compares every place. With Chinese or Japanese it has a rule of its own, with half-width signs and space that stretches, and texts with such signs aren't compared there.
- **All glyphs of a font**: `cargo run --release -p mosaic_text --example core_text -- glyphs zh-Hans 3`. That is new.
- **Looked at**: 7 fonts and languages next to Chromium. The same holes are closed, and in Songti only Mosaic closes them.
- **Text without such signs is the same**: a million texts in each of 8 settings, before and now, no difference (hashes of `examples/speed.rs`).
- **And as fast.** Instructions for one text, counted with `/usr/bin/time -l`, the difference between 55,000 and 5,000 texts, the middle one of three runs:

| | before | now |
| --- | --- | --- |
| San Francisco | 4,872 | 4,933 |
| New York | 4,889 | 4,873 |
| Inter | 5,196 | 5,157 |
| San Francisco, mixed with signs and other scripts | 67,971 | 67,984 |

  The same program differs by up to 2% from run to run.
- `cargo test` and `clippy --all-targets` for `mosaic_text` and `mosaic_scene` pass, also `clippy` for the library without `shaping`, `fonts` and `bidi`, and `make -C spec check`. `mosaic_interp` passes. In `mosaic_tui` and `mosaic_prove` the tests fail that are listed in `mac-text.md`. For `mosaic_prove` I ran them with the shared branch's `mosaic_text` too: the same failures with the same messages.

Not tested: `mosaic_rt`, which doesn't compile its tests on a Mac. Speed of text that has such signs. A font with `chws`. A newer Chromium than 159, a real iPhone, Windows, Linux and Android. Right-to-left text with these signs is only in the random test.

## Questions

1. At the end of a line, CSS and section 12.3 make 、。，．：； narrower too, and Chromium doesn't. I followed CSS, so a line can have one character more here than in Chromium. Is that right, or should Mosaic do what Chromium does today? It would be one condition in `signs.rs` and one sentence in the specification.

## For others

- After Latin letters, or in a text of signs only, a browser can show the form of a sign for another language than this crate does: it looks at the language of the page, and we look at the text before. The comparison avoids such texts. `lang` on the page should be the language that `FontDb::set_locale` gets.
- `tests/chromium.rs` is a way to compare text with a browser that needs nothing but its path. Other parts of text could be compared like that.
