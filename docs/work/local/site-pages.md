# What a page says about itself, the files beside the pages, and links that are checked

Status: working
Updated: 2026-12-28
Paths: `mosaic_js/src/{output.rs,site,first}`, `page` in `mosaic_js/src/code/view`, `mosaic_check/src/apps/links.rs`, `mosaic_tools/src/build`

Steps 3 and 8 of [the design](../../design/websites.md#21-in-which-order), on top of [the routes](site-routes.md).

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
