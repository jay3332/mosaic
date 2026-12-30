# What a changed program leaves behind, what `wait idle` waits for, and who a request says somebody is

Status: written, not compiled
Updated: 2026-12-30 04:35 UTC
Paths: `crates/mosaic_interp/src/{stack,exec,exec/slow,code/chunk,compile/stmt}.rs`, `crates/mosaic_js/runtime/src/task.js`, `spec/model`, `crates/mosaic_interp/src/runtime/{again,remove,tasks,open,keep,drive}.rs`, `crates/mosaic_interp/src/tools/{session,lookout,credentials}.rs`, `crates/mosaic_preview/src/{preview,source}.rs`, `crates/mosaic_js/runtime/src/again.js`, `crates/mosaic_tools/src/{live/secrets,why/mod,why/updates,stage/mod}.rs`

The rules are in [tools](../../design/tools.md). These are the first two findings and the question in [http-again](http-again.md).

## Done

- **After a saved change, nothing of what was under way stays in the states.** Once it is clear that the new program can start, the old one ends as if everything was removed: tasks are cancelled, `disappear` is told, and `defer`s run. Only then is its state taken.
  - If a `defer` stops, every other one runs all the same, also further out in the same call and in the calls beside it. The change goes through, and `mosaic run` writes the message with the places in the old source. `Restored.stops` has them.
  - What a `defer` starts anew is cancelled at its first wait.
  - All of it together may take 20 million steps, so an endless `defer` can't hold up `mosaic run`.
  - If the new program can't start, nothing of the old one was touched.
- **Pages do the same** before they are loaded again. The next page writes what has stopped to the console.
- **Sockets are closed** when a program goes back to an earlier state, where no `defer` runs, as answers in parts were already.
- **What stopped is told without passwords**, those that were typed and those that the service `secrets` keeps. A page doesn't store such a message at all.
- **`wait idle`** waits for `http.events`, but not for `http.subscribe`, `location.follow`, a socket that only listens, or `keep_awake`.
- **Tools hide who a request says somebody is**: the values of `Authorization`, `Proxy-Authorization`, `Cookie` and `Set-Cookie`, however the name is written, and the password in `https://ana:hunter2@example.com`. This is in `without_secrets` and `hide_secrets`, which `live`, `try`, `why`, `profile` and `wait text` use. The query of an address, what a program takes out of a header, and what `mosaic test` says about an `expect` stay as they are, and the document says so.
- `mosaic why` hid no password in the name of the view that it answers about: the result of the call was thrown away.

- **Running programs stay as they were.** After a stop, no `defer` runs (chapters 6 and 14 of the specification). Two new scenarios in `spec/model` hold the interpreter, native programs and pages to it: `a_defer_that_stops` and `one_of_two_calls_stops_at_its_end`.

What programs have to change: nothing.

## How it was tested

**No Rust or JavaScript of this has been compiled or run here.** The two scenarios were: the model gives their logs, and the command below prints the same. The programs in the tests were checked and formatted with the command of *Tool* 52673281990, which doesn't have these repairs. With it the faults were seen: after a saved change `router.push` did nothing, `is_busy` stayed true and `arrivals.waiting` kept a dead entry, `wait idle` with `http.events` wasn't idle after 10 s, and `state --live` and `try` showed headers and passwords in addresses.

New tests:

- `every_defer_runs_though_another_one_stops` and `a_stop_at_the_end_has_no_password` in `crates/mosaic_interp/tests/under_way.rs`, and `crates/mosaic_js/tests/again/passwords.js` for both in a page.
- In the same file of `mosaic_interp`: a route, `is_busy`, `arrivals.place()` and a socket after a change, a program that can't start, a `defer` that stops, starts anew or never ends, and what is waited for.
- `no_connection_from_before_stays_open` in `crates/mosaic_interp/tests/bodies.rs`.
- `crates/mosaic_js/tests/again.rs` with `again/again.js`: the same in a page. It needs a browser.
- In `crates/mosaic_interp/src/tools/credentials.rs`, and `what_a_request_says_about_somebody` in `crates/mosaic_tools/src/stage/trying/tests/secrets.rs`.

## Not confirmed

- A task that has stopped by itself lost its `defer`s then, so what they should have set back stays.
- A function that isn't cancelled but called by a `defer` or `disappear`, and stops: its own `defer`s run in pages and not in the interpreter.
- In pages, an endless `defer` freezes the page, because nothing counts steps there.
- No `watch` hears of what changes at the end.
- The playground doesn't show `Restored.stops`.
