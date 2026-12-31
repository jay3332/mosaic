# Themes that lie on each other

Status: paused, for 0.2.0
Updated: 2026-12-31 UTC
Paths: `crates/mosaic_check/src/themes/piles.rs`, `crates/mosaic_ir/src/stacks.rs`, `crates/mosaic_ir/src/stacks/places.rs`, `crates/mosaic_js/src/code/view/laid.rs`, `crates/mosaic_scene/src/theme.rs`, `crates/mosaic_c/runtime`, `crates/mosaic_prove/src/exec/theme.rs`, `spec/src/chapters/10-style.typ`

`theme: B` on a view inside of `theme: A` keeps what A says and B doesn't. This is rules 1, 2, 4 and 5 of [part 2 of the design](../../design/themes.md#2-themes-lie-on-each-other). `when` in themes, `provide` of a token, tokens of packages and the panel aren't begun.

**The code for all targets is written, and nearly nothing has run.** 0.1.0 has the error `theme.lost_tokens` of the branch `local/theme-refuse` instead ([its report](https://github.com/jay3332/mosaic/blob/local/theme-refuse/docs/work/local/theme-refuse.md)). This branch comes from `local/batch-2`, and that error isn't in it.

## The rule as it is built

- The themes at a place are a pile. `theme: T` puts `T` on top. The themes that it extends come with it, down to the first one that is already there. If `T` itself is there, only `T` moves to the top.
- A token has the value of the highest theme that says it, and is calculated in the whole pile: `color.on_accent = readable(color.accent)` of `Base` follows the accent of any theme above.
- A function of a theme is the highest one among the themes that extend the one that declares it. A component has the template of the highest theme that has a `use` for it.
- The `theme:` of the root of a component lies on the `theme:` that its use gives.
- `render … with { theme: T }` gives the window `T` alone, not on that of the app.

### When the system is dark

A dark window has the dark form of its theme, and that stays below. So in a dark window, `theme: Roomy` is a dark `Roomy`, if neither `Roomy` nor a theme that it brings says `dark`. `Roomy.light`, `Roomy.dark`, `BaseDark` and `look { dark = … }` in the theme decide it, whatever the system says. **In 0.1.0 the same part is light.** That is the greatest difference for programs that exist: `if dark { BaseDark } else { Base }` with a switch of its own has to become `Base.dark` and `Base.light`.

`dark_theme` and `terminal_dark_theme` of the app, and pairs such as `Base` and `BaseDark`, stay as they are: part 4 of the design isn't wanted yet.

## How it works

**Every pile that occurs and isn't the same as its uppermost theme alone becomes a whole theme of its own.** The checker makes it, with a name that no program can write (`Roomy-2`) and a value for every token. `Program::laid` is a list of `Laid { around, theme, gives }`: on `around`, `theme` gives `gives`. What isn't in the list is the said theme itself. So a program in which nothing would be lost has an empty list, and no target does anything new for it.

| Decision | Reason |
| --- | --- |
| Whole themes, and not rows that say only what differs, as part 13 of the design has it | The targets keep their tables and only learn to look up one number. It costs size in programs with many piles: not measured yet |
| The checker makes them, not `mosaic_ir` | It has to check them too: tokens without a value, circles and contrast can be wrong in a pile only |
| Piles that can't be told apart are one theme (`classes` in `piles.rs`) | `Base` in `Loud` in `Roomy` often is just `Base` |
| 4,000 piles at most, then whole themes | A component that shows itself with themes that take turns could go on without an end |
| `T.dark` has a theme of its own where it isn't the same as the declared `TDark` (`exact_forms`) | `Base.dark` brings `Base` to the top. `BaseDark` brings only itself |
| Entries with a form (`Some(dark)`) are for the interpreter and the prover. C and the web pass them over | Their numbers of themes have the form in them already |
| On a page a place has a pair, for a light and for a dark page. `data-theme` has one name, or both joined with `-` where they differ, and the style sheet switches | HTML that is made beforehand stays right in the dark, and nothing flashes |
| `layTheme` and `showTheme` are only on pages where one `theme:` gives different themes in different places | Everything else is known while compiling |
| Numbers of themes have 16 bits in the scene and in native programs | There can be more than 255 piles with sizes of text |
| **`MOS_INTERFACE` is 72**: `mos_laid`, `laid` and `laid_count` at the end of `mos_app`, `mos_node_theme_around` | 71 is that of `local/theme-tables`, which waits for 0.2.0 too |

If native programs grow too much: `local/theme-tables` has tokens that depend on the size of text and those that depend on colors in separate rows, which saves 3 to 11 kB. This branch doesn't build on it. Both change the tables of themes in `crates/mosaic_c/src/views/app.rs`.

## What has been checked

- `cargo check --tests` without an error, once each, before the last tests were added: `mosaic_ir`, `mosaic_check`, `mosaic_scene`, `mosaic_interp`, `mosaic_rt`, `mosaic_prove`, `mosaic_fuzz` without its features. `mosaic_c` passed too, but its generator was changed a little afterwards.
- `mosaic_js` had no check that ran to its end after its last errors were corrected. So look there first: `cargo check -p mosaic_js -p mosaic_c --tests`.
- **No test has run**, in no crate, and `mosaic_cli` was never built from it. The small program of the task hasn't been seen to pass anywhere. There is no Clippy, no check of the specification, no picture and no measurement either.
- Written after the last `cargo check`, so not even compiled: `themes_on_each_other` and the change of the torture test in `mosaic_scene`, `piles` in `crates/mosaic_js/tests/looks.rs`, the new cases in `crates/mosaic_c/tests/programs`, the field in `crates/mosaic_check/tests/kept.rs`. The three new cases in `crates/mosaic_check/tests/cases/themes.txt` have no expected messages yet: `UPDATE=1 CASES=themes cargo test -p mosaic_check --test golden golden -- --exact --test-threads 1`, and read what it writes.

`crates/mosaic_js/tests/programs/themes.mos` is the place to begin: its tests say all the rules above, for `mosaic test`, the browser and native programs. `crates/mosaic_js/tests/looks/piles.mos` compares pictures, also when the window becomes dark.

## What is left

| Target | Written | Left |
| --- | --- | --- |
| Checker | Finding the piles, their values, `Program::laid` | Messages that name a pile (`report_missing`, `asked.rs`, `contrast.rs`) would show `Roomy-2`; they should use `theme_shown`. `tests/stacks.rs` has expectations for the old meaning |
| Interpreter and scene | All, with tests | Run them. `cargo test -p mosaic_interp -p mosaic_scene` with the features of the other checks |
| Pages | CSS, code, `layThemes`, `layTheme`, `showTheme` in `env.js` | Run it in browsers, also with pages that are made beforehand. The golden files must not change. The `README.md` and `CSS.md` of the runtime. For two parts that can each be inside of the other, a rule with `dark` asks only whether such a part is anywhere around it |
| Native | Tables, runtime, `mosaic_rt` | The golden files, then `mosaic_c` and `mosaic_rt`. `README.md` of the runtime |
| Terminal | The same tables. A terminal has a pile of its own at the start | Nobody has looked at one. Every theme for a window that lies on `TerminalTheme` now keeps some of it |
| Small devices | One theme paints everything, as before. Only tokens that code reads follow the piles | Decide whether that is enough |
| Prover | `themes_around`, piles in the key | Run `mosaic_prove`, and see that its times stay the same |
| Previews (`mosaic shot`, `render`, the stage) | Nothing | `--theme X` changes the theme of the app after the program was checked (`use_theme` in `crates/mosaic_tools/src/stage/script.rs`), so a pile on `X` may not be known, and the part shows the whole theme that it says. `mosaic_tools/src/why/chain.rs` looks only at the theme of the window |
| Editor | Nothing | A token shows its value in the theme of the app, as before |
| Random programs | Nested themes in `crates/mosaic_fuzz/src/make/scenery.rs` | Run ranges on pages and native |

Also left:

- **Measure**: a page and a native program with nested themes and without. A program without them has to be the same, byte for byte, but for the number of the interface.
- **Look at pictures** of the site and of `uptime`, `sonner` and `drawing_board`. Their themes are adapted: `.light` where a part has to be light on a dark device, and `is_bold = false` in `Ink`, `Promise` and `Sky`. `site/tutorials/01-timer.md` with its `Meadow` isn't adapted, and neither are the programs in the tests of `std`.
- Join `local/theme-refuse`, and take the error out again: the check in `themes/nested.rs`, its code, its cases, and what the specification and the guide say about it. `Places` has changed on both branches.
- Colors of text, the font and the ring start again at each `theme:`, as before.
