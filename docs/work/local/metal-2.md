# Windows that don't wait for shaders, and the ending `.mosaic`
Status: working
Updated: 2026-12-24 21:39 UTC
Paths: as on the board. Outside of them: `crates/mosaic_rt`, `crates/mosaic_shell` (`src/apple/frames.rs`, the probe and its tests), one line in `crates/mosaic_check/tests/look.rs`, one sentence each in `spec/src/chapters/{02-lexical,07-declarations}.typ` and `docs/design/language.md`

## Done
- **No window waits for a driver.** With `Choice::Best`, windows open with pixels. A thread loads the driver and compiles all shaders, and then the windows change to the graphics processor. `Choice::Gpu` still has it in the first frame. A blur is painted by the processor until then, because all shaders are ready before a window changes.
- `mosaic_gpu` has `Prepared::new`, for any thread, and `Gpu::prepared`. With Metal the result is the graphics processor itself. With OpenGL it is the compiled programs, where the driver gives them away (`glGetProgramBinary`). A context that gets none compiles as before.
- `mosaic_shell::gpu::Graphics` has `open_window` in place of `presentation`, and `wake`, which belongs into `App::wake`. `MOSAIC_RENDERER=later` begins with pixels and takes an emulated graphics processor, for tests.
- On Apple's systems the last pixels stay until the first picture of the graphics processor, and go in the same transaction.
- A program that ends meanwhile waits for one shader at most.
- **Both endings.** `mosaic_base::source` has `ENDINGS`, `without_ending`, `is_code` and `is_code_at`, and everything that named `.mos` uses them, packages too. `a.mos` next to `a.mosaic` is `module.name`, with both names.

The first frame, with the probe on an M1 Max, median of 12 starts each, while other work was running:

| | before | after |
| --- | --- | --- |
| Shaders that the system has never seen | 628 ms | 124 ms |
| A second time, with 12 more starts | 606 ms | 225 ms |
| Shaders that it knows | 209 and 230 ms | 196 and 222 ms |

The computer was busy, so only the difference in the first two rows means something. OpenGL wasn't measured.

## How it was tested
RESULTS

## Questions
None.

## For others
- `crates/mosaic_rt/src/services/http/apple.rs`: Apple's systems send and read headers as Latin-1. `bär` in a header arrived as one wrong byte, and came back as `bÃ¤r`. Now it is UTF-8 in both directions, as with libcurl. WinHTTP wasn't looked at.
- `crates/mosaic_rt/tests` couldn't be linked on macOS. They can now, and all pass there. The tests with windows still do nothing without `Xvfb`, and `without_a_terminal_and_a_display` is left out, because a Mac always has a display.
- `crates/mosaic_check/tests/look.rs` didn't compile, for one `&` too many. Three of its tests fail now that it does: `values`, `calls` and `one_file_is_like_all_files`.
- The specification and `language.md` say in one sentence each that files may end in `.mosaic`.
