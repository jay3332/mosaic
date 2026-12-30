# Event streams that connect again, and uploads

Status: working
Updated: 2026-12-30 02:34 UTC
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

## How it was tested

No run has been read yet. In a trial, today's `services.mos` was put into the command of `local/three-together` (a0a02e020). There, all 16 tests of `crates/mosaic_interp/tests/library/streams_and_uploads.mos` and the example of the guide pass. They found two mistakes, which are repaired: `retry: 0` began with 1 s, and a service that answers itself with 410 was asked again.

Not run: everything in Rust, JavaScript, C and Java. The tests for it are:

- `crates/mosaic_interp/tests/http/again.mos`: one program with a server on this machine, natively and in a page.
- `what_has_left` in `crates/mosaic_rt/src/services/http/flow.rs` and `crates/mosaic_tools/src/run/system/parts.rs`: the numbers grow, and the time of a silence is shorter than the whole upload.
- `crates/mosaic_js/runtime/tests/platform.page.js`: the same with the runtime of pages alone.

## Not confirmed

- **Android.** There is no test for this part: the emulator in `shell.yml` runs a program that asks no server.
- **Headers that aren't ASCII, on Windows and Android.** The code gives the system the text as it is. Nobody has looked at what is sent then. It matters for an `id` that comes back as `Last-Event-ID`.
- **Windows with a proxy that asks for a login.** A body of more than 64 kB is written in pieces for `http.upload` and the other requests in parts, and WinHTTP can't send these again by itself. So such a request probably fails there. Plain `http.send` gives the body with the request, as before.
- The numbers on Windows and Apple's systems are only tested by `what_has_left`, when `mosaic_rt` is tested there.

## Questions

None.

## For others

- In a page, `Retry-After` of another server is only known if that sends `Access-Control-Expose-Headers`, and it has to allow `Last-Event-ID`. The documentation of `subscribe` says so.
