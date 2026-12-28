# Does everything do what the specification says? Chapter 11, layout
Status: ready
Updated: 2026-12-25 13:48 UTC
Paths: `docs/work/findings/chapter-11.md`, `docs/work/findings/chapter-11-programs.txt` and this report

## Done: chapter 11, layout
**[`docs/work/findings/chapter-11.md`](../findings/chapter-11.md) has 53 confirmed findings, 19 of them serious: 11 in `mosaic_check`, 5 in `mosaic_scene`, 2 in `mosaic_layout` and 1 in `mosaic_interp`. Please give the file to those who work on these crates.** This hand-in has only documents, no code.

What weighs most:

| | |
| --- | --- |
| 11.1 to 11.12 | `check` accepts components with `self.width` or `self.height` that never come to rest (`turn.endless`), that look different in the same state, or that put what stands beside them at 1000000000px |
| 11.13, 11.14 | A scroll loses its place: a log with `stick_to_end` stops following after a move sideways by 2px, and a `Scroll` that a `layout` hid for a moment is back at its start |
| 11.15 to 11.17 | `lazy`: in a window of 300px, the state of an item is gone after 290px down and up again. A chat with `justify: .end` shows nothing, and a sticky header disappears |
| 11.18 | A program with its own `struct Size` or `struct Canvas` passes `check`, and then the interpreter breaks |
| 11.19 | A test whose time is over in a `pixel` goes on for minutes, stores a picture that is mostly magenta, and passes |

**One rule settles nine of the first twelve (11.1):** a component that uses `self.width` counts for the width of what is around it as if it showed nothing, as with `container-type: inline-size` on the web. By reading, 11.2 to 11.5 and 11.7 to 11.10 then come to rest too, and the right programs of 11.21 and 11.22 are accepted. It takes about 40 lines in `mosaic_layout`, and most of `floors.rs` goes. 11.6, 11.11 and 11.12 have small corrections of their own. The rule needs a decision, see below.

Of the others, these are worth being early:

- `Page`, `Bar`, `SidebarLayout`, `DetailLayout` and `Table` can't stand in a `Row`, and the fix that is offered would change files of the library (11.21).
- `mosaic fix --all` turns `size: 10px 20px` into a square that shows the text "20px" (11.33).
- A menu at the pointer opens in the corner of the window after Enter (11.28). That is 1 line, and so is 11.15.
- 6,000 tooltips take about 5 seconds, because the layers are sorted again for each one (11.29).

14 of the small findings are only about the specification. Each has the sentence that it should get.

The file also has 8 things that look wrong and aren't, and 19 kinds of sentences that hold, but that no test would notice if they broke. 35 of the 53 programs have a test in them. 24 of those fail today because of the mistake, so they can become tests as they are.

## How it was tested
Two readers who didn't know of each other went through the chapter, one of them sentence by sentence, the other one with programs that try to break it. A third one ran each finding again and tried to refute it. Then all programs ran once more with `de9f80a0`, and do what the file says. Only 11.45 is by reading, because no test and no picture has a window with covered parts. What a browser does was seen with Chromium 159 (11.23, 11.25 to 11.27, 11.38). **No correction was tried.**

What holds is the algorithm itself: with `de9f80a0`, the boxes of 1,260 random programs are those of the chapter, 400 of them with layers, 400 in a `Scroll` and 60 in a terminal. 600 whole pictures at six scales follow its rounding, for boxes without borders. So the mistakes are at the edges: the size of a component, scrolls, `lazy`, layers and `pixel`.

## What comes next
- The sentences for the specification. The board wants those for chapter 11 on `local/look-layout-2`, a branch that doesn't exist yet. Layers and sticky views can go into `spec/model/layout.py` there too: `a/layers.py` and `a/gen6.py` in the programs file already do it.
- Branches that aren't joined yet touch the same places. Whoever corrects these findings takes them in first: `language-4` for 11.1 to 11.12 (it adds a condition before the last two, so condition 6 is condition 7 there), `direction` for 11.23, 11.24 and 11.28, `library-2-fits` for 11.1 (`mosaic_layout`) and 11.21. `build-5` decides one half of 11.45.
- Two findings about `lazy` came up here, but belong into the file of chapter 9, so in this one they only stand under "Refuted": without a `Scroll` around it only the items in the window are made, and the assumed height of the missing items is learned only once.

## Questions
1. **Should a component that uses `self.width` count for the widths around it as if it showed nothing (11.1)?** I propose yes. Then the size of such a component never depends on what it shows, wherever it stands, and most of the conditions aren't needed. The price: in a parent that hugs, such a component is as narrow as its padding instead of as wide as its content, so `check` has to say "nothing gives it a width here". Without the rule, 11.2 to 11.5 and 11.7 to 11.10 need a correction each, about 80 lines of the checker together, and the checker alone can't do 11.2 well.
