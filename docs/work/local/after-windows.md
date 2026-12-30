# After the windows

Status: working
Updated: 2026-12-30 17:06 UTC
Paths: `crates/mosaic_shell/src/apple/macos/`, `crates/mosaic_media/src/apple.rs`, `crates/mosaic_bundle/src/macos/ios.rs`, `crates/mosaic_tools/src/stage/`, `crates/mosaic_rt/android/java/dev/mosaic/`

`local/seven-together` (`d8521546c`) with `local/all-next` (`9064f38a6`), and three small things on top. Then `local/six-together` (`48714cafe`) and `local/video` (`27ff85cfd`).

## The merge

Eight files were in conflict:

| File | Solved |
|---|---|
| `mosaic_rt/android/java/dev/mosaic/Services.java` | The version of all-next. What sound and video had added there, `askToRecord`, `askToSee`, `turned` and the reason that somebody reads who has said no, is in a class of its own, `Devices.java`, which is `Asking.java` now |
| `mosaic_rt/src/front/desktop.rs` | all-next: `MENUS` is a `Hook` |
| `mosaic_tools/src/build/uses.rs` | Both. Requests are added to `java` after a player has been found that needs the network |
| `mosaic_tools/src/build/library.rs` | `Uses::of` as in seven-together, `options.develop` from all-next |
| `mosaic_tools/src/stage/trying/tests.rs` | Both tests |
| `mosaic_fuzz/src/unfinished/mod.rs` | all-next's `letter_start`; `letter_at` did the same and is gone |
| `mosaic_c/tests/golden/views.c` | seven-together, with `.films` |
| `docs/design/additions.md` | Row 22 from all-next, row 24 from seven-together |

Git didn't see these:

- Such a class has to be known in `dex.rs`, in `library.rs`, in `uses.rs` (`camera.` and `microphone.`), in `services/android.rs` and among the taken names in `mosaic_c/src/views/java.rs`.
- A program with the microphone has `Media.java` too, although it doesn't need it: the service pauses what is played, with a service that also plays. It needs no permission.
- A test of all-next calls `Uses::of` with `false`, which is `None` now.

`local/six-together` and `local/video` had no conflicts. Video changed no file here: seven-together had all of it already, also `e9d835362`, which repairs the line in `mosaic_rt` for Rust 1.100.1.

Then came the newest of both, `local/seven-together` (`cc449f64d`) and `local/all-next` (`8f77217f7`):

| File | Solved |
|---|---|
| `Services.java`, `services/android.rs`, `dex.rs`, `app.rs` | The other machine had made the same class for the microphone and the camera, `Asking.java`. It stays, and `Devices.java` is gone |
| `mosaic_bundle/src/android/library.rs`, `mosaic_c/src/views/java.rs` | No conflict, but `Asking` was missing in both: a library for Android would never have got the microphone or the camera |
| `mosaic_tools/src/build/uses.rs` | The tests of the other machine |
| `mosaic_tools/src/stage/trying/tests.rs` | Both tests, with one program |
| `mosaic_tools/src/docs/mod.rs` | `is_inside` from seven-together and `bare` from all-next. `sound_in` stays away, because there are sounds now |

## Done

- **Keys of menus on macOS.** While the settings are in front, ⌘N of the first window's *New note* works. `Shell::set_menus` is told whose menus they are, and a view leaves the keys of another window's menus to the bar. Those for editing (⌘C, ⌘V, …) stay with the window in front. `mosaic run` does the same.
- **`mosaic try`** says after `window.open` in a component alone: `asked for another window, which only the whole `app` has: name its file instead of a component`. It says so too for a program that is running.
- **The privacy file** for iOS has the entry for the system's boot time, reason `35F9.1`, if the program takes `mach_absolute_time` from the system. That is seen in the program itself, so only programs that play something have it.
- **Camera and microphone without a usage text** on iOS and macOS: Apple ends such a program when it asks. Now `Info.plist` is looked at first, and the program gets the error `failed` with `the Info.plist of the app has no NSCameraUsageDescription`. `mosaic build` refuses an app without a reason already, so this is for libraries in apps of others and for bundles made by hand.

What each needs:

| | iOS and macOS | Android |
|---|---|---|
| Camera | `NSCameraUsageDescription`, from `camera_reason` | `CAMERA`. Without it in the manifest the answer is no, and nothing ends |
| Microphone | `NSMicrophoneUsageDescription`, from `microphone_reason` | `RECORD_AUDIO`, the same |
| Video and sound | No text. On iOS the entry in the privacy file, and `UIBackgroundModes` if it goes on in the background | `INTERNET` if it may come from elsewhere, and the service for the background. Both were there |

## How it was tested

- *Tool* 52781350198 on `9b1db086d`, and 52787440752 on `71481ffe6` with video and `local/six-together`: the command builds on Linux.
- *Shell* 52793927832 (`apple`) on `d65180843` has failed at two tests, and both mistakes were in the tests:
  - On macOS, ⌘J of another window's menu has reached the bar. Then the test took the ⌘ key for the ⌘C that it was waiting for.
  - `only_what_is_used_is_there_in_java` expected no `Media.java` for the microphone, see above.
- What has passed in that run: the tests on the iPhone and the iPad. The names in packages for iOS, where only the program with sound has `mach_absolute_time`, and its privacy file has the entry. The test in a bundle on macOS whose `Info.plist` has no text for the microphone. All tests of `mosaic_bundle`, and that of `mosaic try`.
- With the first one: `mosaic try x.mos:First` says the sentence after each of two clicks, and with the whole `app` the second window opens as before.

## Not confirmed

- Both repaired tests haven't run again, and the names in packages for macOS were not looked at, because the job ended before. That takes one more run of `part=apple`.
- A shortcut that only the settings window handles itself, and that is also in the first window's menus, now goes to the menus.
- Android's side of the table is only read in the source: nobody has started a program without the permission on a device.

## Questions

None.

## For others

- An `.xcframework` has no privacy file. An app with a Mosaic library that plays something has to put `35F9.1` into its own. `mosaic build` could say so, as it does for usage texts.
