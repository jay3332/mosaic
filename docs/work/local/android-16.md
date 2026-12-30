# Apps for Android 16

Status: working
Updated: 2026-12-30 04:13 UTC
Paths: `crates/mosaic_bundle/src/android/mod.rs`, `crates/mosaic_shell/tests/phones/android.sh`, `.github/workflows/shell.yml`, `crates/mosaic_tools/src/doctor.rs`

## Done

- Packages name Android 16 (`targetSdkVersion` 36). Google Play has refused every other new app and every update since August 31, 2026.
- With 36 the system sends no key any more when somebody goes back. Then `MosaicActivity.handleBack` is the only way, and it had never run before, because with 35 the system refuses it.
- The phone tests have an emulator with Android 16. They read the number from the code that writes our packages, so they always try what programs ship with.
- `mosaic doctor` names the platform and the build tools of 36.

## How it was tested

Not run yet.

## Questions

None.

## For others

- Look again in August 2027: Google raises the number every year.
- Not tried: a real phone, and large screens, where Android 16 ignores the size and the direction that an app asks for.
- The example of an app that embeds Mosaic (`tests/examples/embedded/android`) stays at 35. Its Android plugin 8.7.3 is made for that.
