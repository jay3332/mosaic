# The test suite of the page runtime

Status: ready
Updated: 2026-12-30 11:00 UTC
Paths: `crates/mosaic_js/runtime/tests/`, `crates/mosaic_js/runtime/src/{service,files}.js`

`node crates/mosaic_js/runtime/tests/run.mjs` is the job *Browser runtime* in CI. It hung in `platform.page.js`, and seven of its files failed.

## Done

- **One mistake in the runtime:** removing a file could overtake what was still added to it, because both looked for the folder before they waited for their turn. The file was there again afterwards. `http.download` relies on that order when it is cancelled, so a page could keep a `.part` file. Now the turn is taken with the call. The function for it is only loaded by pages that change files.
- **The hang:** three tests in `platform.page.js` started a second program and waited for a task of the first. A new program ends all tasks of the old one, so nothing ever came. They now go on in the same program (`beside`).
- **Hidden behind the hang:** two tests used names such as `_tag` and `$what` as variables, which the build with short names refuses. Made-up voices had no `default`, which those of browsers always have. The height of a small picture was computed from the width of another one.
- `order.page.js`: the end of a program looked for the nodes of services, which have none. Then a program that stopped left what it had put off to the next one, which stopped there.
- `event.page.js`: with one command disabled, the next in the page is asked for the key, too. The test was written without it.
- `layer.page.js`: the test looked at the box around what scrolls.
- `extern.node.mjs`: the words for a file that isn't text have changed everywhere since 592540804, and only this test had the old ones.
- `scenarios.page.js`: `a_defer_that_stops` and `one_of_two_calls_stops_at_its_end` are written by hand for the runtime, as the others are.
- `secrets.page.js`: only a build for development warns, and the tests were built without that part. A first line with `with DEV` asks for it.
- **`run.mjs` can't hang any more:** a second thread ends it when a file takes longer than two minutes, and says in which test that was. It works in an endless loop, too, in Node and in a page. The files after it don't run then.

## How it was tested

- All of `run.mjs`, 24 files, 17 of them in both builds: passed twice in a row, in three minutes each on a machine that was busy with other work.
- `folders, moving and copying` 48 times each, many at once: it failed 20 times with the runtime as it was, and never with the repair.
- An endless loop in Node, one in a page and a test that nobody answers, with a limit of eight seconds: each ended with the name of its test.
- `cargo test -p mosaic_js` with `--lib`, `--test runtime`, `places`, `views`, `golden`, `needed` and `left_out`: passed. In `views`, three tests are left out that want a file.
- Only Chromium was tried. Nothing ran on GitHub.

## Questions

None.

## For others

- Since 29 December, nothing behind `folders, moving and copying` in `platform.page.js` had run in this suite, and nothing at all of that file with short names. It passes now without other changes to the runtime.
- Writing over a file (`files.write` with `overwrite`) doesn't wait for its turn, as before. If such a call is cancelled and the file is removed at once, it may still come back. Nobody has tried that.
