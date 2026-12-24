# Packages
Status: ready
Updated: 2026-12-24 19:47 UTC
Paths: as on the board (`crates/mosaic_bundle`)

## Done

The library `mosaic_bundle`: `bundle(app, programs, kind, options, out)` makes `.app`, `.dmg`, `.exe`, `.msi`, `.deb`, AppImage, `.apk`, `.aab` and a project for the `.ipa`, and gives paths, sizes and the largest parts. Its [README](../../../crates/mosaic_bundle/README.md) says what each kind holds and needs, where the licenses are, which variables signing reads, and the sizes.

Written here, without tools of the systems: signatures and universal programs for macOS, the HFS+ volume and the disk image, resources of an `.exe`, the database, container and cabinet of an `.msi`, tar, ar, SquashFS, ZIP, Android's binary XML and resource table and their protobuf forms, both signatures of an `.apk` with RSA and certificates, all icons, and the project for Xcode. Needed from outside: the start of an AppImage, `classes.dex` or a JDK with Android's SDK, Java's tools only for a Java keystore, and Xcode for the last step to the `.ipa`.

New dependencies: `miniz_oxide` 0.8 (with `adler2`) and `getrandom` 0.3. Copied from others: only tables of the Unicode Character Database, with the license next to them.

## How it was tested

Computer at home (M1 Max, macOS 26.3.1, Rust 1.98.1), other things compiling at the same time. The programs are `mosaic_shell`'s example `hello`, built with Rust 1.101.0 for size, with an icon, a file, two kinds of files and two permissions.

| Kind | What was done | |
| --- | --- | --- |
| `.app` | `codesign --verify --deep --strict`, also for each processor; `plutil`; started with `open`, quit again; the Intel half started once too | works |
| `.dmg` | `hdiutil verify` and `attach`, `fsck_hfs` clean, same content as the `.app`, started from the mounted image | works |
| `.exe` | `pefile` reads version, icons, manifest and licenses, checksum right; runs in Wine 11.23 | works in Wine |
| `.msi` | In Wine: installed, program runs, menu entry, kinds of files and address are registered; a newer version replaces it, an older one is refused, removing leaves nothing. `msiexec /a` unpacks it | works in Wine |
| `.deb` | arm64, in Debian 12.15: `apt install`, `dpkg --verify`, runs under Xvfb, menu and MIME entries, removed again. `lintian` has one error, the missing changelog | works |
| AppImage | aarch64, in the same Debian: runs through FUSE, with `--appimage-extract-and-run`, and unpacks; `unsquashfs -s` reads it | works |
| `.apk` | `apksigner verify` from Android 6 on (v1 and v2), `aapt`, `zipalign`; Android 14 on arm64 in the emulator: installed, icon and name in the launcher, starts from there and from an address, installs over itself | works |
| `.aab` | `bundletool` 1.18.3 validates it; the `.apk` that it makes from it starts in the emulator | works |
| iOS | Builds for the simulator and, unsigned, for the device; `xcodebuild archive` unsigned; installed and started in a simulator with iOS 26.5, icon right | works up to signing |

Docker wasn't running, so Debian ran in a chroot on the emulator's Linux 6.1. All of that was in folders of its own and is gone again. Android keys: a PEM file, a Java keystore, a wrong and a missing password and a wrong name were tried with throwaway keys; no message had a password in it.

`cargo fmt --check`, `clippy -D warnings` (macOS, and for Linux and Windows) and the tests pass, the tests on macOS and in Wine. `cargo check` passes with Rust 1.90. The tests make every kind on whatever system they run, twice with the same bytes, and let `codesign` and `hdiutil`, `msiexec`, or `dpkg-deb` look at a package with the test itself as the program.

**Nobody has tried:** real Windows; an `.ipa`, a real iPhone or any app store; a real Android device or another version than 14; x86-64 packages for Linux beyond looking at their content (their `.apk` half too); Windows on Arm or 32 bits; Linux on 32 bits; the tests on Linux; a desktop on Linux, so the menu entry was only checked by tools; other distributions than Debian; whether macOS's Gatekeeper says the expected about a downloaded `.dmg`; whether 16 kB alignment satisfies a device with such pages, only a unit test looks at it.

**Not included:** signing with a Developer ID and notarizing, Authenticode, a changelog in the `.deb`, pages with questions in the `.msi`, a background picture in the `.dmg`, and `PrivacyInfo.xcprivacy`, which Apple's store wants for some functions of the system.

## Questions

1. `native.md` speaks of a small prebuilt `.dex`. The library takes one in `Options::android_dex`, and otherwise compiles `mosaic_shell`'s Java with `javac` and `d8`. Should a release of Mosaic carry the 38 kB? Then nobody needs Java or Android's SDK for an `.apk`. Meanwhile it is compiled.
2. The start of an AppImage is a binary of the AppImage project (940 kB, version 20251108). It is not downloaded silently: the error has the `curl` command. It contains libfuse (LGPL) and others, whose notices are not in the AppImage. Should Mosaic download it itself, with a checksum, and add those notices? Meanwhile it doesn't.
3. Should signing with a Developer ID and notarizing go into this library, by calling Apple's tools? Meanwhile it is left to whoever publishes.

## For others

- `docs/design/architecture.md`, table of crates: `mosaic_bundle` | Packages for every system | image. It also takes four Java files from `crates/mosaic_shell/android/java` with `include_str!`, so moving those breaks its build.
- `.github/workflows/ci.yml`: please add `-p mosaic_bundle` where tests run on Linux, Windows and macOS. The Windows run is the first with the real `msiexec`.
- `README.md`, licenses: the tables of Unicode are now also in `crates/mosaic_bundle/src`.
- `crates/mosaic_shell/examples/hello.rs`, line 25: it writes blue without looking at `target`'s pixel format, so on Android, which wants RGBA, the window is orange.
- Files that go with an app are assets on Android, not files. Whatever opens them there has to go through `AssetManager`.
- `docs/work/local/machine.md` names a virtual Android device with android-33. The folder of that system image is empty, so it can't start.
