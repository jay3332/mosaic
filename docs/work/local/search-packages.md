# The search of the site finds packages

Status: working
Updated: 2026-12-30 22:41 UTC
Paths: site/lib/search.mjs, site/lib/packages.mjs, site/script.js, site/style.css, site/test, crates/mosaic_js/runtime/src/number.js, docs/design/tools.md

On top of `local/batch-2`.

## Done

- **The search in the bar of every page finds packages**, by their name, what they are for, and their other words. A result leads to the package on the page Packages, which marks it. Each package has an address for that, such as `packages#package-database`. They are in the same `search.json` as the pages, and the same function finds them.
- **At most 4 of the 12 results are packages.** With 700 of them, a word such as "chart" would leave no room for the pages otherwise. The page Packages has its own search for all.
- Nothing more is loaded before somebody searches, apart from 39 bytes in `script.js`.
- **Pages stop with "division by zero"**, as the interpreter and native programs do. No expected text had the old words.
- `docs/design/tools.md` says that `mosaic audit` doesn't look with more contrast, and what it misses by that.

## Measured

`search.json` of the site of today with made-up packages, whose words are random ones of the site, in bytes as they are sent (gzip):

| Packages | `search.json` | The list on the page Packages |
| --- | --- | --- |
| 0 | 356 392 | 0 |
| 1 (`database`) | 356 459 | 275 |
| 100 | 363 126 | 10 312 |
| 300 | 374 609 | 28 869 |
| 700 | 397 631 | 66 175 |

- "database" finds the package first. "sqlite" finds it second, after the example `sqlime`, with 1, 100, 300 and 700 packages. For that it got the words `sqlite`, `sql` and `storage` and a sentence with SQLite in it, because its entry isn't there yet.
- A search took 2 to 15 ms in Node, no longer with 700 packages than with one.

## Left

- **From about 500 packages on, the page Packages is heavier than the 60 kB that `site/check.mjs` allows**, and *Site* would stop there. That was so before. The addresses for the search are 3.6 kB of it at 700.
- Somebody who has already typed something into the search on the page Packages, and then goes to a package with the other one, doesn't see it if the first search hides it.

## How it was tested

- `site/test/packages.test.mjs` passes. The new test in `site/test/pages.test.mjs`, in browsers, hasn't run yet.

## Questions

None.
