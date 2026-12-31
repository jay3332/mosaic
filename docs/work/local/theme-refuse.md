# A theme for a part must not lose what is around it

Status: in work
Updated: 2026-12-31 UTC
Paths: `crates/mosaic_check/src/themes/nested.rs`, `crates/mosaic_ir/src/stacks/places.rs`, `site/src/theme.mos`, `spec/src/chapters/10-style.typ`

This is the way back for release 0.1.0 if themes don't lie on each other in time. `theme: B` inside of `theme: A` still replaces A as a whole. Where that loses something, it is now the error `theme.lost_tokens`, so no program can rely on it.

## What is reported

- **A token, a function or a template** that the theme around a part gives, and that would have another value if the themes lay on each other. The message names what is lost and what to write: `theme Roomy: Loud`, or all of it in one theme.
- **Across components.** `Stacks` and `Places` of `mosaic_ir` know which themes can be around a view. For this error, `Places::nested` goes back from a component to the use that led into it. Without that, what one use of a component is given would stand inside of the theme of another use. The first page of the site has such a case.

## What isn't covered

- Themes that only the running program knows, from a property or a state, and views that go through lists.
- What `render` shows in a test, unless a window or an exported component shows it too.
- Terminals: every theme for a window loses something of `TerminalTheme`.
- `look.dark` alone. `Column(theme: Roomy)` in a dark window is light, as before.
- A token of the program inside of a theme of the library: `Base` can't say it. `Base` or `BaseDark` for a part is fine everywhere.

## What has changed on the site

`Ink`, `Promise` and `Sky` say `is_bold = false`. They had it already, because they aren't inside of `First` as far as their values go, so nothing looks different.
