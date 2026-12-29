# What a page says about itself, the files beside the pages, and links that are checked

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: `mosaic_js/src/{output.rs,site,first}`, `page` in `mosaic_js/src/code/view`, `mosaic_check/src/apps/links.rs`, `mosaic_tools/src/build`

Steps 3 and 8 of [the design](../../design/websites.md#21-in-which-order), on top of [the routes](site-routes.md). **None of the Rust here was compiled, and no test has run**: the first run will find mistakes.

## What was there before this branch

| Step | Part | There | Where |
| --- | --- | --- | --- |
| 3 | `page(…)` in grammar, checker, editors | yes, all six facts | `mosaic_check/src/body/view/page.rs` |
| 3 | `title` on every target, `view.title` in tests | yes | `runtime/page.rs` in `mosaic_interp`, `declare_title` in `mosaic_js`, `views/plan.rs` in `mosaic_c` |
| 3 | `window.set_title` goes | yes, with a note that says what to write | `mosaic_check` |
| 3 | `description` in the file, for each place | yes | `output.rs` in `mosaic_js` |
| 3 | `picture`, `listed`, `about`, `also` in the file | no: checked, and then nobody read them | |
| 8 | A file for each place, with its first screen | yes, but only the first page if no place had a first screen | `with_screens` in `output.rs`, `mosaic_js/src/first` |
| 8 | No script where nothing can happen | yes, but not with a route `/*rest` | the same |
| 8 | Canonical address, Open Graph | no | |
| 8 | `404.html`, `sitemap.xml`, `robots.txt` | no | |
| 8 | Links are checked | no: only `link.nowhere`, for texts that are no address at all | `mosaic_check/src/body/address.rs` |
| 8 | `Redirect` without a script | no | |

## Done

- **What a page says**: `picture`, `listed`, `about` and `also` are in the heads of release builds. A second script in which all facts stand where the titles were is asked at each place (`Options::tells_facts`, `first/facts.rs`). On the other targets only the title has a use.
- **With `site`**: `<link rel=canonical>`, Open Graph, and the path of `site` as the place of the pages unless there is `--base` (`site/head.rs`, `build/web.rs`).
- **`404.html`** with the view of `/*rest`, or a short page, or the program if a route has a name. `/*rest` alone no longer needs a script. **`sitemap.xml`** and **`robots.txt`** with `site`. A route for a file with the same name wins (`site/{pages,files}.rs`).
- **Links**: `link.broken` is a warning of the checker for addresses that are written out (`apps/links.rs`), and an error of a release build for all on the pages, with parts behind `#`, redirects and whole addresses of the site (`site/links.rs`). It has a text, a rule, two cases and a mistake.
- **`Redirect`** alone in a route is a page with `<meta http-equiv=refresh>` and no script.
- Each place without parameters has a file, also if no first screen could be made. Places with other letters than those of ASCII have a first screen now.
- Chapter 20 of the specification, chapter 12 of the guide, the skill, and [section 23 of the design](../../design/websites.md#23-what-is-built-and-what-is-different), which says what differs and why.

Not there:

- Links in Markdown files that routes write. Links between places have no `/` at the end, though their files have one.
- The size of a picture for Open Graph, `--site`, the messages about missing or equal titles and descriptions, the module `facts`.
- `404.html`, the map and the check of links in `mosaic run` and with `--develop`.
- Forms of a page for several windows and everything else of steps 9 to 13.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

- `rustfmt` reads all changed files. `dup-methods.py` finds nothing new in `mosaic_js`, `mosaic_check` and `mosaic_tools`.
- `spec/check_grammar.py`: no problems. `spec/diagnostics.py`: `link.broken` has its text and rule.
- The command from before this branch checks and builds the program of the new tests in `pages.rs`. It showed that the first screen of a `Redirect` runs up to `router.replace`, which the new code relies on. It says nothing about the new code itself.
- New, and not run: five tests in `mosaic_js/tests/pages.rs`, unit tests in `site/{address,head,files}.rs` and `build/web.rs`, one line in `first/tests.rs`, two cases in `apps.txt`, `makes_no_page_with_a_broken_link` in `mosaic_cli/tests/program/build.rs`.

## Questions

None.

## For others

- `Page::before_script` in `mosaic_js` takes the title, the description and the other tags of a page. `with_screens` moved from `output.rs` to `site/pages.rs`.
- `Output` has `broken`, and `Options` has `tells_facts`, which only the generator itself sets.
- A build for the web of a program with a broken link fails now. No example in the repository seemed to have one that is written out; those that are put together weren't looked at.
