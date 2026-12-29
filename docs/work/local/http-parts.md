# Answers that arrive in parts

Status: working
Updated: 2026-12-29 23:59 UTC
Paths: std/core/services.mos (`http.parts` and those after it), std/core/test.mos (`TestHttp`), `crates/mosaic_rt/src/services/http`, `crates/mosaic_js/runtime/src/{answers,service,files}.js`, `crates/mosaic_interp/src/{platform,intrinsics}`, `crates/mosaic_tools/src/run/system/{http,parts}.rs`, `crates/mosaic_c`

The second half of step 8 of [cores](../../design/cores.md#10-http), without files in a `Body`. `MOS_INTERFACE` is 42.

## Design

In [cores](../../design/cores.md#10-http), with the reasons. `http.parts`, `http.lines`, `http.events` and `http.download` ask `send`, and give a `Result<Response, HttpError>` whose `body` is empty. All of it is Mosaic code in `std/core/services.mos`, above five functions of the runtimes: `http.new_line`, `open`, `is_there`, `hear` and `hang_up`.

- What the server says with a status outside of 200 to 299 is in the error, `.status(code, body)`, as with `send`. There is no `Response` then.
- `max_size` limits a line or an event. A longer one is `.failed`, which says so.
- `download` writes `film.mp4.part` in pieces of 1 MB, and then `files.move(part, to, overwrite: true)`. That parameter is new. A browser copies the whole file at each `append`, so there a piece is a quarter of what is there, up to 64 MB. In a page, `to` is in the storage of the site, and can't be a place that somebody has chosen.
- Natively at most 256 kB wait in the program. In a page, the browser decides how much it keeps.
- `TestHttp` is the server of a test. A silence is `server.drop(.timeout)`, without a clock.

Left out:

- Progress while something is sent: `fetch` doesn't tell it.
- Asking again when an event stream has ended. A program needs the last `ServerEvent.id` for that, and sends it as `Last-Event-ID`.
- `http.texts`: `lines` and `events` serve nearly everything. The documentation of `parts` shows how a text is read whose characters are cut.

## What programs have to change

- A service of a program that implements `files` with a `move` of its own needs the parameter `overwrite: bool = false`.
- `json.encode` of a `Request` has a `line`, which is 0.

## Done

- Library, checker, interpreter, `mosaic run` (with the program `curl`), pages, native programs on Linux (libcurl), Windows (WinHTTP, which works asynchronously now, for `send`, too, so that a cancel closes the connection at once), macOS and iOS (`NSURLSession`), Android (`HttpURLConnection`), and programs that paint into a page.
- Chapters 15 and 19 of `spec`, chapters 11 and 14 of the guide, `skills`, and `HttpAssistant` in `examples/chat.mos`.

### WinHTTP

`crates/mosaic_rt/src/services/http/windows.rs` was read once more, against the documentation of Microsoft and the way .NET uses the same functions. It hasn't been compiled.

Who frees what:

- WinHTTP calls `told` on threads of its own, also after `WinHttpCloseHandle` has returned. What it gets is a boxed `Sender`. `WINHTTP_CALLBACK_STATUS_HANDLE_CLOSING` is the last call, and never comes at the same time as another one. Only this call frees the box.
- `Request::drop` closes the handle, and then waits for that call. So the buffer for reading and the body of the request, which WinHTTP uses until then, live long enough. This holds for every way out of `send`.
- `told` only puts a number into a channel without a limit. So it never waits, and it can be called on the thread that closes the handle, too.

Found and repaired:

- `WinHttpReadData` tries to fill the whole buffer of 64 kB. Lines and events would have come late, or only at the end. Now `WinHttpQueryDataAvailable` says first how much is there, and only that is read.
- A connection that ends before `Content-Length` is reached is no error for WinHTTP. Now the bytes are counted, and it is `.offline`, for `send`, too. WinHTTP takes that header away when it unpacks a body, so the count is right. `HEAD` and 304 have no body.
- If the callback couldn't be set, closing would have waited forever for the last call. Now both results are looked at, the box is freed at once, and nothing is waited for.
- A call of another kind than the expected one counted as the end of the answer. Now it is passed over.
- The tests take `ConnectionAborted` for a closed connection, too.

Not known before a run on Windows: which error WinHTTP gives when a connection breaks inside of a chunk. If it isn't one of those that are `.offline`, it is `.failed` with its number.

## How it was tested

No run has been read yet. The runs for this branch are those of `local/three-together`, which contains it. The tests are:

- `crates/mosaic_interp/tests/library/answers_in_parts.mos`: 16 tests with `TestHttp`, in the interpreter and in pages.
- `crates/mosaic_interp/tests/http/parts.mos`: one program with a server on this machine, natively and in a page.
- `crates/mosaic_rt/src/services/http/flow.rs` and `crates/mosaic_tools/src/run/system/parts.rs`: parts before the end, a break in the middle, an answer without a body, silence, a cancel that closes the connection, and a server that has to wait for a slow program.

## Questions

None.

## For others

Nothing.
