# The guide for people from Flutter, Compose, Vue and Svelte

Status: working
Updated: 2026-12-25 00:42 UTC
Paths: `docs/guide`, `crates/mosaic_tools/src/docs/words.rs`

On [the third machine](machine-3.md).

## Done

**Guide**

- `from-flutter-and-compose.md` and `from-vue-and-svelte.md`, 1,158 and 1,177 words with the code. Each has one component in three languages, a table of what is what with the chapter for it, what works differently, and what trips people up. Contents and the other two pages link to them.
- `from-swiftui.md` said that space outside of the background is `margin`. There are no margins, so it says `gap` now.
- The box in `README.md` said that the commands for packages are being written. `add`, `remove` and `update` work, and it says so.

**`mosaic docs`**

- A test goes through 167 names from elsewhere: 21 of React, 32 of SwiftUI, 32 of Flutter, 18 of Compose, 20 of Vue, 14 of Svelte and 30 of CSS. The table is `NAMES_FROM_ELSEWHERE` in `tests.rs`. For 134 there is one right place, which has to come first. For 33 there are several, such as `mount` and `defer` for `DisposableEffect`, and all of them have to be among the first three.

| | Before | Now |
| --- | --- | --- |
| Right by the rule of the test | 51 | 167 |
| First result is a right one | 56 | 162 |
| Nothing found | 14 | 0 |

- What it took. A name can need several of these:
  - Other words in `words.rs`. Without the new ones, 69 of the 167 are right. A name is one word in small letters there: `usestate`, `vif`.
  - A small rule in the search. A name with several parts or a sign in front (`useState`, `justify-content`, `@State`, `v-if`, `bind:value`) is first looked up as one word among the other words. Only if nothing in the library or the package has that name itself, so a `set_state` of your own still comes first. Without this rule, 108 of the 167 are right.
  - What every view takes (`pad`, `radius`, `width`, `on click`) is found by its name. Before, `mosaic docs radius` didn't lead to it. 25 names lead there.
  - Four new pages in `language.md` of the command: `children`, `self.width, self.height`, `pad, gap` and `align, justify`. 18 names lead there.
- `useState` leads to `state`, which had a page already, as all keywords do. No chapters of the guide are in the search, and none were needed.
- An example of an argument is a line that uses it on a view, and a result without a description shows its declaration.

## How it was tested

On the third machine, with others building at the same time. The shared branch at `d8222c1` is in it.

- `cargo fmt -p mosaic_tools --check` and `cargo clippy -p mosaic_tools --all-targets --no-deps -- -D warnings` have nothing to say.
- `cargo test -p mosaic_tools`: 100 pass, `every_template_is_right` fails, because the checker doesn't know `Router`. `cargo test -p mosaic_cli`: `new_packages_have_no_problems` fails for the same reason, the others pass. In a copy of the shared branch alone, the same two fail.
- `docs/guide/check.py`: "73 programs in 25 chapters, no problems". `skills/check.py`: "23 examples in 8 files, no problems".
- No existing test was changed to expect less. `examples_of_the_language_are_right` also accepts the kind `argument`, which the new pages have.
- Searches with the command from before and the one from now, read by hand where they differ:

| | Asked | Another first result | Others among the first three |
| --- | --- | --- | --- |
| Ordinary searches, such as `pick a date` | 79 | 7 | 4 |
| More of them | 48 | 16 | 11 |
| "… view", such as `web view` | 10 | 0 | 2 |
| Names of the library and the language | 341 | 7 | 37 |

- The 7 names of Mosaic with another first result are those of the new pages. The 7 ordinary searches are `animation`, `sticky header`, `context menu`, `responsive`, `test a component`, `resize` and `hover`, and I find each of them as good or better.
- A little worse: `user` finds `Avatar` first as before, but then also `focus` and `router`, because `useref` and `userouter` begin with it.
- The Vue and Svelte code was compiled with Vue 3.5.48 and Svelte 5.63.0, without warnings. That a component there can change the inside of an object of its parent was tried in both.

**What nobody has tried:**

- The Dart and Kotlin code was never compiled: there is no Flutter and no Compose here.
- The documentation of Vue and Svelte can't be reached from this machine. What the page says about them, apart from what was tried, is from memory. For Flutter and Compose, the defaults of `Row` and `Column` in Flutter, `rememberTextFieldState` and Navigation 3 were looked up, the rest is from memory.
- What the pages say about how Mosaic behaves when it runs (what is updated, what is stopped, how a row shrinks) follows `language.md` and the chapters. The checker accepts the programs, but nobody has seen them on a screen.

## Questions

1. `useCallback` leads to `func`, and `BuildContext` to `context`. In Mosaic nothing is needed for either. Is that right, or should there be a page that says so?
2. `pad, gap` and `align, justify` are pages of the language now, though they are arguments of the library. I did this because the library has no descriptions for them (see below). Should they move there once it has?

## For others

- **`std/ui/views.mos`**: many arguments of `View` have no `///`: `pad` and its sides, `align_self`, `background`, `border`, `radius`, `shadow`, `opacity`, `blur`, `scale`, `rotate`, `enter`, `exit`, `role`, `label`. Neither do `gap`, `align` and `justify` of the containers. `mosaic docs opacity` can only show the type.
- **`docs/design/tools.md`**, line 29, says that `mosaic docs` shows the library and the package. The language is there too.
- **`docs/design/language.md`**, line 379, says that nothing is inherited except `color`, `font` and `text_align`. Line 382 says that `focus_ring` is inherited.
- **The checker** doesn't know `Router`, so a new package with the template of a site has an error at once: `mosaic new "my site" --template site`, then `mosaic check`.
