# Apps for Android 16

Status: ready, and tested since with all others: [all-next.md](all-next.md)
Updated: 2026-12-30 05:08 UTC
Paths: `crates/mosaic_bundle/src/android/mod.rs`, `crates/mosaic_shell/tests/phones/`, `crates/mosaic_shell/tests/notifications.rs`, `.github/workflows/shell.yml`, `crates/mosaic_tools/src/doctor.rs`

## Done

- Packages name Android 16 (`targetSdkVersion` 36). Google Play has refused every other new app and every update since August 31, 2026.
- With 36 the system sends no key any more when somebody goes back. Then `MosaicActivity.handleBack` is the only way, and it had never run before, because with 35 the system refuses it.
- The phone tests have an emulator with Android 16. They read the number from the code that writes our packages, so they always try what programs ship with.
- On Android 16, the test `exploring` failed because the test `mouse` before it never let its pointer leave. By its source, the system ignored that until Android 15 and refuses it now: "pointers already hovering". A finger that explores is no different there, so `exploring` stays as it was, and `mouse` ends with `ACTION_HOVER_EXIT`.
- `nothing_is_planned_on_linux` looked for "no message bus" while its bus still ran, and the program found that in the folder of the session. `Refused` is right without a bus: nobody can show a message there, not even while the program runs. So the test ends its bus first.
- `mosaic doctor` names the platform and the build tools of 36.

## How it was tested

Run 52681922669 of `shell.yml`, before the last two repairs: on Android 16 everything passed except `exploring`, and on Linux everything except `nothing_is_planned_on_linux`. The two repairs come from the logs and the source of Android, and have not been run.

## Questions

None.

## For others

- Look again in August 2027: Google raises the number every year.
- Not tried: a real phone, and large screens, where Android 16 ignores the size and the direction that an app asks for.
- The example of an app that embeds Mosaic (`tests/examples/embedded/android`) stays at 35. Its Android plugin 8.7.3 is made for that.
