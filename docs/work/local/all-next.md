# The joined state of 30 December, tested as one
Status: ready
Updated: 2026-12-30 21:07 UTC
Paths: none of its own

## Done
More than forty branches were tested together as `local/all-next`. Where one of their reports says that something hasn't run yet, it has run here.

| Run | What | On | Result |
| --- | --- | --- | --- |
| 52762778840 | `mosaic_js mosaic_tools` | 5921da79d | One failure, in a test: d4508ad51, 1c757ebf6 |
| 52763273230 | `mosaic_c mosaic_rt mosaic_lsp mosaic_live` | 5921da79d | Two, in `mosaic_lsp`: 57a3603e3 |
| 52763625960 | `mosaic_interp mosaic_check mosaic_package mosaic_cli` | 99dc504fc | Two pictures of terminals: 803778538 |
| 52768486720 | `mosaic_fuzz` with pages and native programs | 486457eb0 | Random programs agree. Two about the crate itself: e2fcbd942 |
| 52765160229, 52774728520 | `mosaic_scene mosaic_layout mosaic_ir mosaic_prove` | cc402cfa2, d04059173 | Only `everything_in_the_library_fits` |
| 52775061806 | `mosaic_lsp mosaic_cli mosaic_fuzz mosaic_check` | d04059173 | One, in `mosaic_lsp`: 48714cafe. It passes since then |
| 52771263863 | Android 14, 15 and 16 | 3be62c5ee | Passed |
| 52788684980 | Windows, input and what programs contain, on Linux | 9064f38a6 | Passed |
| 52785094387 | The site in three browsers, and the playground | 13bcf41db | Passed |

With all of the tenth machine's work (sound, video, camera, settings window, lines in scenes) and the finished prover:

| Run | What | On | Result |
| --- | --- | --- | --- |
| 52804656702 | `mosaic_c mosaic_rt mosaic_lsp` | 17b856c1d | Passed, no expected text changed |
| 52807022924 | `mosaic_cli mosaic_tools mosaic_check` | 996bf0406 | Passed, no expected text changed |

## How it was tested
The commit in the last column is the repair of what failed.

## Questions
None.

## For others
- `everything_in_the_library_fits` stays red until `prove-right` is in.
- The code for macOS and iPads of `menu-keys` passed in the Apple run 52835274709, that of `parts-on-apple` in 52777046516.
- Windows and macOS haven't tested this state as a whole.
