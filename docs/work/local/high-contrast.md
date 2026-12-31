# More contrast for whoever asks for it

Status: ready
Updated: 2026-12-31 00:17 UTC
Paths: std/ui/theme.mos, std/ui/buttons.mos, std/ui/basics.mos, crates/mosaic_abi/src/text_size.rs, crates/mosaic_ir/src/stacks.rs, crates/mosaic_ir/src/opt/constants.rs, crates/mosaic_check/src/themes, crates/mosaic_check/src/codes/style.rs, crates/mosaic_interp/src/runtime, crates/mosaic_preview, crates/mosaic_c, crates/mosaic_rt, crates/mosaic_js/src/css, crates/mosaic_shell/src/windows/settings.rs

People can ask their system for more contrast: Increase Contrast on macOS and iOS, the contrast themes of Windows, high contrast text on Android, the settings of GNOME and KDE, `prefers-contrast` on pages. `mosaic_shell` knew that on every system, and nothing passed it on: no theme and no program heard of it.

## The design

- **One new token, `look.high_contrast`**, beside `look.dark`. It is `false` in `Base`, and `true` in every theme while the person asks for more contrast. `Base` makes its colors from it, so a program with `Base` follows without a line.
- **A program's theme answers with `if look.high_contrast { … } else { … }`**, and views can ask in the same way. What a theme says without asking stays as it is. A theme can say `high_contrast = true` itself, and is always so then.
- **Inside it is one more step, as for the size of text.** All themes are there once more, with this token true. They come behind the others, and whoever runs the program only adds a number. Pages have a rule `@media(prefers-contrast:more)` with the tokens that differ.
- **`mosaic check`** looks at the pairs of colors of a program's own themes in this form too, for 4.5 and 3 as everywhere, once the usual form is right. It warns with `theme.high_contrast` and shows the line to write. It isn't an error, because the program is right for everybody else, and `mosaic audit` doesn't count it.
- Terminals and devices have no such setting.

`when high_contrast` in themes, as in [themes](../../design/themes.md), can later be written on top of it. It isn't needed for this.

## Done

- **Selected text in a gray dark theme was hard to read.** People meet this today, without this branch: with `vividness = 0.0` the text had 3.9 to 4.3 against what is behind selected words. Now it has at least 4.7. For that, the ground of selected words is a little weaker in all dark themes: `color.selection` is the accent at 38% in place of 45%. On `surface` in the blue of `Base` that is `#193460` in place of `#1a3b6d`, and the text on it has 10.7 in place of 9.6. Pictures of dark programs with selected text change by that.
- **The contrast test looked at light themes only.** `render X() with { dark: true, theme: Y }` shows the light form of `Y`, as the findings about chapter 18 to 20 say. The test names the dark forms now, and that is how the fault above was found.
- **`look.high_contrast`** as above, in the interpreter and the preview, in native programs, in programs that draw into a canvas, and on pages. It changes while the program runs.
- **`Base` with more contrast:** words have at least 7 against their ground, and edges and marks 4.5 on everything that they can stand on. `accent` and `danger` are darker in the light and lighter in the dark, so what is on them can be read too. Hairlines are as strong as outlines, and what is chosen has the color of the accent. A test in `std/ui/theme.mos` calculates it for five themes, each in light and dark. It failed when one color was made weaker.
- Edges of `Button` and `Card` were calculated in the component. They follow now too.
- **Windows:** a contrast theme says itself whether it is dark. The setting for light and dark apps doesn't count while one is on.
- The number of the C interface was 66 on this branch, and is 67 since it was joined with others.

## Forced colors on pages

Looked at in the specification of CSS and in our style sheets, not in a browser. With a contrast theme of Windows, browsers replace the colors of texts, grounds, borders and outlines with the few of the system, and leave out shadows. So what is only a ground or a shadow is gone:

| What | With forced colors |
|---|---|
| Texts, icons, borders of fields, buttons with an edge, the box of a `Checkbox`, the circle of a `Radio`, the thumb of a `Slider` | stay |
| The ring of the focus, also in rows, where it is a shadow | stays: the clear outline there gets a color. In a list that cuts off what is outside, a part of it can be missing |
| **`Switch`** | **gone**: track and knob are grounds, and the edge is a shadow. Its words and what assistive technology says stay |
| **`Progress`**, and the track of a `Slider` | **gone** |
| **What is chosen in `Segments`**, and rows that are chosen | **looks like the others** |
| Lines that are boxes with a ground, such as under tabs and in a `Divider` | gone |

Nothing of this is repaired here. A repair needs a browser with forced colors to look at. The smallest one is probably an edge in place of the shadow for `Switch`, clear edges for the others (browsers give clear ones a color), and the system's `Highlight` for what is chosen.

## How it was tested

- With a command built before this branch, on copies of `theme.mos`: the test of contrasts, `mosaic check`, and a picture of controls in all four forms.
- With the command of this branch (Tool, run 52783807633): a small program with a theme of its own and a part in another theme. Its page has the rules for more contrast, in the light, in the dark and in the part, with only what differs. `mosaic check` finds a white `on_accent` that is right as usual and has 1.9 in the dark with more contrast.
- New tests of Rust for the interpreter, the checker, the style sheet, and the program `larger`, which runs in the interpreter and as C. They have passed in runs 52846813113 (interpreter), 52847972113 (checker) and 52851064306 (pages).

## Not confirmed

- Nobody has seen it with the setting of a real system.
- The colors for data in charts are as before, for 3 against the ground.
- `mosaic prove` shows its statements with the usual colors only. Sizes and texts are the same with more contrast.
- On a page, code that draws into a `Canvas` with a color of the theme has the setting from when the page began. Styles follow at once.
- The tools can't show a program with more contrast yet, apart from a theme with `high_contrast = true`.
- A program in a library that another one embeds isn't told of it, as with the size of text.

## Questions

None.

## For others

- `faded` lines of the library stay weaker than 4.5: the edge of a quotation, the axis of a chart, the line of a splitter under the pointer.
