# Bodies of requests and answers

Status: ready
Updated: 2026-12-30 03:10 UTC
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
2. `services.mos` follows redirects by the rules of the Fetch Standard. The runtimes are asked for one answer at a time. Only pages leave it to `fetch`. `Services.java` has lost its own rules. Each runtime says how long an answer took, so the time limit holds for the whole way.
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

The state after the review, with the command of Tool run 52483932391 (`5f61307da`) and servers on 127.0.0.1:

- `bodies.mos` and `elsewhere.mos` give all of their 48 and 15 lines.
- The reviewer's 28 requests, and an answer of 58 kB that is 60 MB: numbers 2, 3, 4, 5, 6, 8 and 10 are gone, by what the program prints and what the server has seen.
- With an older command, numbers 2, 3, 4, 5, 6 and 10 each give other lines than the two programs want, so the tests fail without the repairs.

Try 52620341757 (`d4e138bb7`, `mosaic_interp mosaic_js`): passed, and no expected text has changed. `bodies.mos` ran in the interpreter and on a page, `elsewhere.mos` in the interpreter.

Try 52607091383 (`cac5e6b1e`, `mosaic_c`): passed, but it wrote the expected texts of `golden` anew, and two were different:

- `tasks.c` became 2,870 lines long, because its program used `http`, which is written in Mosaic now. The program reads files instead. Another test makes the C of a function outside of components that sends requests.
- `values.c` got a check for endless recursion in `find_index` of texts. It came from a function value in `http` that searched a list itself. `http` has a loop there now, so the check should be gone.

No run of `mosaic_c` has tested these two changes yet. `tasks.c` still has the old text, so `golden` fails without `update=true` until the new one is taken over. That happens on `local/four-together`, where this branch is tested with others.

Try 52594448742 (`aba85618c`, `mosaic_check mosaic_bind`): passed, without writing expected texts anew.

Try 52588437632 (`c263bf6fd`, `mosaic_rt` on macOS): passed.

Try 52575299104 (`21ec890eb`, `mosaic_interp mosaic_js`): passed, and no expected text has changed. `bodies.mos` ran in the interpreter and on a page, `elsewhere.mos` in the interpreter. `both-next` was taken in once more after that, so both are queued again.

Try 52569617386 (`21ec890eb`, `mosaic_c mosaic_rt mosaic_tools`): two targets of `mosaic_c` failed, everything else passed. Both are corrected, and no run has tested that yet:

- `core`: a test in C didn't fill in the new field `took`.
- `golden`: in C, functions outside of components couldn't call `http.send`, because `http` is written in Mosaic now and uses `system`. A service that only uses functions of the runtime library needs no instance now (`crates/mosaic_c/src/services.rs`, with tests), unless it has a value, a `watch` or a `mount` of its own. This holds for `http.get` and `http.post`, too, which use `system` on `both-next` already.

Runs of `5f61307da`, whose mistakes are corrected since:

- Try 52478770595 (`mosaic_check mosaic_interp mosaic_js`): only `golden` of the checker failed, at "views that are carried and nobody takes". It failed on `local/joined`, too, and `both-next` has repaired it.
- Try 52482337431 (`mosaic_c mosaic_rt mosaic_tools mosaic_bind`): four mistakes. Two were in tests: a proxy in front of `localhost`, and bytes that were dropped as a text. One test expected one fix where there are two now. The fourth was real: functions outside of components couldn't send requests in C. This report first blamed `clock` for it, which was wrong. The cause was `system`, as described for the run above. Clippy only found a line in `lent.rs`, which `both-next` has corrected.
- Try 52484496038 (`mosaic_rt` on macOS): the same mistake with bytes. The new code compiles there.
- Try 52485170963 (`mosaic_rt` on Windows): the new code compiles there. The tests can't be linked with Microsoft's linker, because they lack the part of the runtime that is in C.

Before the review:

- Try run 52451213867 (`1016d73d3`, `mosaic_check mosaic_interp mosaic_js`): two failures. One was the measuring test, the other a row in `lists.mos`, which `both-next` has changed since. `bodies.mos` passed in the interpreter and on a page. The expected texts of the checker are taken over.
- Tool run 52441289039 (`bab599082`): the tests of the library and of the changed examples, the site, two chapters of the guide, and the files of the skill.
- **Together with the other branches** (`local/four-together`, which is in `local/both-next`): *Try* 52651994405 (native programs), 52661025780 (checker, interpreter, scene, prover, tools), 52636806158 (command line), 52665472331 (all Rust tests of pages) and 52663698040 (random programs) passed for this part.

## Not confirmed

- Requests on Windows: the code has only been compiled there.
- Requests on Android: the code has only been read. No run builds the Java code.
- How fast a page is with the repaired code.

## Questions

For the owner to see. These requests worked before on at least one target, and are an `HttpError.failed` now:

- An answer of more than 100 MB after unpacking. `Request(max_size: 500mb)` allows more; `http.get` and `http.post` have no such parameter.
- A request with one of the headers of number 3, such as `Host` or `Content-Length`, or with one header in two spellings.
- `.get` or `.head` with a body. Some search servers want a `.get` with one; they mostly take `.post`, too.

## For others

