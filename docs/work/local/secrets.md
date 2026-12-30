# Secrets in the place of the system

Status: working
Updated: 2026-12-30 06:25 UTC
Paths: `std/core/secrets.mos`, `crates/mosaic_secrets`, `crates/mosaic_rt/src/services/{secrets,keystore}.rs`, `crates/mosaic_rt/src/stop.rs`, `crates/mosaic_interp/src/runtime/secrets.rs`, `docs/design/secrets.md`

The service `secrets`: small texts, such as the token of somebody who has signed in, where the system keeps its own. [The design](../../design/secrets.md).

## Done

- `std.secrets` with `get`, `set` and `remove`, and `TestSecrets` in `std.test`.
- `mosaic_secrets` has the place of each system, one file for each: the keychain, the Secret Service, a file that Windows encrypts. `mosaic_rt` brings the one of Android along. `mosaic run` uses the same code, under a name of its own.
- What `set` and `get` have is hidden in all tools, in `print` and in the message of a stop, with the code that hides typed passwords. It moved to `mosaic_secrets`.
- Pages say `.unsupported`, and why in one line while they are developed.
- `MOS_INTERFACE` 56, together with the other services.
- `mosaic run` keeps no state of a page any more that has what stands in a field for passwords.
- A section in the guide next to `storage`, and in the specification.

## How it was tested

No run has passed as a whole yet. It is part of `local/services`, and is tested there.

*Try* 52689726340 (`c63f650b2`): the tests of `mosaic_secrets` passed on Linux: what is hidden, the order of the calls, and the encrypted file, with a stand-in for the encryption. The one with the real place of the system leaves itself out there, because the runner has no keyring.

*Try* 52691804005 (`bfd0ab64f`): the tests of the interpreter for `secrets` and for what is hidden passed. Of those of the tools, one failed, because it looked for words that the answer has in two parts. Nothing of a secret was in the answer. It is corrected in `476a44e7b`, which no run has tested yet.

With an older command and a stand-in for the system: `secrets.mos` of the library, its tests, the example of the guide and the program for phones.

Not run yet, as far as this report knows: `shell.yml`, where the test of `mosaic_secrets` uses the real keychain of macOS, the real file of Windows, and a GNOME keyring. After that `build.yml`, where `phone.py` starts a program that keeps a secret on a simulated iPhone and an Android emulator. That a program without `secrets` has nothing of it isn't measured yet.

## Not confirmed

- Everything on a real phone, and every dialog of a system: nobody has answered one.
- KWallet and KeePassXC.
- What the design lists under *To be tried*.

## Questions

None.

## For others

- In a page of `mosaic run`, a password that was typed and is no longer in its field isn't known to `again.js`. A state that still has it is kept in `sessionStorage` until the page is there again.
