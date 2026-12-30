# What `mosaic audit` answers by itself

Status: working
Updated: 2026-12-30 22:38 UTC
Paths: crates/mosaic_tools/src/audit, crates/mosaic_tools/src/stage, crates/mosaic_interp/src/runtime, crates/mosaic_interp/src/tools/session.rs, crates/mosaic_scene/src/dump/contrast.rs, crates/mosaic_text/src, crates/mosaic_js/src/code/view, crates/mosaic_cli/tests/examples, .github/workflows/pages.yml

## Contrast in `site/previews`

With today's library, `SelectionBar` and `TileList` in dark are fine: `color.mark` and `color.mark_on` have repaired them. `Rating` was a false alarm. Its stars are solid and have 3.2:1, but they are scaled to 1.15, and the audit took pixels at their edge, which are only half covered, for their color. It leaves these out now, for every scaled icon and text (`dump/contrast.rs`). So nothing in `std/ui` changed, and `local/high-contrast` has nothing to merge. `mosaic audit site/previews` finds nothing any more.

## Added

- **1.4.12**: more space between words and after paragraphs too, so all that the criterion names is tried.
- **1.4.13**: what appears at the pointer or with the focus has to stay for 5 seconds. Nobody is asked about a `Layer`, `Popover` or `Tooltip` that some state has shown to be fine.
- **2.3.1**: the end of each state goes on for a second and a half in 90 small pictures, compared by the limits of WCAG for brightness and red. Motion takes time there, also in tests, which have none otherwise.
- **3.3.1**: nobody is asked about a field that was seen as wrong, with the reason next to it.
- **4.1.3**: a finding for a message in the color for mistakes or for success that comes while a test runs, while everything else stays, and that no screen reader says.

Over 42 programs, 40 of the examples and the two of the site, none of these has a finding, so there is no wrong alarm among them either. 1.4.12 was a question in all 42 of them and is one in 1 now, a program without views. 2.3.1 went from 19 to 5, and 1.4.13 from 12 to 10. All 42 together take 325 s of the processor instead of 301 s.

What is left for a person in these five: films, what no test and no state opens, and texts that nobody can tell from messages.

## Who answers what

55 criteria: the audit answers 20 by itself, 9 partly, and asks a person about 26. The number is how many of 42 programs still have a question about it.

