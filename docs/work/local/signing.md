# Signing and publishing apps
Status: ready
Updated: 2026-12-24 21:02 UTC
Paths: as on the board (`crates/mosaic_bundle`)

## Done

Four of the five points. The fifth, what the review finds, isn't on the board yet.

- **macOS.** With `MOSAIC_MACOS_IDENTITY`, `codesign` signs the `.app` and the `.dmg` with the hardened runtime and Apple's time. With `MOSAIC_MACOS_NOTARY_PROFILE` too, `notarytool` sends the package to Apple and waits, and `stapler` attaches the answer. When Apple says no, the error has the reasons from Apple's log. The rights that the hardened runtime wants for the camera, the microphone and so on follow from `App::permissions`. `-` as the identity tries the hardened runtime without a certificate.
- **Windows.** With `MOSAIC_WINDOWS_CERTIFICATE`, a hash or a name in the user's store, `signtool` signs the `.exe`, and for an `.msi` first the program and then the installer. It is found in Windows' SDK by itself.
- **AppImage.** `curl` gets the beginning from the fixed address when it is missing. Four SHA-256 are in the source, and are compared on every use, also when somebody has put the file there. The notices are in every AppImage, as `copyright-appimage`: 14 kB more. The AppImage project's own list forgets mimalloc, which is linked in too, so it is added. For libfuse, the notices have the license, the address of its source, that of the change made to it, and how to put another build in front of a package.
- **Android.** `tools/dex.sh` makes `classes.dex` and only takes JDK 21, build tools 36.0.0 and platform 36. `Options::android_dex` takes the file.
- **Privacy manifest.** The project for iOS has `PrivacyInfo.xcprivacy` with one entry, file timestamps, reasons `C617.1` and `3B52.1`. It says nothing about what an app collects, because that isn't known here. An app's own file with that name replaces it. Apple wants the reasons on iOS and its relatives, not on macOS, so the `.app` has none.

Without the variables everything is as before. Before the library goes online it writes one line to the standard error output. When signing fails, no package is left. Passwords are nowhere: Apple's and Microsoft's tools have them in the keychain or the store. No new dependencies.

New in the interface: `Options` has `mac_identity`, `notary_profile`, `windows_certificate` and `windows_timestamp`, and there is `classes_dex()`, which the script uses. Running other programs moved from `android/dex.rs` to `tool.rs`.

## How it was tested

Computer at home (M1 Max, macOS 26.3.1, Rust 1.98.1), other things compiling at the same time.

| What | How | |
| --- | --- | --- |
| `cargo fmt -p mosaic_bundle --check`, `cargo clippy -p mosaic_bundle --all-targets --no-deps -- -D warnings` | macOS, clippy also for Linux and Windows | clean |
| `cargo test -p mosaic_bundle` | after taking in the shared branch: 28, 10 and 1 | pass |
| `cargo test -p mosaic_bundle -- --ignored` | downloads the beginning of an AppImage, then uses it again | passes |
| Signing for macOS | Apple's `codesign` with a self-signed certificate in a keychain of its own, which is deleted again: `.app`, `.dmg` and the `.app` in it pass `codesign --verify --deep --strict` and have the hardened runtime and Apple's time | works |
| `notarytool`, `stapler`, `ditto` | scripts that write down how they are called, also with the answer `Invalid`. Apple was never asked | only the calls |
| Signing for Windows | on the Mac, with osslsigncode 2.10 behind a script named `signtool` and the usual server for the time: it verifies `.exe` and `.msi` | works there |
| AppImage | another reader of SquashFS unpacks it, and the notices are complete. One that isn't the known file is refused, and so is nonsense from `curl` | works |
| `tools/dex.sh` | JDK 21.0.9 of Eclipse, twice, and 21.0.13 of Amazon: the same 37,544 bytes, SHA-256 `1db5889f3702b689f919b8272561233a0ecba82ae4a158bb1d43573f0cd344cf`. JDK 11, 23 and 24 and build tools 33 and 34 give others, which is why the versions are fixed | works |
| `.apk` and `.aab` | made in an environment without any other program | works |
| Privacy | The imports of `hello` for iOS, and of all of `mosaic_rt` with the shell, linked for iOS, next to Apple's list of today: only `stat`, `fstat`, `lstat` and `fstatat` are on it. Time comes from `CACurrentMediaTime` and `clock_gettime`, which aren't. `plutil` accepts the file, and Xcode puts it at the top of the app | works |
| The same tests in CI | Linux on x86-64 and arm64, and Windows, at `0aaa098`. On Windows the real `signtool` signs an `.exe` and an `.msi` with a certificate that is made for the test, without the time, and Windows finds the signatures whole | the crate's tests pass, the jobs don't, see below |

**Nobody has tried:** a real Developer ID, so neither Apple's notary service, nor its answers and log, nor `stapler`, nor what Gatekeeper says; a real certificate for Windows, SmartScreen, or one on a token or in a cloud; an app with a window under the hardened runtime (only the test program ran with it, without a window); Apple's store with the privacy manifest; running an AppImage since its notices are in it; `tools/dex.sh` on Linux, where `d8.jar` is the same file.

## Questions

1. `Contents::manifest` in `src/android/mod.rs` says `targetSdkVersion` 35. Since August 31, 2026, Google Play only takes new apps and updates with 36. With 36, Android 16 always lets the app paint behind the bars of the system and has another way of going back, so the shell has to be tried on Android 16 first, which isn't here. Who does it? Meanwhile it stays 35, and Google Play would refuse the `.aab`.
2. `http://timestamp.digicert.com` confirms the time for Windows unless the variable names another server. Is that one all right as the usual one? Without any, a signature ends with its certificate. Meanwhile it is used.
3. Certificates for Windows are mostly in a cloud or on a token by now. Tokens appear in the user's store and fit. Microsoft's cloud, Artifact Signing, needs two more arguments for `signtool` (`/dlib` and `/dmdf`). Should there be variables for them? Meanwhile there aren't.
4. For Jay: who has the certificates, a Developer ID (Apple's developer program) and one for Windows? The last test needs them, and only for publishing.

## For others

- CI is red for everyone, not because of this branch: `crates/mosaic_ir/tests/speed.rs` on the shared branch has one `}` too many at line 243, so nothing is tested at all. At `0aaa098`, from before that, `arithmetic` in `crates/mosaic_ir/tests/proofs.rs` fails at line 381, and `mosaic_ir` isn't formatted. After the last merge the tests of this crate have only run on the Mac.
- A release of Mosaic has to run `crates/mosaic_bundle/tools/dex.sh`, put the file next to the tool, and set `Options::android_dex` to it. On GitHub's machines, `JAVA_HOME` has to be a JDK 21.
- `docs/design/architecture.md`, table of crates: nothing changes, `mosaic_bundle` still depends only on `mosaic_image`.
- `README.md`, licenses: `crates/mosaic_bundle/src/linux/runtime-notices.txt` has the licenses of others' programs, among them the LGPL. Nothing of these programs is in the repository.
- Whoever adds a function of Apple's list to `mosaic_shell` or `mosaic_rt` (`mach_absolute_time`, `systemUptime`, `statfs`, `NSUserDefaults`, `activeInputModes`) has to add its reason to `privacy()` in `crates/mosaic_bundle/src/macos/ios.rs`.
