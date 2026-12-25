# From right to left, and how lines break
Status: joined
Updated: 2026-12-25 12:16 UTC
Paths: this report; `crates/mosaic_text`, `crates/mosaic_layout`, `crates/mosaic_scene` where it lays out texts, `std/icons`, `tools/icons.py`; the CSS of texts and icons in `crates/mosaic_js`; the texts in `crates/mosaic_prove`; chapters 11, 12 and one sentence of 13 of the specification, and `docs/design/css-mapping.md`

On [the fourth machine](machine-4.md). It begins at `local/words`, which is ready, because both change `std/ui`.

## Done

**From right to left**

- **A window runs in the direction of the language in which the program is shown there**, not in that of the system. A program that knows only English runs from left to right on an Arabic computer, too. A program without a language from right to left has nothing of this in it: `direction` is a constant there.
- **Each text has its own direction**, that of its first letter. A text without a letter, such as `+49 30 1234`, runs from left to right. `text_direction` sets it by hand. `text_align: .start` is the side of the layout, so a column with texts in two languages has one edge.
- **Icons**: the 83 that point along a line, such as `.send`, `.undo` and `.list`, turn round, and `mirror: false` stops it. I looked at each one both ways; the list and the reasons stand in `tools/icons.py`. As decided for `library-3`, `.arrow_back`, `.arrow_forward`, `.chevron_back` and `.chevron_forward` are new and follow the line. What has `left` or `right` in its name shows that side everywhere. `rotate` comes first and the mirror second, so the arrow of an open folder points down in both directions.
- **Keys**: the arrow to the end of a line runs `increment`, in the scene and on the web, as decided for `library-3`.
- **The library in Arabic and Hebrew**: I looked at pictures of all components. Charts begin at the start of a line now, also what a `draw` paints. `Donut` stays clockwise, and gradients keep their angle. In eight places the library chose an arrow by `direction`; it doesn't have to any more.

**Lines**

- A line can break before a sign that begins a word, as in `use .dark`. Spaces have a width where somebody typed several. A `Span` whose lines aren't higher doesn't make the line higher.
- `wrap: .balance` makes up to six lines about equally long, `wrap: .off` keeps a text or a `Span` on one line, and `raise` lifts a `Span`.
- An `Icon` without a `size` is as high as a line of the text around it. The line of a high `TextInput` is in the middle.
- A word that is too long for a `Row` breaks, and `max_lines: 0` means any number.

All of this is the same in the interpreter, natively, in terminals where it makes sense, and on the web. The prover knows it, too. The rules stand in chapters 11 and 12, and what browsers need for them in [`css-mapping.md`](../../design/css-mapping.md).

## How it was tested

| What | Result |
| --- | --- |
| Chromium against the interpreter: `mosaic_js --test views shows_the_same`, each page after each click and key | The same. New is a page in Arabic with a slider, a tree, tabs, a chart and pages, used with the keys |
| A native program against the interpreter, 40 random steps with address checks | That page passes, and so do all programs of the test `library` |
| The prover's proofs against random real layouts: `mosaic_prove --test agree` | Three new components in `tests/cases/text.mos`: long words, held lines, icons beside a field |
| Unicode's own tests for directions and line breaks, in `mosaic_text` | Pass. Left out are the places beside a sign that begins a word, where our lines break on purpose and Unicode's don't |
| The tests in `std/ui` for charts, dates, panes, pickers and lists | 1, 12, 22, 6 and 23 pass |
| All tests of the crates that I changed, on this machine (Linux container, 4 cores, gcc and clang), also of `mosaic_tui`, `mosaic_rt`, `mosaic_play` and `mosaic_preview`, and of `mosaic_c`, `mosaic_cli`, `mosaic_rt`, `mosaic_lsp`, `mosaic_mcp` and `mosaic_bind` on GitHub (`Try`, run 51777982115) | What is red is red on the shared branch at `6cefacd0`, too (`Whole`, run 51777532051, and `CI`, run 51777531998), but for five, which are named below |

Three of the five can't be seen on GitHub, because the job `Web` has no browser. None of them comes from this branch:

