# Steps 7, 5 and 6 of web sites

Status: step 7 is built; of step 5 the scroll of the page is written and not compiled, and the scroll of the document waits; step 6 stays out
Updated: 2026-12-28 16:40 UTC
Paths: `std/core/{feed,facts,url,services,input}.mos`, `std/ui/navigation.mos`, `crates/mosaic_scene/src/{wish,scroll}.rs`, `crates/mosaic_js/runtime/src/{scroll,router}.js`, `crates/mosaic_check/src/body/view/call.rs`, `docs/design/websites.md`

## Done

- **`std.feed`** (`write`, `Entry`, `escape`) and **`std.facts`** (`article`, `product`, `restaurant`, `shop`, `event`, `questions`, `is_open`), and **`url.join`**.
- **Clocks of other places** for `facts.is_open`: the intrinsic `zone_offset_in` in the interpreter, the generators for JavaScript and C, and the runtimes. `mosaic_locale::zones` reads the zones of the system, on Windows through `icu.dll`.
- **`zone.unknown`**, a warning for a zone that nobody knows, with text, rule, case and mistake. `site.missing` counts for `feed.write` too.
- **Days and times while building**: `Date.iso`, `Date.parse` and the same of `Time` and `Instant` are constant. Until `4d1e5b6e2` the build refused every feed, with `route.constant`.
- Chapters 7 and 20 of the specification, chapter 12 of the guide, the skill, and [section 23 of the design](../../design/websites.md#23-what-is-built-and-what-is-different). Its table of steps says what is built. Step 4 was already there, in `std/core/services.mos`.
- **`markdown.unknown`** and **`markdown.html`**, two warnings of the checker.
- **`Scroll(position: …)`** of [additions 9](../../design/additions.md#9-scrolling-to-a-place), with `bind`, in the scene, the C header and the runtime for the web. A place that isn't there yet waits until the content is long enough or somebody scrolls. The event `scroll` of a `Scroll` is now `change`, which breaks programs that use it.

Written, and **not compiled or run yet**:

- **The scroll of the page**, step 5: `router.position`, `PageScroll`, the checker's choice of the `Scroll` around `Router()`, and `#part` as an address in this page, also in the check of links of a build.

Not built, with the reasons in [the design](../../design/websites.md#what-waits-of-steps-5-and-6): the scroll of the document in CSS, and step 6.

## How it was tested

With the command of `4d1e5b6e2`, on Linux:

- `site_files.mos` (10 tests) and `url.mos` (11 tests) pass, with the zones of the system.
- The cases "a feed without a site" and "clocks of places", and the list of modules in `names.txt`, were compared with the answers of `mosaic check` by eye: they agree.
- A small site with two texts, a feed and opening hours passes `check`, `test` and `tree`. Without the route of the feed it is built for the web, and its structured data is right. The text of the feed was read in a test.
- `zones`: its unit tests pass, and 23,920 random moments in all zones agree with Python's `zoneinfo`.

With the command `both-12`, which has `Scroll(position: …)`:

- `scroll_places.mos` passes (7 tests), and so do `scrolls.mos` (5), `seams.mos` (15), `presses.mos` (8) and `routes.mos` (7), in the interpreter.
- The case "where a scroll is" agrees with its expected lines.
- `page_scroll.mos` with a copy of the new code of the library: 5 of 9 pass. The other 4 need what that command doesn't have: a place with a name in the scene, links to `#part`, and `push` to the part that is shown.

With the command of `0a89f8ffa`:

- The build writes `feed.xml` of a small site, with the right text.
- The three warnings of the Markdown case agree with the expected lines.
- A copy of the new logic of `router`, under other names, ran through 13 steps of going on, back, to parts and to another query, and each gave the place that the design says.
- A component around a `Scroll` takes `fill`, `role`, `id`, `height`, `pad`, `label`, `when` and events, so `PageScroll` can stand for a `Scroll`.
- The rule for addresses in `mosaic_abi`: its 8 tests pass, with `#part` among them.

Not tested:

- `Scroll(position: …)` in a browser and in C.
- Everything under "not compiled or run yet". The tests for both are `scroll_places.mos` and `page_scroll.mos` in `mosaic_interp/tests/library` (also in a browser, by `test_blocks` of `mosaic_js`), `tests::scrolling` of `mosaic_scene`, the case "links that lead nowhere", and `links_that_lead_nowhere_are_found`. The expected lines are written by hand.
- The JavaScript for zones is in the built script, but was never run. The part for Windows was never compiled, and the C was not run.

## Questions

- **`Scroll(on scroll)` is `on change` now.** It breaks programs, and `bind` needs it. Is that right? It was built on the best guess that it is.
- **Step 6**: may a `Bar` lose the field that takes the room of the title, and what stands in its middle? Only then it can be a `Flow`. Until then `Bar` stays as it is, and `pad` below 0 stays out.
- **The scroll of the document** on the web: is it worth a step of its own? Only it lets a phone hide its address bar and prints more than one page.

## For others

- `mosaic_locale` has `deny(unsafe_code)` in the place of `forbid`, because of `icu.dll`.
