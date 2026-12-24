# Text on macOS and iOS, compared with Core Text
Status: ready
Updated: 2026-12-24 22:15 UTC
Paths: as on the board. Outside of them, in a commit of its own: `crates/mosaic_scene/src/emoji.rs`

## Done

Text in San Francisco, New York and the fonts that stand in for them now has the same fonts, glyphs, places and widths as in Core Text, except for what is listed below. `tests/core_text.rs` checks that with 7 settings of languages on a Mac and in the simulator of an iPhone. It uses the fonts of the system; nothing of them is in the repository.

What people could see before:

- **An iPhone showed no emoji at all.** Its font has them in a format that Apple doesn't describe (`emjc`). `src/font/emjc.rs` reads it, in safe Rust, and only programs for iOS contain it. All 16,538 pictures have the same pixels as in Core Text. The layout was worked out from the pixels. For the compression inside, LZFSE, Apple's reference (BSD license) was read, and the code written anew.
- **108 emoji were missing on a Mac too**: people who walk or run to the right. The font has them as another picture in a mirror.
- Other fonts than Core Text's for Chinese, Japanese, Korean, Arabic, Hebrew, Indic and other scripts, for many signs, and on an iPhone also because it has an order of its own. In its simulator Mosaic used the fonts of the Mac.
- Weights, optical sizes and the space between letters that San Francisco and New York want for each size. Size and place of emoji. Accents in fonts that don't say where they belong. Hebrew points moved away from their letters when text was spaced out.

And speed:

- Plain text in San Francisco, New York and Rounded takes the short way that Inter takes, also when the font leaves some signs to others, as in Japanese.
- The first font took 278 million instructions at the start of every program, because each file was compared with all others. Now it is 24 million, on a Mac with about 800 fonts.

### What is still different, on purpose

- Signs such as ☀ and ✓ without a variation selector are text, as Unicode says. Core Text shows emoji on an iPhone, and in Mono and Rounded on a Mac.
- Letters that are connected, and stacks (Arabic, Thai, Burmese, Mongolian), don't get pulled apart by `tracking`. In text from right to left the extra space is on the left of a letter, not on the right. The widths are the same.
- `·` ends no line, and a line doesn't begin with `...`: Core Text is behind Unicode 18 here. A soft hyphen reserves its room.
- Core Text exchanges the two lightest weights of Burmese.

### What is still different, and small

- Lines of tables in black italic, Armenian up to weight 300, the middle dot at 900 in Chinese, a vowel sign in Sinhala with a serif, one Chinese character form for Japanese in PingFang: another weight or form, or less than 1 px.
- 4 characters of PingFang are off by 0.24 px at 16 px.
- About 900 of 172,808 characters come from another font on a Mac, 190 on an iPhone. They are rare signs and invisible ones. On the Mac most are only in fonts that somebody installed.
- In Japanese text with a serif, 4,443 rare characters are from PingFang UI instead of PingFang HK. The design is the same, the spacing differs by 2%.

## How it was tested

On an M1 Max with macOS 26.3, and in the simulator of iOS 26.5, with other work running at the same time.

- `cargo test -p mosaic_text`, `cargo clippy -p mosaic_text --all-targets --no-deps -- -D warnings` (also for iOS), `cargo fmt -p mosaic_text --check`. All pass. For the crates that depend on this one, see the end of this section.
- `cargo run --release -p mosaic_text --example core_text -- lines ja` prints what differs. Instead of `lines` there are `breaks`, `characters`, `metrics` and `outlines`. In `breaks en`, 634 of 18,816 differed: nearly all because of dictionaries, see question 2.
- In the simulator: build the test with `--target aarch64-apple-ios-sim`, and start it with `xcrun simctl spawn --standalone <device> <path of the test>`. No device has to run.
- **A million texts** for each of 8 settings (system, serif, rounded and mono with signs, other scripts, sizes, weights and wrapping; Japanese and Arabic; plain words), with and without the short way: no difference. Three of them again with the code before the last correction, and one with the final code. `examples/speed.rs` prints the hashes.

