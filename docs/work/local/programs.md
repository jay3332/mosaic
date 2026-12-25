# Kernels and scenes in what `mosaic build` makes
Status: question
Updated: 2026-12-25 16:27 UTC
Paths: section "In finished programs" of `docs/design/gpu.md`, and this report

The second task after 15 hours in [`graphics-card.md`](../graphics-card.md#after-15-hours): `kernel.over` on a graphics card and `Scene3D` in built programs, natively and for the web. Two designs were
written by different agents, and this is one out of both. No code is changed. The questions are about who may build what.

## Done
- [`gpu.md`, "In finished programs"](../../design/gpu.md#in-finished-programs): what programs contain, how kernels and scenes run, what was chosen and why, and 12 steps with their files, lines and owners.
- Section 4 of `gpu.md` said `await tone_map.over(…)`. It follows `cores.md` now: `await in_background(() => tone_map.over(…))`.

What both designs agreed on was checked once in the code. Where they differed or had measured something else, it was tried again. What matters most for others:

1. **A work with kernels becomes an ordinary async function, whose kernels wait where they stand.** One design had this for pages, and let `over` hold the thread natively. The other took only works of nothing but kernels. Now one
   pass in `mosaic_ir` does it for both: the function begins with an empty `await in_background(() => {})`, and each group of kernels is an async function of its own. The generators write async functions already, so they only
   learn to write that one. A work that makes a list first, or has a loop around its kernels, gains as well.
2. **`impl gpu` isn't in the language**, although `gpu.md` promises it: "expected `{`, but the line ends". `within` isn't either. Neither design had noticed the first.
3. **Opening Vulkan while OpenGL paints holds up a picture**, for 103 to 225 ms here. One design found that. So a program with kernels for the card opens it at the start.
4. **A program with OpenGL and Vulkan open is aborted at its end.** The same design found that too. New is that closing only the device doesn't help: the instance has to go as well.

## How it was tested
On the eighth machine (Linux, RTX PRO 6000 Blackwell Max-Q, driver 580.159.04, Chrome 159, GCC), beside other work. So the numbers compare two ways, and promise nothing. The trials are in `~/mosaic-work/scratch/programs`, not in the
repository. "By hand" means: written as the generator would write it, not by it.

| Question | What was run | What came out |
| --- | --- | --- |
| Does the form of 1 fit the interpreter? | `mosaic test empty/works.mos`, the same work whole and split by an empty one | The same values at the same moments, with `TestClock(work: 0ms)` and `40ms`, also two at once |
| Do both generators write it? | `mosaic build`, with foreign async functions in place of the chains, in a loop, a branch and an argument | Yes, without any change. The C was read, not run |
| Is it right in C? | `works/c/works.c`, by hand on the core of the runtime | 90 works that arrive are right, 60 are left at each of their waits, a kernel stops at its place. No block is left, and Valgrind finds nothing |
| What do short lists cost? | the same, 4,000 chains over 64 items | 70 to 83 ms with a thread for each, 0.5 to 0.7 if the first 0.2 ms run in the turn |
| A hundred chains at once | `works/c/many.c`, on 8 processors, three times | A thread for each: all after 106 to 144 ms, half of them after 91 to 110. At most 7 at once: 39 and 21 |
| How large is it? | `size` of the same work in both forms, `-O2` and `-Os` | 3.2 and 2.4 kB, against 2.0 and 1.5 for a work that must begin with its kernels |
| Lists that change meanwhile, stops in both halves | `rest/rest.c`, 120 works over 200,003 items | Right. Valgrind and Helgrind find nothing |
| Does a cancelled work stop computing? | `rest/left.c`, 58,680 pieces in all works | Yes: 54,000 to 57,000 were computed. `mosaic_rt` needs no change for it |
| Six kernels as one loop | `chain2`, `chain3`, 1.7 million pixels, one thread | 19 ms instead of 51 (`-O2`), 5.7 instead of 46 (AVX2) |
| WebGPU in a page: a new script, or ours? | `page/both.html`, 9 rounds in turns, twice | Equally fast. Pieces of a fixed small size cost 40 to 60 ms for 1.7 million colors. For light kernels over 300,000 items, a typed array on the processor is as good as the card |
| Size of the scripts, brotli 11 | `size.mjs` | `compute.js` 6.8 kB, its part for WebGPU 2.0, a new script 1.1 |
| Opening the card while a window is painted | `ending/opening`, six times each | Vulkan: a picture of 103 to 225 ms, and 104 MB more. Without it, 1.7 to 10.7 ms |
| Ending | `ending/opening`, `ending/alone` | Aborted (134): both open 14 of 14, only the device closed 4 of 4. Not aborted: both closed 8 of 8, `_exit` 4 of 4, Vulkan alone 6 of 6 |
| A page behind another tab | `page/hidden.html`, 20 slices of 8 ms | With messages 166 ms. With timers 13 slices in 6.8 s. No frames. The card answers, 8 times as slowly |
| Many scenes | `page/many.html`, canvases of 640 × 480 | One: 1.3 GB for the whole browser. 200: 2.2 GB, and 1.3 if those far from the screen give their pictures back |
| The renderer as WebAssembly | the files that one design had built, brotli 11 | 89 kB, 141 with models. They never ran in a browser |

**What could break it**

| Case | What happens | How we know |
| --- | --- | --- |
| A kernel that reads a list of lists, makes a list or prints | It is computed in the turn of the work, never on a card | Such kernels run in the interpreter (`check/noisy.mos`) |
| A result that is read in the same line: `tone.over(xs)[0]` | The work waits at `over`, and goes on in the middle of the line | Seen in what both generators write for a chain in the argument of another one |
| A result that nobody reads | It is computed, because a stop in it has to come | `check/unread.mos`, in the interpreter and in the page's code |
| A list that changes while the card has it | The chain is one more owner, so whoever changes it gets a copy | Tried in C |
| A work that is cancelled anywhere | Nothing arrives, and all that it had is freed | Tried in C at each wait |
| Two windows | One thread and one device for kernels, and the chains take turns in pieces of 6 ms | Not tried |
| A page behind another tab | It goes on with messages | Tried by hand in a page |
| A program that ends in the middle | The thread sees the flag, closes the card, and the program ends within 1 s | Closing was tried, the thread in a program wasn't |
| A scene in a list of 1,000 | One context, and pictures only near the screen | Tried with 200 |
| A card that is lost | `mosaic_compute` makes the lists again. A page computes the chain on the processor | The first has tests there. The second wasn't tried |

**Not tried:** the pass itself, and any chain that a generator has written. Kernels on Metal, Windows, phones and small cards in such programs. Opening and ending with a real window, or with Mesa. The renderer's file in a browser.
Printing. The lines of the steps are estimates. The sizes for macOS, WebAssembly and Vulkan are those of the README of `mosaic_compute`, on the shared branch and on `local/vulkan`.
From memory, not looked up: that Halide, Futhark and Taichi join kernels as step 2 does, and that `<model-viewer>` begins with a picture as step 12 does. The sizes of Three.js and `<model-viewer>` were measured by one of the designs.

## Questions
1. **Are the generators free for steps 1, 4, 5, 9 and 10, and may we write them?** They touch `mosaic_c`, `mosaic_js` and `mosaic_rt`, mostly in new files, as `background-3` does. Of the files that are there, step 1 changes
   `code/{function,kernel}.rs` and `base.{h,c}` of `mosaic_c`, and `code/mod.rs` and `runtime.rs` of `mosaic_js`. The least that the cloud has to do itself is to look at them. *Meanwhile:* we build what is in `mosaic_ir`, the passes of steps 1 and 2, and hand
   the rest in as new files with a list of the lines that call them.
2. **Which comes first, threads for works or this?** `background-3` goes on with workers and threads. Once works have threads, native programs don't need the pass, and `over` simply waits. *Meanwhile:* we build the pass, because
   pages need it in any case, and `mosaic_c` calls it with one line that can go again.
3. **Does `impl gpu` decide which kernels get to a card?** Then only programs that ask for it grow by 73 to 153 kB. The other way is that each kernel goes that can. *Meanwhile:* `impl gpu` decides.
4. **Who builds `impl gpu` and `within` (step 3)?** On `compute` you said that somebody works on `within`, but no branch has it. *Meanwhile:* we build it here, together with `impl cuda`, which is the same place in the parser.
5. **Vulkan for kernels on Linux and Windows, though OpenGL paints the windows?** `local/vulkan` keeps OpenGL as the default for painting. *Meanwhile:* yes, only for kernels, and only in programs with `impl gpu`.
6. **For Jay: may a program with `impl gpu` and a window that a card paints take about 100 MB more memory from its start?** Otherwise a picture is held up once, for 0.1 to 0.2 s, when it computes for the first time. *Meanwhile:* yes.
7. **Does `Scene3D` bring the painter for cards with `optimize = .size` too?** The board says that `Scene3D` brings the renderer with every goal, and `space.md` says that there is none for cards with `.size`. *Meanwhile:* as the board says.
8. **Lists of structs of numbers as one typed array in pages** (step 8): `cores.md` has only lists of numbers. It is the cloud's and large, and makes kernels over a million structs seven times as fast without any card.
   *Meanwhile:* structs stay on the processor in pages.
9. **May `mosaic build` run a program to paint the first pictures of its scenes** (step 12)? It has the interpreter for that, with a limit of time. *Meanwhile:* the canvas shows its background and its label.
10. **`image.colors(List<Color>, width:)` and `fill_circles(dots)`** aren't in the library. Without them, showing what a kernel has computed takes longer than computing it: 100,000 dots in a page 360 to 446 ms, and 7 with a call for all
    (measured by one of the designs). *Meanwhile:* they are a proposal for `additions.md`, and nothing here needs them.

## For others
- **`background-3`**: `work.js` waits with a timer of 0 ms. Behind another tab a page gets one about every 0.5 s here, and browsers make them rarer later. A `MessageChannel` isn't held back.
- **`background-3`, cloud**: an empty work has to give a turn of its own, and in tests the time of the `TestClock`, also when nobody reads its value. The interpreter does that. Step 1 rests on it.
- **`vulkan`**: with one `VkInstance` that "stays until the program ends", a program whose window OpenGL paints is aborted at its end, also when the device was closed (`malloc_consolidate(): invalid chunk size`, 4 of 4, EGL without a
  window). It ends well if the instance of the kernels is destroyed, or with `_exit`. Yours has no window, so the crash on Wayland that your table names shouldn't concern it: not tried.
- **`vulkan`, `mosaic_compute`**: opening the card on a thread of its own still holds up OpenGL in the same process. So the kernels of a program with such a window should open theirs before the first picture that a card paints.
- **`cuda`**: `impl gpu` stands in the same place as `impl cuda`: `TARGETS` in `crates/mosaic_check/src/kernels.rs:29`, and the parser, which wants a `{` behind each name.
- **`space`**: `mosaic_c` needs the numbers of a value of the kind `Numbers` in a fixed order, and pages the same one. A function in `mosaic_ir` that lists the fields would keep both from having their own.
- **`cores.md`**, section 5: "if the work is only kernels, the page starts them itself" is narrower than what step 1 does. We correct it with that step.
