# What a changed program leaves behind, what `wait idle` waits for, and who a request says somebody is

Status: written, not compiled
Updated: 2026-12-30 04:22 UTC
Paths: `crates/mosaic_interp/src/runtime/{again,remove,tasks,open,keep,drive}.rs`, `crates/mosaic_interp/src/tools/{session,lookout,credentials}.rs`, `crates/mosaic_preview/src/{preview,source}.rs`, `crates/mosaic_js/runtime/src/again.js`, `crates/mosaic_tools/src/{live/secrets,why/mod,why/updates,stage/mod}.rs`

The rules are in [tools](../../design/tools.md). These are the first two findings and the question in [http-again](http-again.md).

## Done

- **After a saved change, nothing of what was under way stays in the states.** Once it is clear that the new program can start, the old one ends as if everything was removed: tasks are cancelled, `disappear` is told, and `defer`s run. Only then is its state taken.
  - If a `defer` stops, the others run all the same, the change goes through, and `mosaic run` writes the message with the places in the old source. `Restored.stops` has them.
  - What a `defer` starts anew is cancelled at its first wait.
  - All of it together may take 20 million steps, so an endless `defer` can't hold up `mosaic run`.
  - If the new program can't start, nothing of the old one was touched.
- **Pages do the same** before they are loaded again. The next page writes what has stopped to the console.
- **Sockets are closed** when a program goes back to an earlier state, where no `defer` runs, as answers in parts were already.
- **`wait idle`** waits for `http.events`, but not for `http.subscribe`, a socket that only listens, or `keep_awake`.
- **Tools hide who a request says somebody is**: the values of `Authorization`, `Proxy-Authorization`, `Cookie` and `Set-Cookie`, however the name is written, and the password in `https://ana:hunter2@example.com`. This is in `without_secrets` and `hide_secrets`, which `live`, `try`, `why`, `profile` and `wait text` use. The query of an address, what a program takes out of a header, and what `mosaic test` says about an `expect` stay as they are, and the document says so.
- `mosaic why` hid no password in the name of the view that it answers about: the result of the call was thrown away.

What programs have to change: nothing.

## How it was tested

**Nothing here has been compiled, and no test has run.** The programs in the tests were checked and formatted with the command of *Tool* 52673281990, which doesn't have these repairs. With it the faults were seen: after a saved change `router.push` did nothing, `is_busy` stayed true and `arrivals.waiting` kept a dead entry, `wait idle` with `http.events` wasn't idle after 10 s, and `state --live` and `try` showed headers and passwords in addresses.

New tests:

- `crates/mosaic_interp/tests/under_way.rs`: a route, `is_busy`, `arrivals.place()` and a socket after a change, a program that can't start, a `defer` that stops, starts anew or never ends, and what is waited for.
- `no_connection_from_before_stays_open` in `crates/mosaic_interp/tests/bodies.rs`.
- `crates/mosaic_js/tests/again.rs` with `again/again.js`: the same in a page. It needs a browser.
- In `crates/mosaic_interp/src/tools/credentials.rs`, and `what_a_request_says_about_somebody` in `crates/mosaic_tools/src/stage/trying/tests/secrets.rs`.

## Not confirmed

- A task that has stopped by itself lost its `defer`s then, so what they should have set back stays.
- Two `defer`s of one call: if the inner one stops, the outer one doesn't run.
- In pages, `await (f(), g())`: if one stops while it ends, the `defer`s of the other don't run. And an endless `defer` freezes the page, because nothing counts steps there.
- No `watch` hears of what changes at the end.
- The playground doesn't show `Restored.stops`.

## For others

Whoever joins this with `local/secrets` (or `local/services`, which has it):

1. `crates/mosaic_js/runtime/src/again.js`, `crates/mosaic_tools/src/stage/trying/tests/secrets.rs` and `docs/design/tools.md` conflict. Keep both sides.
2. The messages of stops go into `sessionStorage` and the console of the next page, and can have a typed password in them. In `writeState`, those for which `hasPassword(why)` is true need another text. `again/passwords.js` is the place for a test.
3. `end_all_code` in `runtime/again.rs` gives its stops without going through `settle`, so `stop_without_secrets` has to be called on each of them there.
