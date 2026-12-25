# Fast builds

[Blaze](https://github.com/indexable-inc/blaze) is a second compiler for Rust, without rustc and LLVM. It checks all 34 crates in full, at less than half the cost of cargo in a new checkout and at about the same after an edit. It is no help with tests. So far it was only tried on Linux with x86-64.

| You want to | Use |
| --- | --- |
| Check a new checkout, or after taking in the shared branch | `ci/quick` with blaze. It shows the mistakes in all crates at once |
| Check after an edit, where cargo has checked everything before | Either |
| Run tests | `cargo test -p <crate> <name>` |
| Run a quick test of a high crate after an edit in a low one | Cargo with Cranelift, see below |
| Push | Always cargo: `cargo fmt`, `clippy` and `test` [as before](README.md#before-ready), for what you changed and what uses it |

## Blaze

```sh
curl -fsSL https://blaze-releases.ix.dev/install.sh | sh    # to ~/.blaze, and adds it to your PATH
blaze check                     # in the root of the repository, not in the folder of a crate
ci/quick                        # the same, and what blaze can't check goes to cargo
ci/quick --cargo mosaic_ir      # without blaze: a crate and all that use it
```

It needs glibc 2.34 or newer (Ubuntu 22.04, Debian 12), or a Mac with Apple silicon. If it says in a container that it can't confine programs, start the container with the profile from its [guide](https://github.com/indexable-inc/blaze/blob/main/docs/docker.md). Its store in `~/.blaze/store` serves all checkouts. It took 2 GB here and may grow to more than 16. If the disk is nearly full it keeps less, and then a checkout that wasn't used for a while costs as much as a new one. You can delete it at any time.

**Look at how it ends.** With 0, everything was checked in full. With 1 there are mistakes. With 2, something was `not checked`: then it has *not* looked into the functions of that crate and of those that use it, even if it shows no mistake. `ci/quick` ends with 0 only if one of the two has checked everything.

What it can't do:

- **Tests.** They have no network, no other programs and no files outside of the folder, and the code is eight times slower than ours. Only those of a few low crates get through.
- **Programs with our library.** It doesn't let build scripts read `std`, `examples` and `skills`, and ours go on without them. That is enough to check the code, but don't use a `mosaic` that blaze has built.
- **Other features than the default ones, and other systems** than the one it runs on.
- **Lints, and our version of Rust.** It behaves like a nightly of October 2026, so it takes functions that our stable Rust doesn't have.
- **It refuses some code that is right**, such as a generic argument that only follows from the expected type: write `pick::<&str>(…)`. If in doubt, `ci/quick --cargo <crate>`.

## Cranelift

Most of the time before a test runs goes to LLVM. Rust's nightly has a second way to make code, Cranelift. It is quick, but the code is five to six times slower, so take it for a few quick tests and not for a whole suite. It needs a target folder of its own:

```sh
rustup toolchain install nightly --component rustc-codegen-cranelift-preview
CARGO_TARGET_DIR=target/cranelift CARGO_PROFILE_DEV_CODEGEN_BACKEND=cranelift \
    cargo +nightly test -Zcodegen-backend -p mosaic_check --lib complete_matches
```

## Numbers

Seconds of processor time, and in brackets the seconds that passed: blaze 0.20261222.2 and Rust 1.97.0 on 25 December 2026, with four cores and a load of 50 to 70 from others. Compare the processor time. The rest is a hint.

| Check | Blaze, 34 crates | `cargo check`, 21 crates |
| --- | --- | --- |
| New checkout | 48 (604) | 110 (830) |
| New function in `mosaic_lsp` | 4 to 5 (14 to 71) | 4 (28) |
| New function in `mosaic_check` | 5 to 12 (27 to 170) | 6 (43) |
| New function in `mosaic_ir`, or a new body | 0.3 to 22 (2 to 216) | 6 (41 to 124) |
| New field in `mosaic_ir::Program` | 20 (406) | 14 (201) |

| Tests | LLVM | Cranelift | Blaze |
| --- | --- | --- | --- |
| Build those of `mosaic_check --lib` and all that they use | 223 (1461) | 94 (289) | can't |
| Edit in `mosaic_ir`, then one test of `mosaic_check` | 23 (456) | 14 (31) | can't |
| Edit in `mosaic_check`, then one test of it | 3.4 (24) | 6.0 (12) | can't |
| Edit in `mosaic_solver`, then one test of it | 0.5 (3) | 0.5 (4) | 0.9 (5) |
| Run all tests of `mosaic_layout` | 3 (20) | 20 (116) | 66 (178), with building them |

Another linker gains nothing: on x86-64 Linux Rust already uses lld, which links the tests of `mosaic_check` in 0.3 seconds, and mold needs 0.7. Neither does sccache for several checkouts on one computer: it leaves out what cargo builds incrementally, and without that it finds nothing of our crates in a second folder, because the paths are different.
