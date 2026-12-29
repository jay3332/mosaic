# Bodies of requests and answers

Status: working
Updated: 2026-12-29 04:07 UTC
Paths: std/core/services.mos (`Body`, `Request`, `Response`, `http`), `http.exchange` in mosaic_interp, mosaic_tools, mosaic_c, mosaic_rt and mosaic_js, `body/sent.rs` in mosaic_check, docs/design/cores.md section 10, chapter 15 of `spec`

The first half of step 8 of [cores.md](../../design/cores.md#10-http).

## Done

- `Body` with `.empty`, `.text`, `.bytes(data, type:)`, `.form` and `Body.json(value)`. `Request.body` and `Response.body` are one. `Response` has `text` and `bytes`, and `headers` has a default.
- Everything about bodies is Mosaic code in `std/core/services.mos`: types, forms, the boundary, reading an answer, and which status is an error. The runtimes only have `http.exchange` (before: `http.send`): bytes out, bytes in, any status. `MOS_INTERFACE` is 29, because `local/carry-next` has 28.
- An answer is `.empty` without bytes, `.text` if all bytes are UTF-8 without a mark in front, otherwise `.bytes` with the `Content-Type` of the answer. Headers don't decide.
- The boundary is 40 `-` and `mosaic1`, or the next number that isn't in the content. So the same form is always the same bytes.
- `answer.body` where a text or bytes belong gets the fix `answer.text` or `answer.bytes`. A text where a `Body` belongs gets `.text(…)`, and `json.encode(x)` gets `.json(x)`.
- Not in the design: `Request.text` and `Request.bytes`. A fake of a server needs them to read what the program sends. A type with a line break in a form gives `.failed("a type can't have a line break")`, because it could add headers.

## How it was tested

Of commit `bab599082`, with the command of Tool run 52441289039:

- `library/bodies.mos`: 6 tests, with forms, names with quotes and `ö`, the boundary, wrong bytes, fakes.
- `tests/http/bodies.mos` in the interpreter with the network of the command and a server on 127.0.0.1: all 17 lines are those of `bodies.txt`, which a Python script had computed. They cover bytes that aren't UTF-8 both ways, empty bodies, forms, types by the case and by the program, JSON, and an error with 80 kB.
- The tests of the changed examples: album 2, chat 6, compass 103, conduit 72, glow 137, sqlime 85, uptime 143. The site, chapters 11 and 14 of the guide, the two changed files of the skill and the weather tutorial have no problems.
- The fixes for `answer.body` and for texts in place of a `Body`, by eye.

Not run yet: native programs, pages, and the tests of the crates.

## Questions

## For others

