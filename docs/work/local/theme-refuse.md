# A theme for a part must not lose what is around it

Status: ready
Updated: 2026-12-31 02:05 UTC
Paths: `crates/mosaic_check/src/themes/nested.rs`, `crates/mosaic_ir/src/stacks/places.rs`, `site/src/theme.mos`, `spec/src/chapters/10-style.typ`

In 0.1.0, `theme: B` inside of `theme: A` replaces A as a whole. In 0.2.0 themes lie on each other, and B keeps what A says and B doesn't. Where the two would give different values, it is now the error `theme.lost_tokens`, so no program relies on the meaning of 0.1.0. The work for 0.2.0 is on the branch `local/theme-piles`.

## What is reported

- **A token, a function or a template** that the theme around a part gives, and that would have another value if the themes lay on each other. The message names what is lost and says what to write: `theme Roomy: Loud`, or all of it in one theme. If the theme around is made from the one for the part, that would be a circle, so the message asks for a theme that extends the one around.
- **`Framed(theme: Loud)`** where the root view of `Framed` has a theme itself. In 0.1.0 the theme of the use takes the place of that one, and what it says is lost without a word. The message says which token, and to put `Framed` into `Column(theme: Loud) { … }`.
- **Across components.** `Stacks` and `Places` of `mosaic_ir` know which themes can be around a view. For this error, `Places::nested` goes back from a component to the use that led into it. Without that, what one use of a component is given would stand inside of the theme of another use. The first page of the site has such a case.

## Does a program without the error mean the same in 0.2.0?

**Yes, but for the cases below.** The check asks for each token, function and template which theme gives it, with both rules. If it is the same theme everywhere, then it is the same expression everywhere, and so the same value, also for what is made from other tokens. These are the exceptions:

| Case | 0.1.0 | 0.2.0 | What to write for both |
| --- | --- | --- | --- |
| **`theme: Roomy` in a dark window**, and `Roomy` doesn't say `look.dark` | light | dark, like the window | `Roomy.light`, or `look { dark = false }` |
| `Framed(theme: Loud)`, where the root of `Framed` has `Loud.dark` | light | dark | `Framed(theme: Loud.dark)` |
| `theme: BaseDark` inside of a theme of the program | the look of the library, dark | By the design only `dark` changes, and the accent stays. **`BaseDark` has to bring `Base` with it in 0.2.0**, as `Base.dark` does, and then it is the same | Nothing |
| `theme: Base` around something that reads a token of the program, such as `color.tile`, inside of a theme that gives this token another value than the one that declares it | the value of the theme that declares it | the value of the theme around | A theme of the program for this part |
| A `theme:` from a property or a state, one in a view that a list holds, one that only a test renders, or a component inside of itself | not known while compiling, so not reported | what is around stays | Themes that extend each other |
| In a terminal, a theme for a window | nothing of `TerminalTheme` | what it doesn't say comes from `TerminalTheme` | Not known yet |

The first one is the greatest: it is every program with a `theme:` for a part that follows the system's light and dark elsewhere. An error for it would reach `if dark { BaseDark } else { Base }` with a switch of its own, which many programs have, so it isn't one. The guide says to write `.light`.

## What has changed on the site

`Ink`, `Promise` and `Sky` say `is_bold = false`. They had this value already, so nothing looks different.
