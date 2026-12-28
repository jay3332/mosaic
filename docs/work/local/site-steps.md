# Steps 7, 5 and 6 of web sites

Status: step 7 is built, 5 and 6 wait for a decision
Updated: 2026-12-28 15:56 UTC
Paths: `std/core/{feed,facts,url}.mos`, `crates/mosaic_locale/src/zones`, `crates/mosaic_check/src/body/zone.rs`, `crates/mosaic_ir/src/opt/intrinsic.rs`, `docs/design/websites.md`

## Done

- **`std.feed`** (`write`, `Entry`, `escape`) and **`std.facts`** (`article`, `product`, `restaurant`, `shop`, `event`, `questions`, `is_open`), and **`url.join`**.
- **Clocks of other places** for `facts.is_open`: the intrinsic `zone_offset_in` in the interpreter, the generators for JavaScript and C, and the runtimes. `mosaic_locale::zones` reads the zones of the system, on Windows through `icu.dll`.
- **`zone.unknown`**, a warning for a zone that nobody knows, with text, rule, case and mistake. `site.missing` counts for `feed.write` too.
- **Days and times while building**: `Date.iso`, `Date.parse` and the same of `Time` and `Instant` are constant. Until `4d1e5b6e2` the build refused every feed, with `route.constant`.
- Chapters 7 and 20 of the specification, chapter 12 of the guide, the skill, and [section 23 of the design](../../design/websites.md#23-what-is-built-and-what-is-different). Its table of steps says what is built. Step 4 was already there, in `std/core/services.mos`.

Not built: **steps 5 and 6**. [The design](../../design/websites.md#steps-5-and-6-wait) says why, with what was tried.

## How it was tested

With the command of `4d1e5b6e2`, on Linux:

- `site_files.mos` (10 tests) and `url.mos` (11 tests) pass, with the zones of the system.
- The cases "a feed without a site" and "clocks of places", and the list of modules in `names.txt`, were compared with the answers of `mosaic check` by eye: they agree.
- A small site with two texts, a feed and opening hours passes `check`, `test` and `tree`. Without the route of the feed it is built for the web, and its structured data is right. The text of the feed was read in a test.
- `zones`: its unit tests pass, and 23,920 random moments in all zones agree with Python's `zoneinfo`.

Not tested:

- The change for days and times while building isn't compiled. New for it: the case "days and times in addresses", which fails without it, and `writes_a_feed` in `mosaic_cli/tests/program/build.rs`.
- The JavaScript for zones is in the built script, but was never run. The part for Windows was never compiled, and the C was not run.

## Questions

- **Step 5**: is `Scroll(position: …)` of additions 9 to be built first? Without it, no page can be at its old place when somebody goes back.
- **Step 6**: may a `Bar` lose the field that takes the room of the title, and what stands in its middle? Only then it can be a `Flow`.

## For others

- `mosaic_locale` has `deny(unsafe_code)` in the place of `forbid`, because of `icu.dll`.
