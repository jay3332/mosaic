# Steps 7, 5 and 6 of web sites

Status: step 7 is written and waits for a build, 5 and 6 are open
Updated: 2026-12-28 15:40 UTC
Paths: `std/core/{feed,facts,url}.mos`, `crates/mosaic_locale/src/zones`, `crates/mosaic_check/src/body/zone.rs`, `docs/design/websites.md`

## Done

- **`std.feed`** (`write`, `Entry`, `escape`) and **`std.facts`** (`article`, `product`, `restaurant`, `shop`, `event`, `questions`, `is_open`), and **`url.join`**.
- **Clocks of other places** for `facts.is_open`: the intrinsic `zone_offset_in` in the interpreter, the generators for JavaScript and C, and the runtimes. `mosaic_locale::zones` reads the zones of the system, on Windows through `icu.dll`.
- **`zone.unknown`**, a warning for a zone that nobody knows, with text, rule, case and mistake. `site.missing` counts for `feed.write` too.
- Chapters 7 and 20 of the specification, chapter 12 of the guide, the skill, and [section 23 of the design](../../design/websites.md#23-what-is-built-and-what-is-different). Its table of steps says what is built. Step 4 was already there, in `std/core/services.mos`.

## How it was tested

- `mosaic_locale` compiles. The tests of `zones` pass, and 23,920 random moments in all zones agree with Python's `zoneinfo`. The part for Windows was never compiled.
- The ten tests of `site_files.mos` and those of `url.mos` pass with the command of `both-10` and copies of the modules. In the copies, a function with five zones stands in the place of the intrinsic.
- Not compiled and not run: all other Rust, all JavaScript, and the examples in the texts. The lines `>>` of the new cases are written by hand.

## Questions

None.

## For others

- `mosaic_locale` has `deny(unsafe_code)` in the place of `forbid`, because of `icu.dll`.
- To run: `library`, `cases` and `codes` of `mosaic_check` and `mosaic_interp`, `views` of `mosaic_js`, `blocks` of `mosaic_c`, and a build on Windows.
