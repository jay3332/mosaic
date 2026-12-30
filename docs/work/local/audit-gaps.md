# What `mosaic audit` can find by itself

Status: working
Updated: 2026-12-30 06:01 UTC
Paths: crates/mosaic_tools/src/audit, crates/mosaic_scene/src/input/hint.rs, crates/mosaic_js/runtime/src/layer.js

## Done

- **More space (1.4.12)**, `spacing.rs`. Lines of 1.5 and letters of 0.12 times the size, as one more style on each text. No new property was needed for these two. A finding is what is cut off or covered only with this space, compared with the same state without it.
- **What appears (1.4.13)**, `appearing.rs`. The pointer goes to every view that may react to it, and the focus to where Tab went. A finding if what appears goes away under the pointer, or covers something and isn't closed by Escape. Messages about something entered are left out, as the criterion does. For this the scene has `is_asked_about`.
- **200 % in 320 px (1.4.4)**. A finding for programs that run on phones, and advice for others: the W3C says that 200 % need not work at each width, if there is a way to get it, and a window or a browser can be wider. Only what can't be read or reached counts, and not what is said at another width already.
- **Long ways with Tab**, `walk.rs`. More than 50 presses from the start to the main part, or through one group, are advice: a part of its own in the text, in `audit.md` and in `audit.json` (`advice`), without a change to a criterion or the exit code. 50 are a minute at 1.2 s for a key, the time of the keystroke-level model for somebody who doesn't know the keyboard.
- **Wrong fields (3.3.1)**, `fields.rs`. A border in `color.text_danger`, and no text near it, in this color, read out, in its `hint` or with its name.
- The questions for a person stay as they are for 1.4.12, 1.4.13 and 3.3.1, so answers that were given still count.
- **`Tooltip` broke 1.4.13 itself**: the pointer couldn't go onto it, and Escape didn't close it. Both are repaired in the scene and on pages, in commits of their own, and the chapter about input says so. The `gap` between the layer and the view counts as well, so that a slow pointer gets there, but not the other sides. While a tooltip is shown, the first Escape is only for it, also in a dialog.

## How it was tested

Not built yet. Tests are written for each of these, with the nearest case that has no finding.

## Questions

- 1.4.12 also has 0.16 times the size between words and twice the size between paragraphs. Nothing in the scene can set either. It would need `word_spacing` in the style that measures and breaks lines (`mosaic_text`), and for paragraphs a space at each line break of a text, both best as a setting of the whole scene and not as a property of views. Until then the question to a person stays.

## For others

- `Stage::fit` is for the whole crate now.