- `mosaic_js --test seams rules_between_the_parts`: `self.width` of a component isn't followed if its root is another component. It is red with the shared branch on this machine, too.
- `mosaic_js --test seams keys_scroll_in_tests`: `tests/programs/keys.mos` says `on key(k) if …`, which is designed and not built.
- `mosaic_js --test views scenarios`: `a_root_that_is_replaced.mos` has the error `layout.cyclic`.
- `mosaic_cli --test terminal every_example_runs`: chance decides whether a frame of `ports/fluid` takes more than ten seconds. On this machine it was red in 5 of 11 runs with this branch and in 4 of 11 with the shared one at `dcc1c2a2`. `8d16ae58b` on another branch corrects it.
- `mosaic_c --test programs examples`: two programs are called `chat`, and two tests that ran at the same time used one folder for both. Each test has a folder of its own now.

**What pages cost**, release builds with this branch and with `c5450fdd`, compressed with `gzip -9`:

| Page | Style sheet before | Now | Script before | Now |
| --- | --- | --- | --- | --- |
| `hello` | 567 bytes | 605 | none | none |
| `counter` | 1,270 | 1,307 | 4,494 | 4,477 |
| `todo` | 3,561 | 3,609 | 20,877 | 20,848 |
| `dashboard` | 3,931 | 3,981 | 32,768 | 32,773 |
| `settings` | 4,518 | 4,564 | 27,857 | 27,790 |

The 40 to 50 bytes are the reason that a text from a user in another direction is shown right on every page: `unicode-bidi: plaintext` for all, `text-align: left` for the body, and long words in rows. No page can know its texts before, so all have them.

## Questions

1. **A name that says `left` or `right` shows that side**: you decided it for `arrow_` and `chevron_`. I did it for all 124 icons with such a name, so that there is one rule. `.panel_left` for a sidebar is then on the wrong side in Arabic, unless a program chooses it by `direction`. Do you want `.panel_start` and `.panel_end` as well? I would wait until somebody asks.
2. **`hyphens`**, which [additions 21](../../design/additions.md#21-what-the-third-round-of-the-look-asked-for) names beside long words, isn't there: nothing in the language has this name yet, and it needs a list of patterns for each language. A long word breaks between any two letters. Is that enough for now?

## For others

- **`wrap: .off`, not `.none`**: an `enum` can't have a case `none`. The enum is called `TextWrap`, like `TextAlign`, so that `mosaic docs Wrap` still leads to `Flow`.
- **`MOS_INTERFACE` is 15**, since `effects-3` has 12, `library-2-grid` takes 13 and `moments-2` 14. `mos_app` has a new last field, `right_to_left`, a function that says in which direction the language runs. `Look.rtl` of the interpreter is an `Option`: `None` goes by the language.
- **`mosaic_js`**: the rules for a text and its sides are in `css/look.rs`, `css/finish.rs` and `css/layout.rs`. `tests/views.rs` knows what Chromium doesn't list: `aria-current` and `aria-sort`. It leaves out `examples/apps/stack`, which draws its pieces at random.
- **`site/shots/painter`**, `mosaic_preview`, `mosaic_play` and `mosaic_tools` give the interpreter the direction as an `Option`, too.
- **`direction` for a single view**, which `pages` asked for, comes on a branch of its own, `local/direction`. It runs in the layout and the scene already.
- **`mosaic_tui` and `mosaic_tools`** know the four new icons: a character in terminals, and the words with which people search.
- **A defect in native tests that isn't corrected**: `test "…" with { locale: … }` reaches what the test itself writes, but not what it renders. `views/testing.rs` in `mosaic_c` doesn't look at `Test::contexts`. `locale_views.mos` shows it.
- **`local/lib4-asset-whole`** changes `tools/icons.py`, too, and its `std/icons/all.mos` needs the four new names: `python3 -I tools/icons.py std/icons/lucide.mos` writes it.
- **`mosaic_layout/tests/least.rs`** expects something else in one place, because a long word in a `Row` breaks now.
- A test of mine for `words` expected `1’1234.5` in Switzerland. ICU 78.3 writes `1'234.5`, as our data do. The test is corrected.
