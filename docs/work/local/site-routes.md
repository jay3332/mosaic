# Routes of lists, files, redirects and the site

Status: ready
Updated:
Paths: `for` around routes in `mosaic_syntax`, `mosaic_check/src/apps/{routes,site}.rs`, `mosaic_check/src/body/view/routes.rs`, `App` in `mosaic_ir`, routes in `mosaic_interp`, `mosaic_c` and `mosaic_js`, `mosaic_tools/src/build/web.rs`, `std/core/{url,services}.mos`

Step 2 of [the design](../../design/websites.md#21-in-which-order). Of all crates, only `mosaic_syntax` was compiled (`cargo check`, with its tests). **Nothing else was compiled, and no test has run**: the first run will find mistakes.

## Done

- `for post in posts { route "/${post.name}" => PostPage(post: post) }`, also one in another, in parser, formatter, tree, language server and the grammar for editors. Each item is a page of its own, with its own state.
- A route with a text or `Bytes` is a file. `http.get("/all.json")` finds it on every target and in tests. A build for the web writes it beside the pages, and `mosaic run` serves it. A link to one is followed by the browser.
- `Redirect(to: …)`, `site` in the `app`, `url.full` and `url.slug`. `Markdown(pictures: .own)` takes pictures of the `site` as its own.
- Places in all targets: `Route.places` has the address of every item. The first screen on the web is written for each.
- Messages: `route.constant`, `route.duplicate`, `route.address`, `route.kind`, `route.file_name`, `route.circle`, `site.address`, `site.missing`, each with a text, a rule, a case and a mistake.
- Chapters 3, 15 and 20 of the specification, chapter 12 of the guide, the skill, and what is different from the design in [its section 23](../../design/websites.md#23-what-is-built-and-what-is-different).

Not there:

- `parser.c`, `grammar.json` and `node-types.json` of `tree-sitter-mosaic` are the old ones: the workflow `grammar.yml` has to make them.
- `router.push("/feed.xml")` doesn't open a file. A circle of redirects in a `for` isn't found.
- With step 8: the map of the site, `robots.txt`, 404, the check of links, `Redirect` without a script. With step 12: `route.language`.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

- `cargo check -p mosaic_syntax --tests`: clean. Its goldens for routes were written by hand and haven't run.
- `python3 spec/check_grammar.py`: no problems. `python3 spec/diagnostics.py`: no code of this step is without a rule or a text.
- An older command ran the new functions of `std` in a copy: `url.slug`, `url.full` without a `site`, and `Redirect` are right.
- New, and not run: `crates/mosaic_interp/tests/library/routes.mos` (also in `TESTED` of `mosaic_js/tests/views.rs`), eleven cases in `apps.txt` without the lines that are expected, one test each in `platform.page.js` and `runtime/routes.rs`, unit tests in `apps/{routes,site}.rs`.

## Questions

None.

## For others

- `App.routes` of the IR is a list of `Route` and no longer of pairs, and `App` has `files`, `own_answer` and `site`. In the syntax tree, `App.routes` can have a `for` in it: `all_routes()` gives all of them.
- `http` consumes `system` now, to know whether a server is there that has the files.
