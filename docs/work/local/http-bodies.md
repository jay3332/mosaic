# Bodies of requests and answers

Status: working
Updated: 2026-12-29 06:41 UTC
Paths: std/core/services.mos (`Body`, `Request`, `Response`, `http`), `http.exchange` in mosaic_interp, mosaic_tools, mosaic_c, mosaic_rt and mosaic_js, `body/sent.rs` in mosaic_check, docs/design/cores.md section 10, chapter 15 of `spec`

The first half of step 8 of [cores.md](../../design/cores.md#10-http).

## Done

- `Body` with `.empty`, `.text`, `.bytes(data, type:)`, `.form` and `Body.json(value)`. `Request.body` and `Response.body` are one. `Response` has `text` and `bytes`, and `headers` has a default.
- Everything about bodies is Mosaic code in `std/core/services.mos`: types, forms, the boundary, reading an answer, and which status is an error. The runtimes only have `http.exchange` (before: `http.send`): bytes out, bytes in, any status. `MOS_INTERFACE` is 33, one more than on `both-next`. If `local/files` goes first, it has to be 34.
- An answer is `.empty` without bytes, `.text` if all bytes are UTF-8 without a mark in front, otherwise `.bytes` with the `Content-Type` of the answer. Headers don't decide.
- The boundary is 40 `-` and `mosaic1`, or the next number that isn't in the content. So the same form is always the same bytes.
- `answer.body` where a text or bytes belong gets the fix `answer.text` or `answer.bytes`. A text where a `Body` belongs gets `.text(…)`, and `json.encode(x)` gets `.json(x)`.
- Not in the design: `Request.text` and `Request.bytes`. A fake of a server needs them to read what the program sends. A type with a line break in a form gives `.failed("a type can't have a line break")`, because it could add headers.

### After the [review](https://github.com/jay3332/mosaic/blob/local/files-http-review/docs/work/local/files-http-review.md)

The numbers are those of the review.

1. `both-next` is taken in. On pages, `Bytes` is a `Uint8Array` in both directions, also in the tests.
2. `services.mos` follows redirects by the rules of the Fetch Standard. The runtimes are asked for one answer at a time. Only pages leave it to `fetch`. `Services.java` has lost its own rules.
3. `Connection`, `Content-Length`, `Expect`, `Host`, `Keep-Alive`, `Proxy-Connection`, `TE`, `Trailer`, `Transfer-Encoding` and `Upgrade` from a program give `.failed`, before anything is sent.
4. `Request.max_size` is new, `100mb` if nothing else is said. It counts after unpacking. A larger answer gives `.failed`, and every runtime stops loading. More than 2^31 - 1 bytes are never asked for, so `give_bytes` can't stop the program.
5. The command gets the headers in a file of their own. Headers behind a body are in neither body nor headers, in the command and in C.
6. `.get` and `.head` with a body that has bytes give `.failed`. An empty text is no body.
7. The measuring test is gone.
8. Microsoft's documentation says that WinHTTP carries added headers along unchanged. So `Authorization` and `Cookie` went to other servers. Number 2 takes them away on every target.
9. `elsewhere.mos` tests which statuses lead on, with and without `redirects: false`. The command has tests for headers behind a body and for the limit.
10. Two headers that differ only in upper and lower case give `.failed`. Looking for a boundary reads the content once. Not changed: a space in an address still fails with the words of the system.

### Speed

10 MB on a page, from Try run 52451213867 for the state before (`1016d73d3`):

| | Text | Bytes |
| --- | --- | --- |
| Before this branch: `fetch` and `answer.text()` | 55 ms | 156 ms |
| `1016d73d3`, a plain list | 519 ms | 504 ms |

In Node alone, 684 and 644 ms with a plain list, 18 and 1 ms with a `Uint8Array`, 34 and 123 ms with `answer.text()`. It is a `Uint8Array` now, so text needs no short way of its own. The page wasn't measured again.

## How it was tested

The state after the review, by hand:

- The code for requests in `services.mos`, copied into a program, over the network of an older command (`bab599082`) and a server on 127.0.0.1. `bodies.mos` gives 47 of its 48 lines, and `elsewhere.mos` all 15. The missing line is the one for number 5, which is a change of the command itself.
- The same two programs with the older command alone, without the limit. Numbers 2, 3, 5, 6 and 10 each give other lines than the tests want, so the tests fail without the repairs. So does the limit.

Not run yet for this state: everything that has to be compiled. That is the runtimes, the pages and the tests of the crates. The code for Windows, macOS and Android is only written. Runs on Linux, macOS and Windows wait in the line. None builds the Java code.

Before the review:

- Try run 52451213867 (`1016d73d3`, `mosaic_check mosaic_interp mosaic_js`): two failures. One was the measuring test, the other a row in `lists.mos`, which `both-next` has changed since. `bodies.mos` passed in the interpreter and on a page. The expected texts of the checker are taken over.
- Tool run 52441289039 (`bab599082`): the tests of the library and of the changed examples, the site, two chapters of the guide, and the files of the skill.

## Questions

For the owner to see. These requests worked before on at least one target, and are an `HttpError.failed` now:

- An answer of more than 100 MB after unpacking. `Request(max_size: 500mb)` allows more; `http.get` and `http.post` have no such parameter.
- A request with one of the headers of number 3, such as `Host` or `Content-Length`, or with one header in two spellings.
- `.get` or `.head` with a body. Some search servers want a `.get` with one; they mostly take `.post`, too.

## For others