| Criterion | Level | Who answers | Asked in | What |
| --- | --- | --- | --- | --- |
| 1.1.1 Non-text Content | A | partly | 31 | A picture, an icon or a control without a name. Whether the name says what it shows is a question |
| 1.2.1 Audio-only and Video-only (Prerecorded) | A | a person | 0 | Only if there is a film or a sound |
| 1.2.2 Captions (Prerecorded) | A | partly | 0 | A `Video` without captions. Whether they are right is a question |
| 1.2.3 Audio Description or Media Alternative (Prerecorded) | A | a person | 0 | Only if there is a film |
| 1.2.4 Captions (Live) | AA | a person | 0 | Only if there is a film |
| 1.2.5 Audio Description (Prerecorded) | AA | a person | 0 | Only if there is a film |
| 1.3.1 Info and Relationships | A | partly | 42 | A level of headings that is left out. New: something in a list, a list of tabs or a table that is no entry of it |
| 1.3.2 Meaningful Sequence | A | a person | 42 |  |
| 1.3.3 Sensory Characteristics | A | a person | 42 |  |
| 1.3.4 Orientation | AA | itself | 0 | No program can lock the orientation |
| 1.3.5 Identify Input Purpose | AA | a person | 33 | Only if there are fields |
| 1.4.1 Use of Color | A | a person | 42 |  |
| 1.4.2 Audio Control | A | itself | 0 | Sound that starts without being asked for |
| 1.4.3 Contrast (Minimum) | AA | itself | 0 | In every state, light and dark. New: nothing about the color of spaces |
| 1.4.4 Resize Text | AA | itself | 1 | Text at 200% in every state |
| 1.4.5 Images of Text | AA | a person | 20 | Only if there are pictures or drawings |
| 1.4.10 Reflow | AA | itself | 0 | 320 px wide in every state |
| 1.4.11 Non-text Contrast | AA | itself | 0 | Edges of controls and icons, also under the pointer |
| 1.4.12 Text Spacing | AA | itself | 1 | New: the space between words and after paragraphs too. Before, all four were a question |
| 1.4.13 Content on Hover or Focus | AA | itself | 10 | New: whether it stays for 5 seconds. Only what appeared in no state is a question |
| 2.1.1 Keyboard | A | itself | 3 | Asks about places that are only pulled, such as drawings |
| 2.1.2 No Keyboard Trap | A | itself | 1 |  |
| 2.1.4 Character Key Shortcuts | A | partly | 19 | The library does it. Asks if a program listens to keys itself |
| 2.2.1 Timing Adjustable | A | a person | 21 | Only if there is a `Countdown` or `sleep` |
| 2.2.2 Pause, Stop, Hide | A | a person | 28 | Only if there is a `Countdown`, `sleep`, `frame` or `Canvas` |
| 2.3.1 Three Flashes or Below Threshold | A | itself | 5 | New: 90 pictures of the end of each state. Only films are a question |
| 2.4.1 Bypass Blocks | A | a person | 12 | Only if there are several pages |
| 2.4.2 Page Titled | A | a person | 42 |  |
| 2.4.3 Focus Order | A | a person | 42 |  |
| 2.4.4 Link Purpose (In Context) | A | a person | 12 | Only if there are links |
| 2.4.5 Multiple Ways | AA | a person | 10 | Only if there are several pages |
| 2.4.6 Headings and Labels | AA | a person | 42 |  |
| 2.4.7 Focus Visible | AA | itself | 0 |  |
| 2.4.11 Focus Not Obscured (Minimum) | AA | itself | 1 | On the way with Tab in every state |
| 2.5.1 Pointer Gestures | A | partly | 19 | The library does it. Asks if a program listens to the pointer itself |
| 2.5.2 Pointer Cancellation | A | partly | 17 | The same |
| 2.5.3 Label in Name | A | itself | 0 | New: also words that only the running program knows |
| 2.5.4 Motion Actuation | A | itself | 0 | No program learns how the device moves |
| 2.5.7 Dragging Movements | AA | itself | 0 |  |
| 2.5.8 Target Size (Minimum) | AA | itself | 0 | New: also buttons that are held and hear of no click |
| 3.1.1 Language of Page | A | itself | 0 |  |
| 3.1.2 Language of Parts | AA | a person | 42 |  |
| 3.2.1 On Focus | A | itself | 0 | On the way with Tab in every state |
| 3.2.2 On Input | A | a person | 33 | Only if there are fields |
| 3.2.3 Consistent Navigation | AA | a person | 12 | Only if there are several pages |
| 3.2.4 Consistent Identification | AA | a person | 42 |  |
| 3.2.6 Consistent Help | A | a person | 10 | Only if there are several pages |
| 3.3.1 Error Identification | A | partly | 33 | A field that is marked as wrong without words. New: nobody is asked about a field that was seen with its reason |
| 3.3.2 Labels or Instructions | A | partly | 33 | A field without a name |
| 3.3.3 Error Suggestion | AA | a person | 33 | Only if there are fields |
| 3.3.4 Error Prevention (Legal, Financial, Data) | AA | a person | 42 |  |
| 3.3.7 Redundant Entry | A | a person | 33 | Only if there are fields |
| 3.3.8 Accessible Authentication (Minimum) | AA | a person | 33 | Only if there are fields |
| 4.1.2 Name, Role, Value | A | itself | 0 | Names, roles and what scrolls sideways. New: a slider without a value |
| 4.1.3 Status Messages | AA | partly | 42 | New: a message in the color for mistakes or for success that comes while a test runs and that no screen reader says |

## What axe finds and the audit didn't

