# Secrets in the place of the system

Status: working
Updated: 2026-12-30 04:06 UTC
Paths: `std/core/secrets.mos`, `crates/mosaic_secrets`, `crates/mosaic_rt/src/services/{secrets,keystore}.rs`, `crates/mosaic_rt/src/stop.rs`, `crates/mosaic_interp/src/runtime/secrets.rs`, `docs/design/secrets.md`

The service `secrets`: small texts, such as the token of somebody who has signed in, where the system keeps its own. [The design](../../design/secrets.md).

## Done

- `std.secrets` with `get`, `set` and `remove`, and `TestSecrets` in `std.test`.
- `mosaic_secrets` has the place of each system, one file for each: the keychain, the Secret Service, a file that Windows encrypts. `mosaic_rt` brings the one of Android along. `mosaic run` uses the same code, under a name of its own.
- What `set` and `get` have is hidden in all tools, in `print` and in the message of a stop, with the code that hides typed passwords. It moved to `mosaic_secrets`.
- Pages say `.unsupported`, and why in one line while they are developed.
- `MOS_INTERFACE` 55.
- `mosaic run` keeps no state of a page any more that has what stands in a field for passwords.
- A section in the guide next to `storage`, and in the specification.

## How it was tested

No run yet.

## Not confirmed

- Everything on a real phone, and every dialog of a system: nobody has answered one.
- KWallet and KeePassXC.
- What the design lists under *To be tried*.

## Questions

None.

## For others

- In a page of `mosaic run`, a password that was typed and is no longer in its field isn't known to `again.js`. A state that still has it is kept in `sessionStorage` until the page is there again.
