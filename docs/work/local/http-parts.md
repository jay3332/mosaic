# Answers that arrive in parts

Status: working
Updated: 2026-12-29 23:24 UTC
Paths: std/core/services.mos (`http.parts` and those after it), std/core/test.mos (`TestHttp`), `crates/mosaic_rt/src/services/http`, `crates/mosaic_js/runtime/src/service.js`, `crates/mosaic_interp/src/{platform,intrinsics}`, `crates/mosaic_tools/src/run/system/http.rs`, `crates/mosaic_c`

The second half of step 8 of [cores](../../design/cores.md#10-http), without files in a `Body`. `MOS_INTERFACE` is 42.

## Design

```mosaic
await http.lines(Request(url, method: .post, body: .json(question)), line: text => add(text))
await http.events(Request(url, method: .post, body: .json(question)), event: e => words += e.data)
await http.download(Request("https://cats.example/film.mp4"), to: "film.mp4", received: t => progress = t.share ?? 0%)
```

| | |
| --- | --- |
| `http.parts(request, part: bytes => …, start: answer => …)` | The bytes as they come. `start` gets status, headers and address before the first part, and can be left out |
| `http.texts(request, text: words => …)` | The same as text. A character is never cut in two |
| `http.lines(request, line: text => …)` | Whole lines, for servers that send one JSON value in each |
| `http.events(request, event: e => …)` | Server-sent events: `ServerEvent` with `name`, `data` and `id` |
| `http.download(request, to: path, received: t => …)` | Into a file, never into memory. `Transfer` has `done`, `total` and `share` |
| `TestHttp()` | The server of a test: `arrive("…")`, `finish()`, `drop()`, `requests`, `is_open` |

All five give a `Result<Response, HttpError>` at the end, whose `body` is `.empty`.

1. **A handler, and not a loop.** *Fetch*, *URLSession* and *reqwest* give a stream, and with it a second kind of loop, and something that somebody has to close. Here the call itself is the connection: when its task is cancelled, it is closed. A handler can change the states of a component, but no `var` of a function around it, as every lambda. So what a function would want to collect itself is there as `lines`, `events` and `download`.
2. **Functions of their own, and no `part:` for `send`.** A service that answers in a test has the same parameters as `http`, so another parameter of `send` would break every one of them. The new functions ask `send`: with a fake that only has `send`, its whole answer is the first and only part.
3. **A part** is what has come since the last one, never empty. Its size says nothing. Handlers aren't `async`: the next part is taken when the handler and what it has changed are done.
4. **Slow readers.** Natively at most 256 kB wait, then the program stops reading, and the server has to wait. In a browser, the browser decides how much it keeps.
5. **Status.** With one outside of 200 to 299, no handler is called, and the result is `.error(.status(code, body))` with the first 64 kB, as for `send`. So nobody has to look at it before the first part.
6. **Redirects** are followed as for `send`. No handler hears of them.
7. **In the middle**: if the connection breaks, the parts that came were given, and the result is `.error(.offline)`, or `.failed` with the words of the system. After a cancel, no handler is called any more.
8. **`timeout`** is the longest time in which nothing comes, and not the time for all of it. For `send` it stays as it is.
9. **`max_size`** is how much is kept at once: the longest line, or the largest event. `parts`, `texts` and `download` keep nothing, so it doesn't count there.
10. **Packed answers** (gzip) are unpacked on the way. `done` counts what the program gets, and `total` is `none` then, because the server only says the packed size.
11. **`download`** writes `film.mp4.part`, which gets its name when all of it is there. If it fails or is cancelled, it is removed.
12. **Not in it**: progress while something is sent (browsers only tell it with `XMLHttpRequest`, a second way for every request), a `Body` that is a file, and connecting again by itself after an event stream has ended: a program can do that with the last `id`.

How it is built: four functions of the runtimes, `http.new_line`, `open` (gives the head), `hear` (gives the next part, empty at the end) and `hang_up`. All else is Mosaic in `services.mos`, once for all targets.

## Done

## How it was tested

## Questions

- Is `texts` worth a name of its own? Servers for chats nearly all send events or lines.

## For others
