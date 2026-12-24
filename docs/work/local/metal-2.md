# Windows that don't wait for shaders, and the ending `.mosaic`
Status: ready
Updated: 2026-12-24 22:15 UTC
Paths: as on the board. Outside of them: `crates/mosaic_rt`, `crates/mosaic_shell` (`src/apple/frames.rs`, the probe and its tests), one line in `crates/mosaic_check/tests/look.rs`, a step in `.github/workflows/ci.yml`, one sentence each in `spec/src/chapters/{02-lexical,07-declarations}.typ` and `docs/design/language.md`

## Done
- **No window waits for a driver.** With `Choice::Best`, windows open with pixels. A thread loads the driver and compiles all shaders, and then the windows change to the graphics processor. `Choice::Gpu` still has it in the first frame. A blur is painted by the processor until then, because all shaders are ready before a window changes.
- `mosaic_gpu` has `Prepared::new`, for any thread, and `Gpu::prepared`. With Metal the result is the graphics processor itself. With OpenGL it is the compiled programs, where the driver gives them away (`glGetProgramBinary`). A context that gets none compiles as before.
- `mosaic_shell::gpu::Graphics` has `open_window` in place of `presentation`, and `wake`, which belongs into `App::wake`. `MOSAIC_RENDERER=later` begins with pixels and takes an emulated graphics processor, for tests. Otherwise no shaders are compiled for one that is only emulated.
- On Apple's systems the last pixels stay until the first picture of the graphics processor, and go in the same transaction.
- A program that ends meanwhile waits for one shader at most.
- **Both endings.** `mosaic_base::source` has `ENDINGS`, `without_ending`, `is_code` and `is_code_at`, and everything that named `.mos` uses them, packages too. `a.mos` next to `a.mosaic` is `module.name`, with both names.

The first frame, with the probe on an M1 Max, median of 12 starts each, while other work was running:

| | before | after |
| --- | --- | --- |
| Shaders that the system has never seen | 628 ms | 124 ms |
| A second time, with 12 more starts | 606 ms | 225 ms |
| Shaders that it knows | 209 and 230 ms | 196 and 222 ms |

The computer was busy, so only the difference in the first two rows means something. With OpenGL the first frame wasn't measured: Mesa's emulation compiles most of its work while it paints, which says nothing about a real driver.

## How it was tested
- On an M1 Max with macOS 26.3: all tests of `mosaic_gpu` for release, and for debugging with the checks of Metal; clippy for `mosaic_gpu` and `mosaic_shell` with and without `gpu`; the unit tests of `mosaic_shell`, and all tests of `mosaic_rt`.
- The change itself was recorded at 240 pictures a second, with an opaque and a transparent window: no picture differs from the one before by more than 1 of 255.
- Linux, in CI with Mesa: all tests of `mosaic_gpu`, and all ten of `mosaic_shell/tests/gpu.rs` on X11 and Wayland, with the new `windows_change_when_it_is_ready` on both. `another_context_takes_all_compiled_programs` shows that a second context compiles nothing. CI has a step for this now, which didn't exist: until then nothing ran OpenGL there.
- Both endings: `mosaic_base`, `mosaic_check`, `mosaic_tools`, `mosaic_cli` and `mosaic_lsp`. What fails there fails on the shared branch alone as well, compared by name: 2 cases of `golden` and 3 of `look` in `mosaic_check`, `every_template_is_right` in `mosaic_tools`, and 22 tests of `mosaic_lsp`.

Not tested:
- **iOS.** The code compiles for it. The simulator didn't start any program on this computer today, not even those of the system, so the change was never seen there.
- **Windows.** It compiles, but no driver was there to run it.
- A real driver for OpenGL, which may refuse compiled programs. Then the context compiles, as before.

`cargo clippy` with a newer Rust complains about `chunks_exact` in `crates/mosaic_gpu/tests/x11.rs:146`, which isn't new.

## Questions
None.

## For others
- `crates/mosaic_rt/src/services/http/apple.rs`: Apple's systems send and read headers as Latin-1. `bär` in a header arrived as one wrong byte, and came back as `bÃ¤r`. Now it is UTF-8 in both directions, as with libcurl. WinHTTP wasn't looked at.
- `crates/mosaic_rt/tests` couldn't be linked on macOS. They can now, and all pass there. The tests with windows still do nothing without `Xvfb`, and `without_a_terminal_and_a_display` is left out, because a Mac always has a display.
- `crates/mosaic_check/tests/look.rs` didn't compile, for one `&` too many. Three of its tests fail now that it does: `values`, `calls` and `one_file_is_like_all_files`.
- `.github/workflows/ci.yml`: the job for Linux installs Mesa, Xvfb and sway, and tests `mosaic_gpu` and the windows of `mosaic_shell` that use it. It takes about two minutes more.
- `Prepared::new` takes two arguments: whether one that is only emulated is worth compiling for, and the flag that stops it.
- The specification and `language.md` say in one sentence each that files may end in `.mosaic`.