axe-core 4.14.1 over the pages of the 38 examples that have one, in light and dark, 1280 and 390 px wide. It is a test now, in the run Site beside the other tests in browsers: `run.py --target web` with `AXE`. `axe.txt` has what it may find, which is nothing now. With all four pairs of look and width it took 68 s and 109 s with the builds, on two computers of GitHub. To stay below two minutes it now looks at two, light and wide, dark and narrow.

| axe | Where | What came of it |
| --- | --- | --- |
| `aria-required-children` | `calendar`, `player`, `sheet`, `jetsnack`, `piano_roll`, `uptime` | A mistake of the audit and of the examples. It finds these now, and the examples are repaired |
| `aria-required-attr` | `sheet`, sliders without a value | The same |
| `target-size` | `piano_roll`, buttons of 16 px | The same. The audit only knew buttons with a click |
| `label-content-name-mismatch` | 14 examples | Most are cards, whose name doesn't have all that is on them. axe wants that, and WCAG doesn't, so the test leaves the rule out. The real ones are found now: "CH 1" called "Channel 1", "Glow" called "Back to files", "Panpot" called "CC10: Pan" |
| `aria-allowed-attr` | `aria-valuetext` on pictures, headers of columns and combo boxes, `aria-selected` on cells | A mistake of the pages, which the audit can't see, because it looks at the program. Repaired in `mosaic_js` |
| `aria-required-children` | `orders`, a view that scrolls between a table and its rows | Repaired in the runtime of pages: a view that scrolls sideways between a table and its rows is a `rowgroup`, also if it is no stop for Tab, and also in a grid. All long tables had it |
| `aria-prohibited-attr` | `orca`, a `Text` with a `label` | Repaired in `mosaic_js`: a view that has a name but no role is a `group` on pages, as in the interpreter, and a `Text` an `img`, whose name stands for its words. A `Text` with `live` is a `group`, because its words are read when they change |
| `target-size` | `glow`, three lines of 16 px | The example is repaired, they are 24 px high in a window. The audit never saw them, because no test ends where they are |
| `page-has-heading-one`, `region`, `landmark-one-main`, `heading-order`, `aria-allowed-role` | 23 examples | Advice, and no criterion of WCAG |

## More contrast and forced colors

- The rules for forced colors are only in the style sheets of pages, and the audit looks at the interpreter. So it never measures these colors.
- It never looks at a program with `look.high_contrast` either. In copies of 40 examples whose themes switch it on, it found nothing more but five focus rings in `drawing_board`, and those were false alarms: the ring lies on the thin edge of the box around it, half of its thickness beside that edge, and can be seen well. It takes the best of the thickness now. The test for that hasn't run yet.
- So there is no look with more contrast for each state. What is missed without it: a fixed color on one that changes, such as white on `color.accent` in dark, which has 1.86:1 then.

## Checks

- `mosaic audit` over the 42 programs with the build of run 52844482751. Against `70781d00f` there are no new findings, and the ten false or repaired ones about labels and the small mark in `piano_roll` are gone. Six of them again with the small prelude (run 52850836138): the same findings, two of them a few lines further down because of the imports.
- The five examples that weren't among the 42: `receipts` had a finding, a text in `danger` with 3.5:1 in dark. It is in `text_danger` now, and the audit finds nothing any more.
- `mosaic check`, `fmt --check` and `test` for the examples that have changed.
- The test with axe: 38 of 38 pages are fine in run 52829145963, for `bc59c236e`. The run itself is red for the reason below. The test with two pairs instead of four hasn't run yet.
- Tests in Rust: runs 52845448151 (`mosaic_js`) and 52848409350 (`mosaic_tools`, `mosaic_cli`) each had one failure of this work, both mistakes in the test itself. They are repaired in `local/batch-1` and `local/batch-2`, and haven't run since. The three axe repairs after run 52829145963 haven't been seen by axe.

The three runs of Site here were red because of two tests of the site itself, whose repairs have come with `all-next`.
