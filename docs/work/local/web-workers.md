# Works in the background on pages run in web workers
Status: ready
Updated: 2026-12-29 00:29 UTC
Paths: crates/mosaic_js, crates/mosaic_fuzz/src/compare, crates/mosaic_tools/src/build/web.rs, docs/design/cores.md, docs/guide/19-shipping.md

Step 13 of [cores.md 19](../../design/cores.md#19-order-of-building), on top of `joined`, without the pieces of one `map`.

## Done

- **`await in_background(() => …)` runs in a web worker**, if only data goes in and comes out, if it reaches nothing of the page, and if there is something in it that can take a while. The page goes on meanwhile.
- **A second script, `work.js`**, beside `app.js`: the functions that such works reach, and what these need of the runtime. A page loads it when its first work begins. Programs without such works have none, and don't change.
- **Long lists** (more than 1,000 items) go in pieces of about 1 ms in both directions, and each worker gets a list once.
- **In place, without a word**, where there can't be a worker: an old browser, a policy, a file that is missing or of another version, or a script that doesn't answer within 5 s.
- **`mosaic build` and `mosaic run` do it.** Tests, the playground and everything else that uses the generator run works in place, as before (`Options::workers`).

## Which works leave

| Leaves | Stays in the page |
| --- | --- |
| Computations with numbers, texts, lists, maps, sets, structs, enums, colors, dates, JSON, regular expressions, formatted numbers and dates | What calls JavaScript or a package, or reads a file of the program |
| `print` in it | Functions, views, tasks and images among what goes in or comes out |
| Computed values and functions of a component, with what they read | Services, and works in works |
| | Works without a loop, a function that comes again, or a function of the library for whole values: they are over before a message would be there |

The generator decides it twice: by the program, and then by what really is in `work.js`. A function of the runtime that asks for a name of the browser that isn't on a short list keeps its work in the page. So something new in the runtime can't break a work by accident.

## Decisions

- **A script of its own** and not `app.js` once more: that one touches the page as soon as it is loaded, and is much larger.
- **The address has a number for the content** (`work.js?1f…`), and the worker compares it with its own. Both scripts have the same short names, so two versions must never meet.
- **A work that stops runs once more, in the page.** Works are pure, so it stops there again, with the same code, words and place, and its `print` lines come first. This costs the time of the work in the page, but only for programs that end there anyway.
- **As many workers as processors but one**, at least 2 and at most 8. They begin when they are needed and end after 30 s without a work.
- **Cancelled works** may go on for a second, so that a worker keeps its lists. Then it is ended, or at once if another work needs its place. The `blob:` addresses of the design aren't needed for that.
- **Without typed arrays (step 12).** They aren't there. The measurements say that workers are worth it without them: only lists of structs are slow to send, and typed arrays wouldn't change that.
- **`max_script` doesn't count `work.js`**, because it isn't loaded with the page. `--explain-size` lists it.

## Measured

Finished pages (`mosaic build`), Chromium 159 on Linux. "Before" is the same page without workers. Each is the middle one of three, in ms:

| | All, before | All, now | Page stands still, before | Now |
| --- | --- | --- | --- | --- |
| A computation of 60 million steps | 748 | 770 | all the time | 4 |
| Sorting 100,000 structs by a text | 82 | 107 | 82 | 17 |
| Going through 100,000 structs once | 3.4 | 4.2 | 3.4 | 1 |

- **A tiny work** takes 0.03 ms from its call to its value when a worker is there, and the first one 6 ms, in which the worker begins. 500 of them, one after the other, took 16 ms and before 4,050. That isn't computing: browsers let timers that start each other wait, and each work in place needs one.
- **The way of 100,000 structs with 4 fields** and back takes about 90 ms if they go at once, and the page would stand still for 17 and 28 of them. In pieces no part takes longer than some ms. 100,000 numbers take 11 ms, a text of 1 MB 3 ms.
- **Pages without such works:** 32 examples that can be built for the web are the same in every byte as before.
- **A page with four works:** `app.js` grows from 6,154 to 8,320 bytes (with brotli from 2,710 to 3,632), and `work.js` has 2,125 (1,061).

## How it was tested

In `crates/mosaic_js/tests/workers.rs`, for development and for release, with threads of Node in place of workers:

- 11 works of its own and the 11 of native programs (`threads.mos`), each compared with the same in the page: values, lines, order, stops with code and words. The test also asks whether a work really ran in a worker, and whether the worker managed it: otherwise the page would do it, and nobody would notice.
- 540 random values of 90 random types, there and back.
- Cancelled after 0 to 120 ms, and one that computes for long, whose worker has to be gone after a second.
- Without `Worker`, with a policy that forbids it, without the file, and with the script of another version.
- **In a real browser** (headless Chromium), a page with works in an `async computed`, in handlers, with lists that change in between, left in the middle, and with a stop. In seven ways: as it is, at a deeper address, with a strict `Content-Security-Policy`, with `worker-src 'none'`, without the file, with another version, in an old browser. For development at `/`, and as a release with `--base /shop/`.

Random programs: the new part `js-apart` of `mosaic-fuzz`, as `c-apart` natively, runs each program as a whole in a worker of Node. 1,139 ran that way, 44 of them with a stop, and none did something else than the interpreter. (Programs with services stay in the page. They are left out and not counted.)

Looked at once by hand in the browser, and in no test: workers end after 30 s without a work and begin again with the next one, a list goes to a worker once, and after the page has collected its garbage, the workers are told which lists to forget.

All suites of `mosaic_js` pass here, except that `library` takes too long for this machine: 8 of its 23 tests ran, with 10 inputs for each function instead of 40. Those of `mosaic_tools` and of `mosaic build` pass too, and no golden file has changed. The parts of `mosaic_fuzz` for C that use the sanitizer for addresses can't run under the memory limit of this machine, where it doesn't get the addresses that it reserves. So `corpus` and `programs_do_the_same_in_c` fail here, and have to run on GitHub. `c-gcc` and `c-apart` did run, because the function that puts a program into a work has moved to a file that both use.

Not tried: Firefox, WebKit and Safari. The browser test only uses what `driver.mjs` has for them, so the jobs on GitHub can run it.

Found when it was read by somebody else: pieces could get as long as the clock of the browser is coarse, and more than about 120,000 items at once are too many for `push`. They have at most 20,000 now. All six tests of `workers.rs` have passed again since.

## Open

- Pieces of one `map` over several workers, typed arrays that are handed over without a copy, `isolated`, kernels on the GPU.
- A work that only goes through a long list of structs once is faster in place than its way to a worker, but holds up the page there. The generator doesn't guess: such a work leaves.
- Lists inside of structs, maps and sets go whole, and each time. A struct with a list of 100,000 structs in it holds up the page while it is copied.
- `work.js` has no source map. A stop has its place anyway, because it happens in the page.

## Questions for the owner

1. Should `max_script` count `work.js` too, or get a limit of its own?
2. A work that stops takes its time twice. Is that all right, or should the worker say code and place itself (a table of places in `work.js`)?