Instructions, counted with `/usr/bin/time -l target/release/examples/speed <texts> <family> words`. Each number is the difference between 12,000 and 2,000 texts of 1 to 6 words, for one text. "Before" is the same code without the short way:

| | before | now |
| --- | --- | --- |
| San Francisco | 11,575 | 4,747 |
| San Francisco, in Japanese | 18,183 | 5,408 |
| New York | 25,879 | 4,866 |
| Rounded | 10,967 | 4,877 |
| Mono | 4,800 | 4,782 |
| Inter | 5,289 | 5,432 |
| San Francisco, mixed with signs and other scripts | 76,133 | 67,883 |

1,000 new rows, from the call to pixels (`mosaic_scene`, example `bench`, with `FontDb::system()` in place of `bundled()`, which isn't committed): **341 million instructions before, 82 million now**, and 6.6 ms instead of about 22 at scale 1 on a busy computer. That opens the fonts anew each time, which is 24 million of it and happens once in a program. With Inter it is 60 million. So the 5 ms are close, but not shown.

Not tested: a real iPhone, and emoji there on a screen (the pixels are compared, the scene only has a test with a made-up picture). macOS before 26 and iOS before 26: the order of fonts is that of 26, and the test only looks at the first fonts on an older Mac. A Mac with an Intel processor.

The crates that depend on this one: all tests of `mosaic_scene` (447) and `mosaic_interp` pass. In `mosaic_tui`, `mosaic_prove` and `mosaic_rt`, 29 tests fail on this Mac, and one file doesn't compile. **The same 29 fail with `mosaic_text` and `mosaic_scene` of the shared branch (`bb6f1f2`)**, so they don't come from here. They are listed under *For others*.

## Questions

1. **Chinese and Japanese punctuation.** For these languages Core Text sets 、。「」（）， to half their width next to each other, at the beginning of a line and at its end, and adds space elsewhere. It looks better, and CSS has it as `text-spacing-trim`. It would change widths and line ends on every system, and `spec/` says nothing about it. Should Mosaic have it? Until then it doesn't.
2. **Lines in Thai, Lao, Khmer and Burmese.** The specification says "no dictionary", so a long sentence without spaces doesn't break where Core Text and browsers break it. Is that meant to stay?
3. Chapter 12 of the specification says that a font is set to exactly the `weight`. On Apple's systems it is now the closest of the nine weights with a name, as Core Text does. It also says that the font for a missing character depends on the character, the language, `weight` and `italic`. It also depends on the family, on all languages of the user, and on the fonts used just before. Can the text say so?

## For others

- `crates/mosaic_scene/src/emoji.rs` draws the two new kinds of pictures. `GlyphBitmap` has a new field `mirrored`, and `BitmapPixels` a new kind with a function `bgra`.
- `crates/mosaic_shell/src/apple/mod.rs`, `language()`: it only gives the first language. `FontDb::set_locale` takes several with commas between them, and Core Text looks at all: somebody with English first and Japanese second should see Japanese forms of Chinese characters, and sees Chinese ones. `mosaic_rt/src/front/mod.rs` line 97 needs the whole list.
- No shell calls `FontDb::set_loader`, so font files are read as a whole: 61 MB for the first Chinese character, 188 MB for the first emoji on a Mac. A loader that maps the file, in `mosaic_shell` or `mosaic_rt`, would avoid that.
- Tests that fail on a Mac without this change too:
  - `mosaic_rt`, `tests/fronts.rs` line 204: doesn't compile, because `openpty` wants `*mut` for its last two arguments on Apple's systems.
  - `mosaic_rt`, all 15 of `--test core` and `--test programs` (with `--features test-host`): the C programs are linked without `-framework QuartzCore`, so `CACurrentMediaTime` is missing.
  - `mosaic_tui`, 10 of `--test terminal` (`ends::*`): most stop at `ends.rs` line 47 with -1 instead of 0, and `stops_and_goes_on` says `unknown mode 1034`.
  - `mosaic_prove`: `certain_steps_can_be_made`, `everything_that_programs_do_is_in_the_graph` and `everything_that_random_programs_do_is_in_the_graph` in `states::tests`, and `problems_are_told_in_these_words`.
