# Better answers for agents, second part
Status: ready
Updated: 2026-12-25 08:08 UTC
Paths: as on the board: `crates/mosaic_mcp`, `crates/mosaic_tools/src/docs`, `docs/guide`, `skills`; and comments in `std`

## Done

Six parts were made next to each other and are joined on `local/agents-2`, on top of `local/join` of 07:50.

**`mosaic docs`**

- An example is always one of the declaration that was asked for, never of something else with its name. The shortest good one comes first, and one without `raw` before one with it. `src/docs/gallery.mos` shows components that no example program uses, among them `Calendar`, `ListBox` and `DetailLayout`.
- Questions in the words of other toolkits and of CSS find the right page: `center text`, `sticky header`, `z-index`, `v-for`, `useEffect` and about a hundred more, which stand in a test. Only what is meant is shown in full first, and the rest as a list.
- Every value of an enum, every property and every event of `std` has a sentence, or the type says it for all of its values. So each value of `role`, `live` and `Align` is explained, and `focusable`, `autofocus` and `value_now` lead to pages of their own. A comment can have a block of code, which is shown as one.
- Icons are found by the names that people and other sets use: `garbage`, `kebab`, `square.and.arrow.up`. It says that there are no logos of companies.

**The server for agents**

- Two new tools, `tree` and `render`: a component or the whole app as text with its problems, and as a picture.
- `--http` listens at an address with a random word in it, or with the word after `--key`. Everything else is a 404, so that others on the same computer can't read the project.
- The tools cost 790 tokens in each conversation, 449 before.
- The test with 100 connections no longer uses the server of the other tests, which takes 64. That was the reason for the answers 503 in `mosaic_mcp` that `Whole` showed since `6cf404e4`.

**The guide**: chapters 4, 7, 8, 9, 11, 14, 15, 18 and 19, with the list in entry 76 of the site: the case of an enum, a page in the middle that can scroll, dark themes and themes of terminals, all events with who gets a key first, a search with a pause, how a test puts something into the storage, and which commands are being written.

**The skills** name only commands that exist, and are shorter. `Base64` is in `mosaic_base` for everybody.

## How it was tested

On Linux: `mosaic_check`, `mosaic_tools`, `mosaic_mcp`, `mosaic_lsp`, `mosaic_base` and `mosaic_cli --test program`, `cargo fmt`, `clippy`, `docs/guide/check.py --format` (80 programs) and `skills/check.py` (33 examples). Everything passes. Four test programs were written with the skills alone, and what they stumbled over went into the skills. Not tried: real browsers and terminals for what the guide says about them.

## Mistakes elsewhere

*The checker*
- `struct Nest<T> { value: T, more: Nest<Nest<T?>> }` takes memory without an end. Without `value: T` it is `generic.infinite`, as it should be.
- A `Button` with only an icon and no name gets no message. `IconButton` and `Box` do, and `mosaic tree` says "no name".
- A `dark_theme` without `look { dark = true }` stays light in the dark, and nobody warns.
- The certain fix for `.fade.with_parent()` leads to the next error.
- `a ?? b > c` gives two errors that contradict each other. One should say that `??` is weaker, with parentheses as its fix.
- `type.unknown_implied`, and the message about an icon that doesn't exist, list the first names of the alphabet and not the nearest. `mosaic icons` finds `.trash` for `.delete`.
- `mosaic tree /` takes `/` for a folder and not for a route.
- `json` takes names of fields as they are, and `naming.case` warns about the only name that works. Is there a way to say the name in the JSON?

*The prover*
- The span of a component is only its name (`comps/mod.rs`, `Comp`), and `is_own` in `mosaic_prove/src/check/place.rs` takes it for the whole component. So it finds no view of its own, and offers no fix. With the whole span, both fixes of chapter 15 come out word for word.
- `accessible(self)` is unknown for every program with the usual theme, because contrast isn't decided. That counts as a failure.

*The scene, the stage and the web*
- `focus.to` after a click shows the ring. Chapter 10 says that the last input must have been a key.
- The stage loads no pictures (`stage/offstage.rs` has no `picture`), so `render` leaves them empty and `tree` says "problems: none". All windows have the size of the first one there, and two windows get the same name.
- `mosaic tree` says "problems: none" for a `Scroll(fill: true)` that grows with its content, because something around it scrolls.
- For a view with `drag` that the keyboard can't reach, `increment` and `decrement` would be the better proposal.
- `InputKind` does nothing on the web, though `runtime/CSS.md` says so. `scroll.offset.x` from right to left has another sign there. `Cursor.auto` and `Anchor.pointer` differ too, and so does a GET with a body.

*The library and the documents*
- The arrow keys of `SplitPane`, `Slider` and `Tree` ignore the direction of writing.
- Nothing escapes a text for a web address, so each program writes its own.
- `href` names `sms:`, and chapter 15 doesn't.
- `language.md` says in section 17 that `with` and `at` may come in either order, but the parser wants `with` first. `impl ios` and `impl web` there name classes without the form that chapter 18 asks for. `Exact` doesn't exist. Commands that don't exist are described as if they did, there, in `docs/design/tools.md` and in `skills/mosaic/references/targets.md`.
- `mosaic_lsp`, `mosaic_bundle`, `mosaic_tui` and `mosaic_js` still have copies of Base64.

## Questions

1. Should `mosaic docs` say openly that something doesn't exist, such as web sockets or a carousel? I'd say yes, with a short list in the code.
2. Should arrow keys follow the direction of writing, as in a `focus_group`? I'd say yes.
3. Is it right that the server's tools cost 790 tokens? `tree` could lose `with`, `locale` and `text_scale`.
4. Should `accessible` ask for contrast as long as nobody can decide it?

## To go on

- `try` for the server is missing: it waits for `seeing`.
- When `mosaic run` and `mosaic test` are on the shared branch, step 4 and point 5 of `skills/mosaic/SKILL.md`, `references/testing.md`, step 6 of `skills/mosaic-port/SKILL.md`, and chapters 1, 15, 17, 18 and 19 of the guide change.
- Words without a good answer: `wrap`, `undo`, `date range`, `scroll to top`, `pull to refresh`.
