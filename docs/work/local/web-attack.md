# Attacks on sites, refined types, sprites and the audit

Status: written, not compiled
Updated: 2026-12-28 15:31 UTC
Paths: `crates/mosaic_check/src/apps/routes.rs`, `crates/mosaic_check/src/body/address.rs`, `crates/mosaic_js/src/site`, `crates/mosaic_js/src/first/page.rs`, `crates/mosaic_js/runtime/src/canvas.js`, `crates/mosaic_scene/src/sprites.rs`, `crates/mosaic_tools/src/audit`, `crates/mosaic_tools/src/build/web.rs`, `crates/mosaic_tools/templates/site`

Small programs against what is new, with the command built from `ed77b1a35`. Each fault below was seen there first, unless it says otherwise.

## Done

Routes and pages:

- Files are no longer called unreachable behind `/:page`. Routes in a `for` are, if an earlier route with a name takes all of their places.
- A file and a page, or two files, with one address are an error. Before, the first was only a warning.
- A route can't have the name of a file of the build. `/app.js` replaced the script and `/index.html` the first page, without a word. A page `/404.html` ended with "is a directory".
- Circles of redirects are found with `/b/` and `/a?x=1` too, and `Redirect` to another site is reported.
- A release build looks at the links of the page for lost visitors too. A redirect from there to a missing place loaded itself forever.
- One link to another site no longer gives every page a script, and a redirect is no longer named as the reason for one.
- `link.broken` shows the link and not the route that has the same address.
- A site without a route for `/` has `noindex` and no canonical address on its empty first page, and its 404 page doesn't lead there.
- `mosaic new --template site`: each article is a page with its own title and description.

Sprites:

- A place that isn't finite paints nothing. A line one pixel high was seen in a drawing with such places. That they are its cause is read from the code, not shown.
- An angle that isn't finite turns nothing on the web either. Read from the code: there the part disappeared.

`mosaic audit`:

- The old answer stays in `audit.md` until there is a new one. The second run after a change deleted it.
- All lines of an answer stay. Those from the first line with `#` on were deleted.
- Places in both files are seen from the package. They changed with the folder in which the command ran.
- 2.4.4 asks about `href` of `Text` and `Button` as well. A program with only such links had "nothing like that".

Nothing found: refined types in loops (40 small functions), lent arguments, fixed lists, slices, enums with numbers, bit operations, `mosaic fix` for `|`, `&` and `^`, `@allow`, and the six templates otherwise.

## How it was tested

- The faults with the built command: `check`, `test`, `try`, `build --target web`, `audit`. The HTML was read, and nothing was opened in a browser.
- For lists, slices, enums and bits, `mosaic tree` and the first page of the web build had the same text. The bits also agree with a separate calculation in Python.
- The new site template was checked, tested and built with that command.
- `spec/diagnostics.py` finds no severity that differs. `spec/check_grammar.py` accepts the site template, but for everything it takes longer than 60 seconds here, so that run is missing.
- **None of the Rust here was compiled, and none of its tests has run.** `rustfmt` reads all of it. The expected lines of the new checker cases are written by hand. The change of `canvas.js` hasn't run either.

## Questions

- `link.broken` can't be allowed in a release build. So a site without a path in `site` can't link to other software on the same host, such as `/api/docs`. Is that meant?

## For others

- To run: `mosaic_check` (golden `apps` and `views`, unit tests, codes), `mosaic_js` (`pages`), `mosaic_scene` (`sprites`), `mosaic_tools` (`audit`, templates), `mosaic_cli` (`audit`, `build`, `edit`), and "draw: many parts of one picture" in `platform.page.js`.
- `apps.txt`, "a file that can't be computed": the expected lines speak of `none` and the program has `nobody`. It isn't from here and probably fails.
- Answers in an `audit.md` to 2.4.4 count as old once if there are links with `Text` or `Button`.
- A day such as `2026-02-30` is taken in an answer.
- `int[3]` or `Percent` given to a `mutating List<int>` or `int` has only `type.mismatch`, without a note why.
