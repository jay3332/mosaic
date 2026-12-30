# What browsers open with an installed page

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 07:04 UTC
Paths: `crates/mosaic_js/runtime/src/launch.js`, `crates/mosaic_js/src/site/launch.rs`, `crates/mosaic_js/src/code/view/start.rs`, `crates/mosaic_tools/src/build/web.rs`, chapters 12 and 19, `docs/design/asks-the-system.md`

## Done

An installed page opens what the `app` names in `schemes` and `file_types`, as native programs do. There is no new setting.

- **The manifest** has `protocol_handlers`, `file_handlers` and, if the program is there only once, `launch_handler` with `focus-existing`.
- **Names.** `todo` is `web+todo` in browsers, and known schemes such as `mailto` keep their names. `com.example.todo` has none. The build says so in a note, and also if the page can't be installed because it has no fitting `icon`.
- **Addresses** come behind a `#`, which no server sees, and go through the rule of `Address::of_program`. In JavaScript it is `placeOfAddress`, for tests (`view.open`) and pages alike. The place is shown after the first turn, with a way back. A page that is open shows it without a new load.
- **Files** come through `arrivals.opened()`, also in a page that is open.
- **Links of the site** that somebody follows elsewhere also come to an open page with `focus-existing`, so it shows their places.

**Decided**

- `once` counts as natively. With `file_types` alone it is `false`, and then the browser decides whether a file opens a new window. `once = true` gives it to the page that is open.
- Chrome tells a page the last thing again after a reload. Files are taken again, and an address isn't. The script keeps a number for it in `sessionStorage`, and not the address, which can have a secret in it.
- A site that needed no script gets one with these settings, on all of its pages.

The sources are in the design.

## How it was tested

Nothing has been compiled or run yet. Formatting, names in the runtime and the generated texts are checked, and the programs of chapters 12 and 19 pass with a command that was built before this.

New tests: `launch.page.js` (runtime, with a stand-in for `launchQueue`), `an_installed_page_opens_addresses_and_files` in `mosaic_js/tests/places.rs` (a whole page, at `/` and in a folder), `a_page_hears_of_what_browsers_open_only_with_the_settings` in `pages.rs`, `an_installed_page_can_open_addresses_and_files` in `program/build.rs`.

**Size.** The call and the new module are only there if the program has an `icon` and one of the settings. That is how the code reads, and nobody has measured it yet. The test in `pages.rs` compares the files of a program whose only scheme has no name in browsers with those of the same program without it: they have to be the same.

## Not confirmed

- No page was installed in a real browser. That `%s` may stand behind a `#` follows from the standard and from the source of Chromium, and wasn't tried.
- What Chrome does with several files, with `auto`, and after a reload is from its documentation and source.

## Questions

None.

## For others

Nothing.
