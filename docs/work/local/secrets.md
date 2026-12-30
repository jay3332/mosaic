# Secrets in the place of the system

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 07:11 UTC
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

`shell.yml` 52692641861, with the real place of each system:

- **Linux** with a GNOME keyring, and **Windows** with its encrypted file: a text is kept, replaced by an empty and by a long one, there again for a second `Vault`, unknown to another program, and removed.
- **macOS**: failed. `set` with an empty text said that it is done, and the old one stayed, because the keychain in a file takes empty data as no change. Now a byte that is in no text stands for the empty one. *Try* 52697827535: `a_text_is_kept_replaced_and_removed` passes there now. It passed on Windows too, in *Try* 52698442299.

**Size**: pages without `secrets` (`hello`, `counter`, `chat`) are the same byte for byte. It was measured on `local/services`.

The services as a whole ran on all Android emulators (`shell.yml` 52695317480) and in the simulators of iPhone and iPad (52692641861). None of their tests keeps a secret.

Not run yet: `phone.py` of `build.yml` with the program that keeps one on a simulated iPhone and an Android emulator. Build 52694420516 passed on both, but its commit is from before this service.

## Not confirmed

- Everything on a real phone, and every dialog of a system: nobody has answered one.
- KWallet and KeePassXC.
- What the design lists under *To be tried*.

## Questions

None.

## For others

- In a page of `mosaic run`, a password that was typed and is no longer in its field isn't known to `again.js`. A state that still has it is kept in `sessionStorage` until the page is there again.
