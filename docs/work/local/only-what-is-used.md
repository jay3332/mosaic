# Packages have only what the program uses

Status: ready
Updated: 2026-12-30 17:43 UTC
Paths: `crates/mosaic_rt/src/{runtime.rs,front,services}`, `crates/mosaic_rt/android`, `crates/mosaic_shell/android`, `crates/mosaic_shell/src/{android,apple}`, `crates/mosaic_bundle/src/android`, `crates/mosaic_tools/src/build`, `crates/mosaic_secrets/src/system/apple.rs`, `crates/mosaic_c/src/whole/library.rs`, `crates/mosaic_cli/tests/examples/only_used.py`, `.github/workflows/shell.yml`

## What reached a package without being used

*Seen* means in a package of a program with only `Text("Hello")`, made by a run of `65fc6efdf` or before, and *read* only in the source. `only_used.py` makes these packages in `shell.yml`.

| Service | macOS and iOS (seen, run 52710176764) | Android (read) | Linux, and Windows made there with MinGW (seen, run 52713854073) |
| --- | --- | --- | --- |
| `secrets` | **the framework `Security`** | nothing | Linux nothing, Windows `crypt32.dll` |
| `notifications` | **the framework `UserNotifications`, and `UNUserNotificationCenter`** | **`Notes`, and a part of `Services`**. The permission and the receiver only with `notifications` in `mosaic.toml` | **names on the bus, names of toasts** |
| `location` | **`CLLocationManager` and the path of `CoreLocation`, without a reason in `Info.plist`** | **`Position` with `LocationManager`**. The permission only with the service or a `location_reason` | **names of GeoClue and the portal, `Windows.Devices.Geolocation`** |
| `share` | **`NSSharingServicePicker`, `UIActivityViewController`** | a method of `Services`, which stays | nothing |
| `speech` | nothing | **a part of `Services` with `TextToSpeech`**. `<queries>` only with the service | nothing found |
| `gamepad` | nothing | **`Gamepads` with `InputManager` and `Vibrator`** | Linux nothing, Windows `Windows.Gaming.Input` |
| sound, on its way | nothing on this branch | **`Media`**, though nothing can call it yet | nothing |
| `http`, sockets | nothing | **a part of `Services` with `HttpURLConnection`**. `INTERNET` only when it is used | the name `libcurl`, and `winhttp.dll` |
| `haptics` | nothing then, now always there | one method of the activity, which needs no permission | nothing |
| `files` | iOS: `UIDocumentPickerViewController`, which needs no reason and stays | `Files`, which stays: it also opens files that the system gives to the program | the portal, dialogs |
| `clipboard` | always there: text fields need it | `Clipboard`, always there | always there |

- **The first table was wrong about `location`, `share` and messages on Apple systems.** The source keeps their code behind a variable that only the service sets. But the optimizer sees the whole library, finds that only one function is ever stored there, and calls that one directly. So the main loop named the code in each program. What is behind an `OnceLock` (`speech`, `secrets`) wasn't concerned, which fits. *Shell* 52726236071 confirms it: with `Hook` the location, sharing and `Security` are gone from every program that doesn't use them.
- In that run, messages were still in each program, because the loop also called the plain ones (`notifications.show`, `notifications.ask`) directly. They have a hook now, too.
- What a finger feels is in every program since the zoomable views have come in: something that comes loose does it by itself. No store asks about it.
- Apple's store looks for `CLLocationManager` and wants a reason for it, so this may have concerned each app for iPhones.
- **Linux:** `libcurl` is only a name there. It is opened when it is needed, and each program with pictures may need it, whose addresses nobody knows before. So it stays.
- **Windows, made on another system with MinGW:** the code of all services is in each program, not only the names. The compiler doesn't keep the functions of the library apart for this linker (`"function-sections": false` for `x86_64-pc-windows-gnu`), so the linker can't leave any out, and `Hook` changes nothing there. Counted from what each service adds on Linux and doesn't add here, that is at most about 330 kB of 3.9 MB. `-Zfunction-sections=yes` was tried: the program with a text went from 3,879,936 to 3,865,600 bytes and still had all names, so the flag isn't used. Why this linker still keeps the functions wasn't looked into. It costs nobody a permission or an entry in a store, so nothing is changed. Programs made on Windows with the linker of Microsoft haven't been looked at; for them the compiler does keep functions apart.
- **Keys of `Info.plist` and permissions are right already.** `uses.rs` finds what is used. A reason in the `app` counts without the service, too, on purpose: for a function in Swift or Java (`docs/design/asks-the-system.md`).
- **`PrivacyInfo.xcprivacy`** is in every project for iOS, always with one entry: times of files, reasons `C617.1` and `3B52.1`. Seen: the program calls `stat`, `lstat`, `fstat` and `fstatat`, and nothing else of Apple's list.

