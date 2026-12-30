# Benchmarks that anyone can repeat

Status: working
Updated:
Paths: `bench/`, `.github/workflows/bench.yml`, `site/lib/content.mjs`

Row 4 of section 7 in [reach.md](../../design/reach.md): one command, and a page with date, machine and versions.

## What somebody outside has to do today

For pages (`bench/web`):

1. Clone the repository, and install Node 22 and Rust.
2. `cargo build --release -p mosaic_cli`. No step of the README says so.
3. `npm install` in `bench/web`, then Playwright and its Chromium from somewhere else. The README says that Playwright isn't in `package.json`, but not how to get it so that the script finds it. Without it, the script ends with an error of Node, before it even answers `--help`.
4. Make Mosaic's pages. **Here most people stop.** `bench/web/apps/mosaic` only has a README, and without pages Mosaic is left out of the comparison, with one line that says so.
5. `node run.mjs`, for 70 minutes. It writes over `RESULTS.md`, whose numbers are from a busy machine and have no Mosaic in them.

For programs with a window (`bench/native`):

1. The toolkits: `node run.mjs --list` says well what is missing and how to get it.
2. Mosaic's counter, to-do list and rows. **Here everybody stops**: they aren't in the repository, and never were.
3. The probe, Tesseract, and a display or Xvfb. Each is only missed when its turn comes, after everything was built.
4. `node run.mjs`, for one to two hours. The results are in a second place and a second form.

What is wrong beyond the many steps:

- The only thing that fills `bench/web/apps/mosaic` is `crates/mosaic_js/runtime/build.mjs`. It takes scripts that people wrote by hand, as the generator was meant to write them one day. A number for "Mosaic" from them isn't one for what `mosaic build` makes.
- The results have the exact processor and the release of the kernel in them, and paths of libraries. An error can have paths of the person who ran it.
- Memory, and the means of the ratios, are shown without a spread.
- Downloads begin without a word: packages of npm for Electron and Tauri, crates, and Flutter's packages.

## The plan

- `node bench/run.mjs` looks first at what is there, says what is missing with the command that gets it, and says what it would download. It only downloads with `--fetch`. `--short` takes minutes, without it everything is measured. It builds Mosaic's programs with `mosaic build`, starts the two scripts that exist, and writes one file into `bench/results/`.
- Mosaic's sources stand beside those of the others, in `bench/web/apps/mosaic` and `bench/native/apps/mosaic`.
- `node bench/page.mjs` makes `bench/RESULTS.md` out of these files, with the reports that exist, and the site shows it. Each machine has a part of its own. Short runs and shared computers are refused.
- `.github/workflows/bench.yml` starts by hand and does the short run.
