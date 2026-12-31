# Benchmarks that anyone can repeat

Status: working
Updated: 2026-12-31 00:37 UTC
Paths: `bench/`, `.github/workflows/bench.yml`, `site/lib/content.mjs`, `site/src/site.mos`

Row 4 of section 7 in [reach.md](../../design/reach.md): one command, and a page with date, machine and versions.

## What somebody outside had to do before

For pages (`bench/web`):

1. Clone the repository, and install Node 22 and Rust.
2. `cargo build --release -p mosaic_cli`. No step of the README says so.
3. `npm install` in `bench/web`, then Playwright and its Chromium from somewhere else. The README says that Playwright isn't in `package.json`, but not how to get it so that the script finds it. Without it, the script ends with an error of Node, before it even answers `--help`.
4. Make Mosaic's pages. **Here most people stop.** `bench/web/apps/mosaic` only has a README, and without pages Mosaic is left out of the comparison, with one line that says so.
5. `node run.mjs`, for 70 minutes. It writes over `RESULTS.md`, whose numbers are from a busy machine and have no Mosaic in them.

For programs with a window (`bench/native`):

1. The toolkits: `node run.mjs --list` says well what is missing and how to get it.
2. Mosaic's counter, to-do list and rows. **Here everybody stopped**: they were only on `local/race`, which wasn't taken into the shared branch.
3. The probe, Tesseract, and a display or Xvfb. Each is only missed when its turn comes, after everything was built.
4. `node run.mjs`, for one to two hours. The results are in a second place and a second form.

What was wrong beyond the many steps:

- The only thing that filled `bench/web/apps/mosaic` was `crates/mosaic_js/runtime/build.mjs`. It takes scripts that people wrote by hand, as the generator was meant to write them one day. A number for "Mosaic" from them isn't one for what `mosaic build` makes.
- The results have the exact processor and the release of the kernel in them, and paths of libraries. An error can have paths of the person who ran it.
- Memory of pages, and the means of the ratios, were shown without a spread.
- Downloads began without a word: packages of npm for Electron and Tauri, crates, and Flutter's packages.

## Done

- `local/race` is in here, whole. Its three programs are right with the command of today (`mosaic check`, all-next at 5921da79d). Its tables stay as they are, with their date.
- `local/batch-2` is in here (3889d4cea). With its small prelude, the native programs and two parts of `bench/large` import what they use from `std.ui`, and the theme of the large project extends `Base`. `mosaic check` of batch-2 finds nothing in them, nor in the generated project with 100 components.
- **`node bench/run.mjs`** looks first at what is there, and says what is missing, how to get it, and what it would download. Without `--fetch` it stops there, and cargo, rustup and npm can't download anything either. `--short` is for trying, `--list` only looks. It builds Mosaic, starts `bench/web`, `bench/native` and, in the full form on Linux, `bench/large`, and writes one file into `bench/results`.
- That file has only what `bench/results.mjs` names: the date, the versions, the numbers, and of the computer its system, architecture, number of cores, and its card if that painted. If the name of the computer or its user, a path or an address is in it all the same, it isn't put into `bench/results`, and the command says where it is and what was found.
- **Mosaic's pages are made by `mosaic build`**, from sources in the repository. The counter and the to-do list are the same source for pages and for windows.
- **`node bench/page.mjs`** writes `bench/README.md`, which is also the page `/benchmarks` of the site. Each computer has a part of its own, which begins with where Mosaic takes more. A part is left out if the run was short, on a shared computer, on a busy one, from source that nobody else has, or had fewer than ten rounds; and programs with a window also if there was no display with a card. Now the page has no numbers, and says which are missing.
- Memory of pages and means of ratios have their spread.
- `.github/workflows/bench.yml` starts by hand only.

## How it was tested

- `node --test bench/test.mjs`, five tests with made-up results: what is kept, what is found, what is refused, and the page.
- `bench.yml` on GitHub's computer. Without `--fetch` the command said what it would download and stopped. With it, it got everything, built Mosaic, measured, and wrote a file that the page refuses. Mosaic's four pages say the same as the hand-written ones after every step, and its three programs with a window and those of GTK are right: [52868334139](https://github.com/jay3332/mosaic/actions/runs/52868334139), at 49b6dc26f, before `local/batch-2` was taken in.
- Two runs before that found what only shows on another computer: Babel looked for its presets in the folder where somebody starts the command, and the load average still had the compiler in it, so that the page would have refused a full run on a quiet computer too. `bench/web` now waits up to five minutes for that.
- Not tried by anybody: the full form, `bench/large` through this command, and macOS. Qt was left out in the runs, because the workflow doesn't install it.

## Questions

None.

## For others

1. **The computer with a card and a display** (the tenth machine): with 0.1.0, which has `local/small-tooltips` and `local/prelude-switch` in it (`local/first-screen` waits for 0.2.0, and the numbers don't wait for it), on a clean checkout that also has this command, from a terminal on its own desktop (so that `DISPLAY` is set), with nothing else running:

   ```sh
   node bench/run.mjs --list            # get what it says is missing, above all slint-viewer, slint-lsp and slint-compiler 1.19.1
   node bench/run.mjs --short --fetch   # does everything work?
   node bench/run.mjs --fetch           # the numbers
   node bench/page.mjs                  # says what isn't on the page, and why
   ```

   Then commit the file in `bench/results` and `bench/README.md`.
2. `bench/web/RESULTS.md` and `results.json` are from a busy machine and have no Mosaic in them. They can go when the first real file is there.
3. GitHub only starts a workflow by hand once it is on `main`. So `bench.yml` was tried as `try.yml` on `local/bench-once-try`, which can be deleted.
