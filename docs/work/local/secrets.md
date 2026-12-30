# Secrets in the place of the system

Status: working
Updated: 2026-12-30 03:46 UTC
Paths: `docs/design/secrets.md`

The service `secrets`: small texts, such as the token of somebody who has signed in, where the system keeps its own. [The design](../../design/secrets.md).

## Done

- The design. Nothing is built.

## How it was tested

Not yet. What the design expects without documentation is listed there under *To be tried*.

## Questions

- **Windows:** a file encrypted with `CryptProtectData` and not the Credential Manager, because that one takes 2560 bytes at most. The person doesn't find it in the settings of Windows then.
- **macOS:** the file-based keychain, because the newer one needs a provisioning profile, which our packages don't have.
- A fourth error, `.failed(message)`, for a full disk and the like, beside `refused`, `locked` and `unsupported`.
- Texts only; bytes go in as `base64()`.

## For others

- A page that is shown by `mosaic run` keeps its state in `sessionStorage` while it is loaded anew (`runtime/src/again.js`). I saw nothing there that leaves out a state with a typed password. Not tried.
