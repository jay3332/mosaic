# Pictures on the clipboard

Status: working
Updated: 2026-12-30 04:26 UTC
Paths: std/core/{services,input,test}.mos, std/ui/views.mos (`on paste`), crates/mosaic_scene/src/input/keys.rs, crates/mosaic_rt/src/front/desktop.rs, crates/mosaic_js/runtime/src/{focus,service}.js, crates/mosaic_bundle/src/android/mod.rs

The design is [Pictures first](../../design/asks-the-system.md#pictures-first). `MOS_INTERFACE` is 46, together with the other branches.

## Done

- **`on paste(items)`** on every view, with the `List<DropItem>` of `on drop`: files, or else a text, or else a picture. From the focus outward, and without a focus the outermost view.
- **`await clipboard.read_picture()`** gives `Bytes?`, **`await clipboard.write_picture(data)`** a `bool`. Both are the bytes of a PNG file. No picture, no permission and no press in a browser are `none` and `false`.
- **In tests** `TestClipboard` has a `picture`, and `view.paste([.picture(data)])` pastes.
- Everywhere: interpreter, native programs, pages, and pages that are painted by `mosaic_rt`. In a terminal and in an embedded view there are no pictures: `none` and `false`.
- Android needs a provider in the manifest to give a picture to other apps. `mosaic build` writes one, only for programs that call `write_picture`.

### The four points

1. **Limits before the conversion.** They were in `mosaic_shell` already: Windows checks the head of a `CF_DIB` against the bytes that are there, macOS checks the size of a TIFF, both on a thread beside the window, and everything has at most 256 MB (64 MB on phones). New: a `CF_DIB` with more pixels than fit into that is refused by its head, because one with a bit for each pixel can say much with few bytes. X11 and Wayland only take `image/png`, so nothing is converted there, and a BMP isn't pasted.
2. **Text and a picture together** are a text. The guide, the specification and the documentation of the library say that `clipboard.read_picture()` gives the picture.
3. **A field with the focus** does nothing with files and pictures, and the views around it hear of them. The name of a copied file isn't typed if a view has `on paste`. Nobody hears of a text that goes into a field, whether it is a password or not.
4. **A slow owner** on X11 and Wayland never stops the window: the shell asks and goes on, and gives up after 3 or 5 seconds for the forms, and 20 seconds for what is in one. That was there already.

## What programs have to change

A `match` over `DropItem` without `case _` needs an arm for the new case: `case picture(data) => …`, or `case picture(_) {}` in an `on drop`, which never gets one. The message `match.missing` says so and adds the arm. In the repository it was `examples/ports/jless`.

## How it was tested

With the command of `91b688199`: the interpreter passes `pasting.mos` (9 tests, after five mistakes in the tests themselves were corrected), `pictures.mos` (7), `carrying.mos` (12) and `selections.mos` (10), and the guide's 119 programs have no problems. Pages, native programs and the tests in Rust haven't run yet.

- `crates/mosaic_interp/tests/library/pasting.mos` and `pictures.mos`: a picture with and without a field, text into a password field that nobody hears of, files, a clipboard that refuses, and bytes that begin as a PNG file and are none.
- `mosaic_scene`: `what_is_pasted`, `pasting_where_nobody_wants_it`. `mosaic_shell`: `what_is_pasted_first`, and the limit for a `CF_DIB`.
- A text that is pasted into a field with a `selection` tells `selection_change` and then `change`, in one turn: `pasting_tells_the_text_and_the_place_together` in `mosaic_scene`, `selection: pasting tells the place, and then the text` in browsers, and one in `pasting.mos`.
- In browsers: `paste` and `a picture on the clipboard`. In C: the two functions in `services.c`.

Nobody has tried it with another program, nor on a phone.

## Found between branches

Read in the common branch, repaired here, and not run yet:

- **A typed password was in `mosaic log`, letter by letter**, if a view around the field has an `on key` that changes something and lets the key go on. The log hid the keys of the field, but not those that the view around it hears first. Test: `a_view_around_a_password_hears_its_keys`.
- **`mosaic audit` said that only a pointer can use a view with `on drop`**, also if the same can be pasted there. Test: `what_is_dropped_can_be_pasted`.
- **Random programs never pasted and never had a `selection`.** `pasted` in `mosaic_fuzz` makes them: texts, pictures, both and nothing, for a field and for the views around it, with `max_length` and with a program that refuses or changes the text.

After the first run of the pages in Chromium (52674094446), where two tests of `pictures.mos` failed, repaired and not run in a browser yet:

- **An SVG with a picture from outside** had the sign of the browser for a missing picture in its pixels. The browser gets the drawing as an image, where it loads nothing from elsewhere. Now `drawingIn` also takes out each `<image>` that isn't in the file itself, before the browser sees the drawing. Test: `a drawing without the pictures that are outside of it`.
- **The test of a pasted picture** asked at once what the browser needs a moment for. It waits with `until` now. The program was right.

## Questions

None.

## For others

- In the test of a page, `await until(() => view.by_id("a").text == "b")` seems to go round forever, from reading the code: each look at a view asks for one more turn (`viewOf`, `untilIdle`), and each turn asks `until` again. Waiting for a state is fine.
- `EventId` has 32 events now, which are all bits of the masks in `mosaic_scene` and `mosaic_ir::style::Events`. The next event needs 64.
- In a page that `mosaic_rt` paints, files can't be pasted: browsers give them only to an event, and the program has used the key by then. Text and pictures work.
- **Pages refuse a gesture with `on wheel`.** The checker allows it and windows run it, but `gesture` in `mosaic_js/src/code/view/attached.rs` only takes events with `Kind::Property`, and `Wheel` is `Kind::Call("onWheel")`: "this event in a gesture" is missing, and nothing is built.
- **Keys such as F5 never reach an embedded view**, so a command with one can't be used there. `key_names.rs` knows 14 names without `insert`, `menu` and `f1` to `f12`, `view.h` lists the same 14, and `MosaicView` on Android and iOS leaves the others out. A program in C that gives `"f5"` all the same presses a key with the text "f5".
- **The playground knows F2 of the F keys** (`KEYS` in `mosaic_play/src/show/input.rs`); the others are `Other`, so their commands do nothing. It pastes only text, and nothing can be dropped.
- `mosaic try` and `live` have no action for pasting, dropping and selecting (`mosaic_interp/src/tools/action.rs`), so neither has `explore.rs`.
- Random programs still have no `on drop`, `on wheel`, `on key_up`, commands or carrying. `mosaic_prove` makes `selection_change` but no `paste`, and says so.
- A program with `selection: bind …` on a field for a password tells tools through its own state how long the password is. The event itself is hidden.
- `on paste(more)` with a text and conditions, as [typing](../../design/typing.md#4-copying-and-pasting) has them, aren't built.
