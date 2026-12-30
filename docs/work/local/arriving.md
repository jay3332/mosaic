# Addresses and files that the system opens

Status: working
Updated: 2026-12-29 23:58 UTC
Paths: std/core/services.mos, std/core/test.mos, crates/mosaic_abi/src/address.rs, crates/mosaic_check/src/apps/opens.rs, crates/mosaic_rt/src/front/places.rs, crates/mosaic_shell/src/{unix,windows}/single.rs, docs/design/asks-the-system.md

Number 14 of "Then" in [additions.md](../../design/additions.md). The design is in [asks-the-system.md](../../design/asks-the-system.md#addresses-and-files-that-the-system-opens).

## Done

- **Settings of an `app`**: `schemes`, `file_types` (with the struct `FileType`) and `once`. Packages for all systems register the first two.
- **The service `arrivals`**: `opened()` for files and `place(path)` for an answer to somebody who signs in. All other addresses go to their route. It takes the place of `on open(files)` and `router.arrival` in the first design: native programs have no handlers in the `app`.
- **One rule for the address**, `Address::of_program` in `mosaic_abi`, with a table as its test. The interpreter and native programs use it, pages have it in JavaScript for tests.
- **In tests**: `view.open(address)` and `view.open_files(paths)`.
- **Linux and Windows**: with `once`, a second start hands over to the one that runs, by D-Bus (`org.freedesktop.Application`) or `WM_COPYDATA`.
- **While the program that runs is ending, it takes nothing**, so the second one starts. On Linux it answers only when it goes on after that. While `window.closing()` keeps its window, it takes what comes and shows it.
- **At most 100 groups of files wait** for a program that asks for them. Then the oldest is forgotten.
- A warning, `app.files_unasked`. Specification, guide (signing in with `state` and PKCE), and what agents read.

## What changes for programs that are there

- An address with **any** scheme led to its place before, if a package had registered it by hand. Now only those in `schemes` do.
- A program with `schemes` is there only once on Linux and Windows. `once = false` gives back what was before.
- The names `arrivals` and `FileType` are in every program.
- `MOS_INTERFACE` is 41: `mos_app` has four more fields.

## How it was tested

- `tool.yml` compiled the command for Linux at 490c20f05.
- With that command: the 11 tests in `crates/mosaic_interp/tests/library/opened.mos` pass in the interpreter, the four new cases of the checker say what is expected, and the programs of chapters 12 and 14 of the guide have no errors or warnings.
- The tests of the crates wait for the runs of `local/three-together`: until then, pages, native programs, packages and handing over on Linux are not tested, and nothing for Windows, macOS, iOS and Android is compiled.

## Not confirmed

- That any system opens an address or a file with a program from a package.
- Handing over on Windows. On Windows, the program that runs can't be sure who has sent a message, so it only trusts it as much as an address from anybody.
- That a window comes to the front after that, above all with Wayland.

## What is missing for pages

Mosaic writes no manifest, so a page can't be installed, and `protocol_handlers`, `file_handlers` and `launch_handler` have no place to stand. Places need nothing: they are the address of the page.