## Sizes

The program with a text, in bytes, optimized as `mosaic build` does it.

| | Before | After |
| --- | ---: | ---: |
| macOS, the program | 2,521,312 | 2,453,104 |
| macOS, `.dmg` | 1,373,680 | 1,332,048 |
| iPhone, the program | 2,467,968 | 2,434,456 |
| Linux, the program | 3,106,496 | 3,069,528 |
| Linux, AppImage | 2,603,512 | 2,578,936 |
| Windows, made on Linux | 3,865,088 | 3,879,936 |
| Android, `classes.dex` | 90,572 | 52,056 |
| Android, `.apk` with both processors | | 5,355,457 |
| Android, `.aab` | | 2,860,037 |

## Done

- **Apple:** `Security` and `UserNotifications` are loaded with the first question, as the other three were already, and are off the linker's list.
- **All systems:** `Hook` in `mosaic_rt/src/runtime.rs` keeps what only some programs have, and hides from the optimizer what is stored. The six variables of the desktop and the two of pages are such hooks now, and `share` and plain messages have one, too.
- **Android:** `Services.java` is split: `Web` has requests, `Voice` reads aloud, `Messages` asks and shows. The activity finds `Notes` and `Position` by their names, through the interface `Part`. `uses.rs` says which parts a program needs, and a release gets only their files. Libraries (`.aar`) get only `Voice` and `Web` when they use them. `mosaic run` keeps all.
- `only_used.py` builds a program with a text and 13 with one service each, and looks for the names. `shell.yml` runs it by hand for `linux`, `apple` and `phones`; with `look=true` it only writes down what is there.
- No new features of `mosaic_rt`, so there are no new sets that have to compile.

## How it was tested

- *Shell* 52710176764 (`apple`, only looking) has passed. It is of a commit from before all changes.
- *Shell* 52713854073 (`linux`, only looking), of `6d064a20b`, before `Hook`: the packages are made, and the command compiles. One test of `mosaic_shell` failed, because it couldn't read the new Java files. It is repaired.
- *Shell* 52726236071 (`apple`), of `7c9526f80`: the tests on a Mac, iPhone and iPad have passed, and the look for names has failed because of messages and what a finger feels, see above.
- *Shell* 52741998209 (`apple`), of `8c0062b23`, has passed: no names in the program with a text, on macOS and iOS.
- *Shell* 52771263863 (`phones`), of `local/all-next` with this branch in it, has passed on Android 24, 35 and 36.
- *Shell* 52768812120 (`linux`), of `local/all-next` (`1c04ca9e6`), has failed at one name, `org.freedesktop.GeoClue2`. The code for the location is gone (the name of the portal is), but `org.freedesktop.GeoClue2.Manager` has 32 bytes, and such constants are most likely kept together. The test looks for `GeoClue2.Client` now, which is only there with the code.
- *Shell* 52788684980 (`linux`), of `9064f38a6`, has passed: no names in the program with a text, and each other one has its own.
- *Shell* 52803666415 (`linux`), of `618e001c1`, has passed with that flag. Two programs that were made on Linux with MinGW start on Windows: one with a text, and one that stores something, keeps a secret and gets an answer from a server (`made_elsewhere.py`). The job stays. It hasn't run without the flag.
- *Shell* 52719754137 (`phones`, Android 36), of `2acca0afa`, has passed. The program with a text has none of the names, neither in the classes nor in the manifest nor in the library, and each other one has its own. The emulator shows, clicks and withdraws notifications through the new way. The unit tests for packages of Android and for what a program uses have passed, too.

## Not confirmed

- The sizes after are from states with more in them than those before, so a part of the difference is something else. For Windows that is all of it.
- What `classes.dex` had before is the size of all classes, compiled in the same run. It isn't from a package of that time.
- A finished `classes.dex` (`Options::android_dex`) is packed as it is, with everything. `mosaic build` doesn't use one today. If a release of Mosaic brings one along some day, it needs one for each part.

## Questions

None.

## For others

- The entry for `mach_absolute_time` in `PrivacyInfo.xcprivacy` is on `local/after-windows`.
