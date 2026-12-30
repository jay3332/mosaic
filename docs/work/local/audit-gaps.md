# What `mosaic audit` can find by itself

Status: working
Updated: 2026-12-30 07:40 UTC
Paths: crates/mosaic_tools/src/audit, crates/mosaic_scene/src/input/hint.rs, crates/mosaic_js/runtime/src/layer.js

## Done

- **More space (1.4.12)**, `spacing.rs`. Lines of 1.5 and letters of 0.12 times the size, as one more style on each text. No new property was needed for these two. A finding is what is cut off or covered only with this space, compared with the same state without it.
- **What appears (1.4.13)**, `appearing.rs`. The pointer goes to every view that may react to it, and the focus to where Tab went. A finding if what appears goes away under the pointer, or covers something and isn't closed by Escape. Messages about something entered are left out, as the criterion does. For this the scene has `is_asked_about`.
- **200 % in 320 px (1.4.4)**. A finding for programs that run on phones, and advice for others: the W3C says that 200 % need not work at each width, if there is a way to get it, and a window or a browser can be wider. Only what can't be read or reached counts, and not what is said at another width already.
- **Long ways with Tab**, `walk.rs`. More than 50 presses from the start to the main part, or through one group, are advice: a part of its own in the text, in `audit.md` and in `audit.json` (`advice`), without a change to a criterion or the exit code. 50 are a minute at 1.2 s for a key, the time of the keystroke-level model for somebody who doesn't know the keyboard.
- **Wrong fields (3.3.1)**, `fields.rs`. A border in `color.text_danger`, and no text near it, in this color, read out, in its `hint` or with its name.
- The questions for a person stay as they are for 1.4.12, 1.4.13 and 3.3.1, so answers that were given still count.
- **`Tooltip` broke 1.4.13 itself**: the pointer couldn't go onto it, and Escape didn't close it. Both are repaired in the scene and on pages, in commits of their own, and the chapter about input says so. The `gap` between the layer and the view counts as well, so that a slow pointer gets there, but not the other sides. While a tooltip is shown, the first Escape is only for it.
- **A tooltip shows only for a focus that a person moves** (`8b48f28e9`): with Tab, an arrow key, a gamepad or assistive technology. Not for `focus.to`, `autofocus`, a route, a layer that opens, or the focus that comes back from one. So one Escape closes a dialog that begins at its cross. The same in the scene and on pages.
- **Fewer starts** (`f53c5006a`). Each test ran about eight times, and runs four times now. Larger text comes only after the end of a test, so tests of `piano_roll` and `glow` that look for places no longer stop at 200 %.
- **The answer is a technical summary** for developers and agents, `summary.rs`. First the verdict and the numbers (failed, passed, for a person, not applicable), then what failed: level A first, then what has the most places. Each finding has `file:line:column`, what was measured and what is wanted, and what to change. What one change solves is said once, with its other places and with how often it was seen. There are at most five findings for a criterion, and a line says where the rest is. `--json` has all of it as `summary`, `findings`, `advice` and `criteria`.
- The words in the output are "failed", "passed" and "not applicable" now. Answers in an older `audit.md` stay.

## How it was tested

- **The tests of the crates have not run yet for the newest repairs, as far as I know**: `mosaic_scene`, `mosaic_interp`, `mosaic_tools`, `mosaic_mcp`, `mosaic_cli`, the page tests of `mosaic_js` and those of the library. The run 52701119463 (`8b48f28e9`) only built the command.
- With that command: the library's new test about one Escape passes, and fails with the command from before. `piano_roll` is audited in 24 s, `glow` in 11 s and `uptime` in 42 s, each with all of its tests that have a window. `uptime` didn't end within 100 s before.
- Repaired on the first page of the site: the headline may wrap, so nothing of it is cut off with more space between letters. As it is, it stays on one line at twelve widths from 320 to 2560 px.
- The tests of the repaired examples pass, except for `mail`, which has none.
- All examples, the site and the previews were audited with the command from before and with that of `653e22496`, and I looked at every new finding, many of them in a picture. Not again with the newest command. Left out are `ray_weekend`, which paints for a minute or more, and `fluid`.
- Four kinds were false and are repaired, each with a test, and the built command no longer reports them: a text of nothing but spaces that is cut off, a background that is cut off while the letters are whole, letters without a color (the field of `CodeField`), and lists that got lower because the window kept its height.
- A fifth one came with the keys in tables, and `mosaic tree` said it too: a `Table` with views in its cells and nothing to press "can't be reached with the keyboard". A group for the arrow keys that hears keys itself is fine now. That isn't built yet.
- Repaired in examples: `mail`, `pomodoro`, `sketch`, `chat`, `calendar` (the dialog), `player`, `conduit`, `puzzles`, `piano_roll`, `sonner`, `compass` and `syncups`. With text at 200 % on a phone, words or buttons were cut off, or lay on each other.

## Right, and not repaired

- `calendar`, text at 200 % in 320 px: the seven days above the week need 54 px more than there are. A `Scroll` to the side around the week helps, but cuts off the focus ring of the days, so this needs more thought.
- `drawing_board`, the same: the hint lies on the words of welcome. Both together with the buttons are higher than what is free, so one of them has to go or move.
- `glow`, more space between letters: it draws in cells of a terminal also in a browser, so texts end early there. It keeps the look of its original.
- `uptime`, audited for the first time. The note over a beat goes away under the pointer and isn't closed by Escape. At 200 % in 320 px, "Settings" in the bar below, the word for the state and a page that is edited have no room. With more space between letters, the pill "Maintenance" is cut off.

Advice only: `glow`, `jless`, and the previews `avatar`, `box`, `command_palette`, `number_field`, `rating` and `view`.

## Questions

- 1.4.12 also has 0.16 times the size between words and twice the size between paragraphs. Nothing in the scene can set either. It would need `word_spacing` in the style that measures and breaks lines (`mosaic_text`), and for paragraphs a space at each line break of a text, both best as a setting of the whole scene and not as a property of views. Until then the question to a person stays.
- Somebody who does audits for a living should read the checks once, above all the limit of 50 presses and what counts as lost.

## For others

- `Stage::refit` makes the window as high as what is in it after something has changed.
- The JSON of `mosaic audit` has another form: findings are in `findings`, and no longer in `criteria`.
