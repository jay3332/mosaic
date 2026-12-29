# `Bytes` as a `Uint8Array` on pages, other lists stay arrays
Status: working
Updated: DATE
Paths: crates/mosaic_js, crates/mosaic_fuzz (corpus, make/types.rs), docs/design/cores.md

Step 12 of [cores.md 19](../../design/cores.md#19-order-of-building).

## Done

- **`Bytes`, which is `List<uint8>`, is a `Uint8Array` on pages**: in literals, changes, library functions, comparison, keys, JSON, files, `fetch`, foreign functions, images, workers, and in what is computed while building. Nothing changes for programs, except the speed.
- **Long lists in structs and tuples go to a worker once and in pieces**, as before only lists that were a value of the work themselves did.
- **Lists of numbers are packed for the way to a worker** and back, into an `Int32Array` or `Float64Array`, and are arrays again on the other side.
- Random programs have lists of `uint8` more often.

## Decisions

- **Only `Bytes`, not lists of other numbers.** Measured first, in Node 20 (table below): reading `Int32Array` and `Float64Array` isn't faster than arrays, and short lists get several times slower. What would gain is memory and the way to a worker, and the second is solved by packing.
- **Two ways to get longer**, because a `Uint8Array` can't. A variable that a loop pushes to, and that nothing else changes in place, is a buffer and a count. Everything else (states, fields, parameters) gets a new view of a longer buffer with each `push`. The README of the runtime has both, under "Bytes".
- **Foreign functions get a copy**, so they never see the longer buffer, and can't change what the program has.
- **Lists in maps, sets and long lists** still go to a worker whole, and each time.

## Measured first: one item, in ns

| 1 million items | Array | Typed |
| --- | --- | --- |
| `uint8`: copy, copy to another thread, `push` in a loop | 3.5, 17.4, 21.9 | 0.3, 0.35, 7.8 |
| `int`: the same | 3.4, 18.8, 24.3 | 1.6, 1.8, 9.7 |
| `float`: the same | 3.4, 36.8, 23.3 | 3.9, 3.7, 11.9 |
| `uint8`: loop, index, write | 6.0, 0.47, 5.9 | 6.5, 0.49, 4.6 |
| Memory of all, in MB: `uint8`, `int`, `float` | 10.4 each | 1, 4, 8 |

| 20 items, the whole list | Array | Typed |
| --- | --- | --- |
| Copy of an `int` or `float` list | 31 | 256 to 299 |
| `map` of `int`, of `float` | 94, 467 | 539, 815 |
| `Bytes` made with `push`, as built | 121 | 165 |

## Before and after

Finished pages in headless Chromium on one or four threads, the best of five, in ms:

| | Before | Now |
| --- | --- | --- |
| 4 MB from a foreign function | 80 | 6.6 |
| `map`, `filter` of 4 MB | 29, 27 | 21, 21 |
| Changing each of 4 MB in place | 16 | 11 |
| `push` 4 million times | 42 | 10 |
| `push` 400,000 times to a field | 3.6 | **12.7** |
| Going through 4 MB with `fold` | 1.8 | **4.8** |
| 4 MB to a text and back | 130 | 32 |
| `pack`, `unpack` of 300 kB | 13, 9.8 | 13.3, 5.8 |
| `sha256`, `base64` of 400 kB | 16.2, 9.7 | 16.6, 12.1 |
| Sorting 100 kB | 18 | **28** |
| 100,000 times some lists of 3 bytes | 14 | **23** |
| First change of 40 MB that something else has, too | 72 | 18 |
| 40 MB to a worker and a number back | 1,425 | 262 |
| 40 MB back from it | 1,472 | 369 |

`examples/darkroom.mos`, from one step of a slider to the new photo, and the longest time in which the page stood still, the middle ones of 8 steps:

| | Before | Only with `Bytes` | Now |
| --- | --- | --- | --- |
| 480 x 300 | 200, 28 | 180, 24 | 117, 17 |
| 1920 x 1200 (6.9 million `float32`) | 2,930, 335 | 2,570, 338 | 1,750, 49 |

The light of the photo now stays in the worker. The first step after a new photo still sends it, in pieces.

Scripts: of 33 examples, 14 are the same in every byte. The others contain work with bytes, if only `%` signs in addresses, and most grow by 193 bytes, or about 70 with brotli. The largest growth is 776 bytes (134) of 273,186. Four shrink. A page with works gets about 1.3 kB more in `app.js` and in `work.js` (darkroom: 41,410 to 42,727 and 8,311 to 9,639), of which the packing and the lists in structs are a part.

## How it was tested

TESTS

## Open

- `push` to a state, a field or a parameter takes about 30 to 50 ns for each byte instead of about 10.
- Loops over `Bytes` with `fold`, sorting and very short ones are slower than before (table).
- **Found, and not from this:** a development page calculates a `computed` that only an unread `let` of a view uses, and stops if that overflows. The interpreter and finished pages never calculate it. No list of bytes is needed for it (seed 54210 of `ui`, before the last merge):

  ```mosaic
  computed reed = (int.parse("x") ?? vine.fern()) + straw    // fern() gives 2147483647
  Column { if straw > 2 { let unused = List.filled(1, reed << 3)  Text("there") } }
  ```
- `node tests/run.mjs extern.node` in the runtime's folder, run by hand, shows 5 of 11 failures ("ResizeObserver is not defined" and what follows). The same 5 fail without this work.
- The message of `json.decode` for a number that is too large differs a little between the interpreter ("256 isn't a whole number that fits") and pages ("not a whole number that fits"). That is older than this.
