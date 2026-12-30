# Where the device is, and why a program asks

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 05:15 UTC
Paths: `std/core/location.mos`, `crates/mosaic_base/src/asks.rs`, `crates/mosaic_check/src/apps/reasons.rs`, `crates/mosaic_tools/src/build/{native,library,uses}.rs`, `crates/mosaic_bundle/src/{android,macos}`, `crates/mosaic_abi/src/location.rs`, `crates/mosaic_scene/src/locator.rs`, `crates/mosaic_shell/src/{unix,windows,apple}/location.rs`, `crates/mosaic_shell/android/java/dev/mosaic/Position.java`, `crates/mosaic_interp/src/{platform,intrinsics}/location.rs`, `crates/mosaic_js/runtime/src/location.js`, `crates/mosaic_rt/src/services/location.rs`, chapters 7, 15, 19 and 20, `docs/design/asks-the-system.md`

## Done

**The reason.** An `app` says it once, as `location_reason`, `camera_reason` or `microphone_reason`, and it can be translated like its title. Nobody declares a permission: the compiler sees that a service is used, on the target that is built. A build for `ios`, `macos` or `android` without the reason is the error `app.reason`, whose fix writes the line. `mosaic run`, tests and pages need none. The table is `ASKS` in `mosaic_base/src/asks.rs`: a service that people are asked for is one entry there.

**`location`** in `std.location`: `now(precision)` once, `follow(precision, moved)` as long as it waits. A `Place` has `latitude`, `longitude`, `accuracy` and `at`. The errors are `.refused`, `.unsupported` and `.unavailable`. `TestLocation` of `std.test` has `move`, `fail` and `is_wanted`. `MOS_INTERFACE` is 55. Nothing is measured while no window of the program can be seen.

**Private.** A recording keeps only the time of an answer and plays 0°/0°. Tools show `•••` for the numbers, and `Place` prints itself as `Place(•••)`. The guide, the documentation of `Place` and the skill say what a program should do with it.

**Decided differently from the design**
- On Linux, the portal is only used in a sandbox. Outside of one it asks nobody, so a refusal of GeoClue could be got around with it.
- On Windows, `.exact` is `PositionAccuracy.High` and not a number of meters.
- On Windows, the question comes from the thread of the windows, and only the measuring from a thread of its own. The documentation of [`RequestAccessAsync`](https://learn.microsoft.com/uwp/api/windows.devices.geolocation.geolocator.requestaccessasync) wants the app at the front, and says: "You must call this method on the UI thread, otherwise an exception will occur." It makes no exception for programs without a package. [Chromium](https://chromium.googlesource.com/chromium/src/+/refs/heads/main/services/device/public/cpp/geolocation/system_geolocation_source_win.cc) has a helper on another thread for the permission, but doesn't call it from there. The [plugin of Flutter](https://github.com/Baseflow/flutter-geolocator/blob/main/geolocator_windows/windows/geolocator_plugin.cpp) calls it right in the handler of a message. [Firefox](https://github.com/mozilla-firefox/firefox/blob/main/dom/geolocation/GeolocationSystemWin.cpp) doesn't call it, and has the system ask with a scan of the Wi-Fi.
- A program inside of another one (`--lib`) gets `.unsupported`, and needs no permission and no reason.
- Browsers and systems can be silent about a device that lies still. So the last place counts for a new call as long as something else follows the device.
- No distances: on a sphere they are wrong by up to 0.5 %, and the exact way takes about a hundred lines.

## How it was tested

Nothing of this has been compiled yet, neither before nor after the other services were taken in from `local/services`. With the command of 30 December and a copy of the library, whose two calls to the system were replaced, the five tests in `tests/library/location.mos` and the program of the guide pass.

## Not confirmed

- No real device has been asked: no phone, no Mac, no Windows (neither what happens if the program isn't at the front), no GeoClue and no browser with a person in front of it.
- GNOME should refuse a program without an installed desktop file that is named like its `id`, so also `mosaic run`. That is from the source of GeoClue and GNOME, and wasn't tried.

## Questions

None.

## For others

- `Position.java` is in the classes of every program for Android, as `Notes.java` is, also if the program doesn't use it.
- `microphone` and `camera` need no more in the compiler than a service whose intrinsic functions begin with that name.
