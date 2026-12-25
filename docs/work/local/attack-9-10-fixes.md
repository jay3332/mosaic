# Corrections for chapters 9 and 10
Status: ready
Updated: 2026-12-25 19:14 UTC
Paths: `spec/src/chapters/08-components.typ` (one step of "Remove an instance"), `09-views.typ`, `10-style.typ`, `b-properties.typ`, two lines of `docs/design/language.md`, one of `docs/guide/13-motion.md`, `crates/mosaic_check/src/body/view/{dead,sheet,call,template}.rs`, `codes/style.rs`, `tests/cases/style.txt`, `tests/precedence.rs`, `crates/mosaic_interp/tests/components/looks.rs`, and this report

Taken over by the [third machine](machine-3.md) at 2026-12-25 18:13 UTC.

It goes on from [`attack-9-10.md`](attack-9-10.md) on `local/attack-9-10`, whose [`chapter-9-10.md`](../findings/chapter-9-10.md) has 91 findings about chapters 9 and 10. My list had 34 of them: 24 about sentences and 10 messages of the parser. This branch corrects 17. The other 17 belong to files that other branches are correcting now. I left them alone, and what I know about them is under *For others*.

The board calls this branch `local/attack-fix-views`. It has the 17 findings under *Done* and no others: what the board wants first, 9-10.2, 9-10.3, 9-10.10 to 9-10.16 and 9-10.24, isn't begun here.

**For `language-4`:** none of the findings in `comps/rules/keys.rs` is taken here, so you can have all seven: 9-10.10 to 9-10.13, 9-10.31, 9-10.32 and 9-10.66. `local/attack-7-8-fixes` and the branches after it change `keys.rs` and `walk.rs` as well.

## Done

One finding needed code:

| Finding | What changed |
| --- | --- |
| 9-10.38 | A `set max_lines = none` never did anything, and nothing said so. Now there is the warning `style.none`, which proposes `0`, any number of lines. For `focus_group` and `text_direction` it proposes to leave the `set` out, and says how to write what was meant. It also comes for an argument `none` when a template of the same call gives a value. Chapter 10 says that `none` counts as not given, and that it is a value like any other for what a component declares itself |

The fix "leave it out", which `style.overridden` has too, takes the `;` along now. Before, it made `{; set gap = space.sm }`.

In the other 16 the program is right and the text was wrong or silent:

| Finding | What the text says now |
| --- | --- |
| 9-10.39 | What a template for `View` sets is always the universal argument, also if the component takes a property of that name for itself. The algorithm "Value of a property" and `language.md` follow that |
| 9-10.47 | `animate` makes a change of place gradual when siblings came, went or changed their order. If one only changes its size, the others move at once. Also in `language.md` and the guide |
| 9-10.58 | Of several views with one `shared` name that a single statement removes, the last one in the order of the tree is linked |
| 9-10.59 | With reduced motion, the offsets, `scale`, `rotate` and `collapse` of a transition are left out |
| 9-10.60 | `Insets`, `Corners` and `Border` are in the table of what changes gradually |
| 9-10.61 | The delay of an `enter` that repeats counts only before the first run |
| 9-10.62 | Chapters 8 and 9 had an order of removing of their own. They refer to chapter 14 now, which has the one that programs follow |
| 9-10.63 | In a lazy column, the items before and after one that is held stay too. All of them go when other items are made or removed |
| 9-10.64 | Without a vertical `Scroll`, a lazy column goes by the window. Two paragraphs that said the same thing are one |
| 9-10.67 | If a theme uses several templates for a component, all count, and the last one is the strongest |
| 9-10.72 | A value that contains a token is no literal value |
| 9-10.73 | `opacity`, `scale`, `rotate` and `blur` don't reach a `Layer` that is written inside |
| 9-10.74 | Appendix B says that `hover_only` and `modal` decide whether a layer and its scrim are shown |
| 9-10.76 | The body of a function or lambda whose result is a `View` is a view block |
| 9-10.77 | `view.statement` names `let … else` |
| 9-10.78 | `Router` is in the table of built-in views, and like `Span` it takes no universal arguments |

Three sentences differ from what the findings proposed, because programs showed something more exact:

- 9-10.58: "The last one in the order of the tree" isn't always right. If two events in one frame remove the second view and then the first one, the first one is linked. So the sentence speaks of one statement.
- 9-10.63: Scrolling alone doesn't remove what was held. It stays until the list needs other items: in my program it was still there after 113px more.
- 9-10.64: That an item has to be exactly one view for `lazy` to work isn't in the text, because it is a mistake of its own (9-10.15).

## How it was tested

Before any change, I ran the commands of all 34 findings, 79 of them, with the command that GitHub built from `ab4539ea`. All 34 happen as described. With the command built from this branch, only the output of 9-10.38 is another one.

