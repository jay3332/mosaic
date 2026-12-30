# Event streams that connect again, and uploads

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 04:00 UTC
Paths: std/core/services.mos (`subscribe`, `upload`, `Events`, `TestHttp`), `crates/mosaic_rt/src/services/http`, `crates/mosaic_rt/web/mosaic.js`, `crates/mosaic_js/runtime/src/{answers,service}.js`, `crates/mosaic_tools/src/run/system/{http,parts}.rs`, `crates/mosaic_check/src/{lang,body/options}.rs`

The design, with the reasons, is in [cores](../../design/cores.md#10-http). `MOS_INTERFACE` is 46.

## Done

- `http.subscribe(request, event:, problem:)` connects again by itself. What the standards ask for is more than 100 lines, so it is in the library. [async](../../design/async.md) keeps its answer for all other retries.
- `http.upload(request, sent:)` tells how much of a body has left. On pages, only this goes through `XMLHttpRequest`.
- The `timeout` of all requests in parts and of `upload` begins again while the body leaves. Before, a large body with a slow connection was a `.timeout`.
- `TestHttp` has `refuse(status, headers)` and `take(size)`.
- Pages send headers in UTF-8, as native programs do on Linux and Apple's systems. Before, a character such as `日` in a header made the request fail in a browser.
- Chapters 15 and 19 of `spec`, chapter 11 of the guide, `skills`.

What programs have to change: nothing.

### Repaired after a review of all branches together

- **`mosaic run` left what a program had sent on the disk.** The body of a request, and the head of the answer with its cookies, were in the folder for temporary files, readable only for the same person. When the program ended while the request was under way, they stayed there. Now they are removed before the program ends, also those of pictures. Only a program that is killed can still leave them.
- **After a saved change, streams and uploads from before went on**, because no `defer` of the old code runs. `Runtime::take_platform` closes them.
- **A recording didn't know how much of an upload had left**, so it did something else when it was replayed.
- **In C for pages, nothing was counted.** The first `http.left`, which says that somebody will ask, was left out as a call without an effect. Found by reading.

## How it was tested

*Tool* 52673281990 built the command of `local/all-together` at 91b688199. With it, all 16 tests of `crates/mosaic_interp/tests/library/streams_and_uploads.mos` and the example of the guide pass. `mosaic run` did what it should with a server on 127.0.0.1: a stream that is lost and goes on with its last `id`, its end with 204, 404, another type than events, uploads of 20 MB, 7 bytes and nothing, one that is led elsewhere with 307, and one without a server. The upload of 20 MB took 4 s with a `timeout` of 3 s. `http.send` ends with "The server took too long to answer" there.

The four repairs came after that build. **They haven't been compiled or run**, and neither have their tests: `nothing_is_left_of_what_is_under_way` (`mosaic_tools`), `a_changed_program_closes_the_connections_from_before` and `a_recording_knows_what_has_left` (`mosaic_interp`, `bodies.rs`), and `an_upload_asks_before_it_begins` (`mosaic_c`, `golden.rs`). The programs in these tests were checked with that command.

Also not run by this part: the tests in Rust, JavaScript, C and Java. They are:

- `crates/mosaic_interp/tests/http/again.mos`: one program with a server on this machine, natively and in a page.
- `what_has_left` in `crates/mosaic_rt/src/services/http/flow.rs` and `crates/mosaic_tools/src/run/system/parts.rs`: the numbers grow, and the time of a silence is shorter than the whole upload.
- `crates/mosaic_js/runtime/tests/platform.page.js`: the same with the runtime of pages alone.

## Not confirmed

- **Android.** There is no test for this part: the emulator in `shell.yml` runs a program that asks no server.
- **Headers that aren't ASCII, on Windows and Android.** The code gives the system the text as it is. Nobody has looked at what is sent then. It matters for an `id` that comes back as `Last-Event-ID`.
- **Windows with a proxy that asks for a login.** A body of more than 64 kB is written in pieces for `http.upload` and the other requests in parts, and WinHTTP can't send these again by itself. So such a request probably fails there. Plain `http.send` gives the body with the request, as before.
- The numbers on Windows and Apple's systems are only tested by `what_has_left`, when `mosaic_rt` is tested there.

- **The end of a large upload with a slow server.** The last byte has left when the system has it, and up to some MB can still wait there. With a server that took 5 MB a second and a `timeout` of 1.5 s, an upload was given up although the server had nearly all of it. The usual 30 s are enough for that, but not for every slow line.

## Questions

1. Should tools hide the values of `Authorization` and `Cookie` in a `Request`? `mosaic state --live` shows them today when a request is in a state, and `mosaic try --live` shows whole addresses, also with a token behind the `?`. Only what was typed into fields for passwords is hidden.

## For others

- In a page, `Retry-After` of another server is only known if that sends `Access-Control-Expose-Headers`, and it has to allow `Last-Event-ID`. The documentation of `subscribe` says so.

### Found between the branches

1. **After a saved change, what a `defer` should have undone stays in the states.** Tasks are gone then without their `defer`, but the states are kept. Tried with the command above and `mosaic run`:
   - `router.leaving()`: `holders` stays 1 too large. After a change on a page that asks before it is left, `router.push` does nothing any more on any page, until the program is started again.
   - `arrivals.place()`: a dead entry stays first in `waiting`. By the code, the next address goes to it and nobody gets it, so a sign-in never comes back. The entry was seen, the lost address wasn't tried.
   - A program with `is_busy = true` and `defer { is_busy = false }`: its button stays disabled.
   - Sockets, by reading: `wire` counts on, so the old connection stays open until the program ends, one more for each change.

   One repair for all of them: cancel the old tasks with their `defer` before the snapshot is taken, but only when it is clear that the new program can start (`Session::go_on_with`, `runtime/drive.rs`).
2. **`mosaic try --live "wait idle"` never comes to its end while a stream or a socket is open.** Tried with a stream of `http.events`: "the program isn't idle after 10.1s". For sockets by reading. `Runtime` knows operations that may never end (`listens` in `runtime/tasks.rs`), but only those of files and storage. `Receive` and `Online` of sockets belong there. For HTTP it has to be decided: an answer of a bot is worth waiting for, `http.subscribe` isn't.
3. **A program for Android that only shows pictures from the network gets no permission for it.** `uses_network` in `build/native.rs` looks for functions that begin with `http.`, and a picture with an address is loaded without one. `mosaic.toml` has no name for this permission either. Found by reading. Sockets will need it, too, once they work there.
