# Web output compared

The same four programs made with several tools, and a harness that compares the pages: size, start, time per operation, memory, and whether they do the same. It exists to hold what `mosaic build --target web` makes against the best there is. [RESULTS.md](RESULTS.md) is from a busy machine on 2026-12-24, before Mosaic could take part, so don't quote it.

```sh
npm ci
MOSAIC=../../target/release/mosaic node run.mjs   # after `cargo build --release -p mosaic_cli`
```

[`node bench/run.mjs`](../README.md) does all of this alone, gets what is missing, and measures programs with a window too. This builds everything into `dist/`, measures, and writes `results.json` and `RESULTS.md`. With default options that took 70 minutes on a machine with five times as much to do as it has cores. It needs Node 22 and [Playwright](https://playwright.dev) with Chromium, which isn't in `package.json`: `npm install --no-save playwright && npx playwright install chromium`.

```sh
node run.mjs --only size,check                       # half a minute, no timing
node run.mjs --variants mosaic,solid --programs rows # the hand-written one is always there too
node run.mjs --samples 30 --repeats 5                # more certainty
node run.mjs --clock wall                            # wall time instead of CPU time in the tables
node run.mjs --help
```

Every run without `--no-build` writes `dist/` anew, so don't start one while another is measuring.

## Programs

| | |
|---|---|
| `hello` | a line of text |
| `counter` | a number and two buttons |
| `rows` | the table of [js-framework-benchmark](https://github.com/krausest/js-framework-benchmark), with the same elements, classes and ids, but labels from a seeded generator and a small style sheet instead of Bootstrap |
| `todo` | a to-do list: add, toggle, filter, edit, delete |

[apps/mosaic/README.md](apps/mosaic/README.md) says exactly what they do, and where the pages made by Mosaic go. They are measured when they are there.

## Variants

| | | |
|---|---|---|
| `vanilla` | Hand-written | The start of the page is in its HTML. Rows are clones of a `<template>`, one listener on the table handles all rows, and lists are changed by a small keyed reconciler. It has no abstraction to pay for, so it is the 1× of every table |
| `control` | Hand-written again | The same pages measured a second time as if they were another tool. This has to come out as 1×, so it shows how much of the other ratios can be noise |
| `mosaic` | Mosaic | What `mosaic build` makes, if the variable `MOSAIC` names the command. Without it, whatever is in `apps/mosaic` |
| `solid` | Solid 1.9 | A signal per label, `createSelector` for the selected row |
| `solid2` | Solid 2.0 | The same, but each row compares its id with the selected one. `createProjection`, which takes the place of `createSelector`, would make selecting 1 ms faster and the script half as large again |
| `svelte` | Svelte 5 | Runes: raw state for the list, a class with a state field per row |
| `vue-vapor` | Vue 3.6, release candidate | Vapor mode, a shallow ref per label |
| `preact` | Preact 11 | Hooks, rows are class components with `shouldComponentUpdate` |
| `react` | React 19 | With its compiler, a reducer, and `memo` on rows |

Each is meant to be in the keyed style usual for that tool in js-framework-benchmark, but none is a copy of what is there. Exact versions are in `package.json`. All are bundled and minified by Rolldown, which is what Vite uses, as production builds.

## What is measured

- **Size**: `index.html`, `app.css` and `app.js`, each compressed with gzip at level 9 and with Brotli at 11, and added up.
- **Start**: a page opened in a new process without any cache, with everything until its first paint, and whatever its script does right after.
- **Operations**: every operation is done 5 times to warm up, then `--repeats` times per page, after collecting garbage. It starts at the beginning of a frame with a `click()` on the button, and ends when that frame is painted. Times come from trace events, as in DevTools' performance panel: script (with collecting garbage during it), style and layout, and everything the main thread did, so also preparing to paint, but not what other threads do.
  Operations of `counter` and `todo` are 30 to 100 clicks and key presses in one frame, with time for promise callbacks after each, so that nothing is put together that wouldn't be for a person. What is measured when nothing happens in a frame is 0.06 ms of script and 0.23 ms in all, and 100 clicks on something that doesn't listen are 0.44 and 0.61 ms.
- **Two clocks at once**: every trace event has a wall time and a CPU time of its thread. CPU time leaves out the time other programs were running, so it is what tables show by default. It still grows on a busy machine, because caches and cores are shared, so compare ratios of one run and not milliseconds of two. `results.json` has both.
- **Memory**: the JavaScript heap after collecting garbage: at the start, with 1,000 rows, and after creating and clearing them 5 times. Ten more cycles show whether something is kept each time.
- **Correctness**: real mouse and keyboard input, and a comparison with the hand-written page after each step. Comments, empty texts, white space between elements and scope classes are ignored. In `rows`, elements must also stay with their data. A wrong variant isn't timed, and the exit code is 1.

The pages of all variants are open at the same time and take turns in random order at every single operation. Ratios are taken of the samples that were measured right after each other, and tables show the median of those, with half the distance between the quartiles as ±. Taking whole pages in turns and dividing medians is not enough on a busy machine: the hand-written page then once took 10% longer than others for the same layout of the same elements.

## Differences from js-framework-benchmark

It throttles the CPU for short operations and measures wall time from a real click to the paint in traces; here nothing is throttled, and the time of the main thread counts. The style sheet is smaller than Bootstrap, so style takes less time and script weighs more. Its published ratios are therefore not equal to these, but the order of tools should be about the same.

## Files

```
apps/<variant>/     sources of the programs
shared/             data and styles
build.mjs           makes dist/<variant>/<program>/{index.html, app.css, app.js}
programs.mjs        steps to check, operations to time, and the code that runs in the page
run.mjs             the harness
trace.mjs           reads times out of traces
report.mjs          writes RESULTS.md
```

To add a tool, put its programs into `apps/<name>`, and its name into `build.mjs`, `run.mjs` and `report.mjs`.
