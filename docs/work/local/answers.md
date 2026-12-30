# Messages with buttons and answers

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 04:14 UTC
Paths: `std/core/services.mos`, `std/core/test.mos` (`notifications`), `crates/mosaic_check` (`body/address.rs`, `body/call.rs`), `crates/mosaic_ir/src/outside.rs`, `crates/mosaic_interp`, `crates/mosaic_tools`, `crates/mosaic_preview`, `crates/mosaic_js`, `crates/mosaic_c`, `crates/mosaic_rt`, `crates/mosaic_shell`, `crates/mosaic_bundle` (Windows), chapters 15 and 19

The design is *Messages with an answer* in [`asks-the-system.md`](../../design/asks-the-system.md). `MOS_INTERFACE` is 54.

## Done

Everything here is written, and none of the Rust, C, JavaScript, Java and Swift has been compiled or run.

- `notifications.ask(title, text, buttons, to, id)` gives `opened`, `button(at)`, `closed` or `refused`. `show` and `schedule` have `to`. A click opens that place by itself.
- The old `notifications.ask()` for the permission is `notifications.request()`. `notification.request` names it for whoever still writes the old call, with a fix. `notification.buttons` is for more than three buttons. `to` is checked like every other address in a program.
- `TestNotifications` answers a message in one line, and opens its place.
- `Notification::place`, `Shell::hear_places` and `Notice::Place` in `mosaic_shell`: clicks on messages of earlier runs, and on those that were planned. macOS and iOS keep the place in the message, Android in the `PendingIntent`, Windows in what it gives back for a click.
- On Windows the installer writes the class that is started for a click, only for a program that uses `to`. Windows takes it away with the program. The program only reads it.
- On Android a place counts only with a key that the program has made for itself, so other programs can't send one.
- Linux, pages and terminals have nothing after the end of the program.

## How it was tested

- The two services and their fake, as a file of their own with a command from before: 6 tests pass, and 2 that should fail do.
- `rustfmt`, `dup-methods.py` (33, as before), `jsnames.py` and `spec/diagnostics.py` find nothing.

New tests that have not run: `asked.mos` in the interpreter, C and pages; a page test for clicks; `messages with buttons, and places` in the checker, whose expected text has to be written by a run with `update=true`; places in the probes for macOS, iOS and Android; on Windows one that calls the class as the system does, with the program running and not.

## Not confirmed

- That a program without `ask` and `to` doesn't get larger. Pages with only `show` should be the same byte for byte. Native programs get a few instructions that look whether there are such messages, and native programs in a page also a function and some lines of `mosaic.js`. Nothing was measured.
- That Windows reads the class of a click from the entries for all users, which is where the installer writes them. Its guide only shows those of one user. The test calls the class itself and doesn't show this.
- Clicks after the end of a program on real devices.
- In a terminal, a message stays when the call that has asked is cancelled.
- Inside another program (`embed.rs`), `ask` has no answer until it is cancelled.

## Questions

None.

## For others

- `notifications.ask()` in programs of others is now `notifications.request()`.