| | |
| --- | --- |
| The warning | A case in `tests/cases/style.txt`, "`none` where a weaker value counts", with four `none`s that do nothing, and others that are right. The command of `ab4539ea` finds no problems in it |
| 9-10.39, 67 | `tests/precedence.rs` has the algorithm of chapter 10 a second time, and compares it with the checker for random programs. It left out templates for `View` that set a property which the component takes itself, and allowed a theme one template for a component. Now it has both |
| 9-10.38, 39, 67 | Three tests in `mosaic_interp/tests/components/looks.rs`: `values_that_are_none`, `templates_for_any_view`, `several_templates_of_a_theme` |
| 9-10.47, 58, 59, 61, 63, 64 | Tests of the scene have wanted this for longer: `neighbors_that_grow`, `several_with_one_name`, `less_motion`, `moving_forever`, `items_stay_while_they_are_needed`, `without_a_scroll_the_window_counts` |
| The specification | `make check` in `spec/`, with Typst: 628 of 628 files accepted, 75 examples, 39 scenarios with 0 wrong, 3000 layouts with 0 that differ, appendices B and C up to date, and no problem with references |

Where only the text was wrong, the program was right before. So the new tests in `precedence.rs` and `looks.rs` don't fail without this branch. They hold the program to the new sentences.

**Speed.** Processor time of `mosaic check` for `glass.mos`, `dashboard.mos`, `sketch.mos`, `conduit` and `compass`, 21 times with each of the two commands, alternating, both built by GitHub in the same way: the medians of the ratios are 0.998 to 1.010, and the least times differ in both directions. Measured under limits, times vary.

**With the shared branch of 17:57 (`297bb2703`)**, on the third machine, Linux with 4 cores: it came in without a conflict. `cargo test -p mosaic_check` for `--lib` (91), `certain`, `library`, `lowered`, `precedence`, `random` and `spec`, and all of `mosaic_interp`, pass. Of `golden` six cases fail, the same six as in `Whole` on `603096592` without this branch: `gestures`, keys; `habits`, percentages as text, borders, fonts, and tokens as texts; `services`, an implementation that does more than its service says. `cargo fmt --check` and clippy with `-D warnings` for both crates: nothing. `make check` in `spec/` wasn't run again, because there is no Typst on this machine.

## Questions

None.

## For others

**The 17 findings of my list that I left.** All of them still happen in `ab4539ea`. What `chapter-9-10.md` proposes for them seems right to me, but I have tried none of it. This says where in the code I would begin:

| Findings | In files of | Where |
| --- | --- | --- |
| 9-10.51 | the parser | `separator` in `recover.rs`, after an argument with a name. `Avatar(name letter.from)` has to keep its message about the comma |
| 9-10.53 | the parser and the checker | `claim_strays` in `foreign/block.rs`: the fix is only likely, and takes the `;` with it. That `use` names a theme is known in `used` of the checker's `templates.rs` |
| 9-10.54 | the parser | `arg` in `args.rs` |
| 9-10.55, 9-10.57 | the parser | `stray_arg` in `foreign/block.rs` |
| 9-10.56 | the parser | `template` in `style.rs`, at the colon |
| 9-10.81, 9-10.83, 9-10.85, 9-10.91 | the parser | 9-10.83 can go through `read_as`, and 9-10.85 can use `opposite` in `foreign/uses.rs`, which makes `!hovered` of `hovered` |
| 9-10.71 | the parser | Only a sentence, in "Literals" of chapter 10 |
| 9-10.36, 9-10.46, 9-10.68, 9-10.69 | the themes in the checker | Sentences for chapter 10. 9-10.36 also needs a second place in its message |
| 9-10.45 | the layers of the scene | Only a sentence, in chapter 9 and in `language.md` |
| 9-10.65 | `compare.rs` of the interpreter | Only a sentence, in chapter 9 |

**A line in the library:** `std/ui/views.mos`, line 124, says of `animate` that it is for "size, place and look". By 9-10.47 it should say when the place counts.

**Two branches change the same lines of the text as this one.** Nothing contradicts, so both sides can stay:

- `local/moments-2`: in `language.md` the row *Motion* (its `Motions`, and my "its place when siblings come, go or change their order"), in chapter 9 the paragraph about `shared`, and in appendix B the explanation of "Affects".
- `local/space`: in chapter 9 the two new rows `Router` and `Scene3D`, and the sentence about universal arguments, which needs both: views with a box in the window, but not `Router`.

## To go on

This branch is complete. On a second one, as the Mac now has the chapters: first the serious ones that nobody has begun, 9-10.2 and 9-10.3 (right programs stop), 9-10.10 to 9-10.16 (state goes to the wrong item; `comps/rules/keys.rs` and `lazy.rs`), and 9-10.24. Then the 17 above, each with its place in the code.
