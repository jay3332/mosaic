# Addresses and files that the system opens

Status: working
Updated: 2026-12-29 23:59 UTC
Paths: std/core/services.mos, std/core/test.mos, crates/mosaic_abi/src/address.rs, crates/mosaic_check/src/apps/opens.rs, crates/mosaic_rt/src/front/places.rs, crates/mosaic_shell/src/{unix,windows}/single.rs, docs/design/asks-the-system.md

Number 14 of "Then" in [additions.md](../../design/additions.md). The design is in [asks-the-system.md](../../design/asks-the-system.md#addresses-and-files-that-the-system-opens).

## Done

- **Settings of an `app`**: `schemes`, `file_types` (with the struct `FileType`) and `once`. Packages for all systems register the first two.
- **The service `arrivals`**: `opened()` for files and `place(path)` for an answer to somebody who signs in. All other addresses go to their route. It takes the place of `on open(files)` and `router.arrival` in the first design: native programs have no handlers in the `app`.
- **One rule for the address**, `Address::of_program` in `mosaic_abi`, with a table as its test. The interpreter and native programs use it, pages have it in JavaScript for tests.
- **In tests**: `view.open(address)` and `view.open_files(paths)`.
- **Linux and Windows**: with `once`, a second start hands over to the one that runs, by D-Bus (`org.freedesktop.Application`) or `WM_COPYDATA`.
- **Nothing is lost while the program that runs is closing.** It either takes the address, or the second one starts. If it has taken one while `window.closing()` kept the window, and ends all the same, it starts itself again with it. The runtime can't see that a question was answered with "no", so this can also happen when somebody ends the program by a button of its own later.
- **At most 100 groups of files wait** for a program that asks for them. Then the oldest is forgotten.
- A warning, `app.files_unasked`. Specification, guide (signing in with `state` and PKCE), and what agents read.

## What changes for programs that are there

- An address with **any** scheme led to its place before, if a package had registered it by hand. Now only those in `schemes` do.
- A program with `schemes` is there only once on Linux and Windows. `once = false` gives back what was before.
- The names `arrivals` and `FileType` are in every program.
- `MOS_INTERFACE` is 41: `mos_app` has four more fields.

## How it was tested

Nothing is compiled yet. The service itself was tried as a copy in a finished command: 6 tests.

## Not confirmed

- That any system opens an address or a file with a program from a package.
- Handing over on Windows. On Windows, the program that runs can't be sure who has sent a message, so it only trusts it as much as an address from anybody.
- That a program starts itself again after its end, above all in an AppImage or a Flatpak. Only what it gets as arguments has a test.
- On macOS, the system gives an address to the program that runs. If that ends from an older wish to close, the address is lost: there is no second start.
- That a window comes to the front after that, above all with Wayland.

## What is missing for pages

Mosaic writes no manifest, so a page can't be installed, and `protocol_handlers`, `file_handlers` and `launch_handler` have no place to stand. Places need nothing: they are the address of the page.
