# What the review of the package builder found
Status: working
Updated: 2026-12-24 21:51 UTC
Paths: as on the board (`crates/mosaic_bundle`)

## Done

All findings about Apple, Windows and Android, checked one by one, each corrected in a commit of its own with its test. Not touched: `targetSdkVersion`, which the cloud does. Linux and the interface aren't in the findings yet.

**Serious**

- **Signatures.** A program that comes with somebody's signature is an error when the package can't get a new one. An ad-hoc one is replaced as before. The order (program, then package) was right since `signing`. Now a test unpacks the `.msi` and finds the signed program byte for byte, and on a Mac the real `codesign` checks the app inside of the mounted image.
- **Accents.** Runs of them are in the order of Unicode 3.2, as the finding says. macOS itself agrees: its own HFS+ stored 67,442 names, random ones and every sign with two accents, exactly as this code writes them. `fsck_hfs` calls the image with the Vietnamese names corrupt before and good now.
- **Resources of an `.exe`.** Own data, own icons and the rights in the manifest stay. An icon with a name or the number 0 is an error, because Windows would show it instead of the app's.
- **Versions in an `.msi`.** Read from the files, and `REINSTALLMODE` is `amus`. The loss was only a conclusion in the finding. It is real: Windows in CI wrote `Disallowing installation of component … since the same component with higher versioned keyfile exists`, and the library was gone after the update.
- **Two apps with one name.** Each installs into `Program Files\{id}`. Windows in CI showed the loss before, and none now.
- **`Licenses.txt` and other clashes** among the files of an app are errors on every system. As a second net, a ZIP file with a repeated name isn't finished.
- **Own kinds of files on Android** are offered by the name of the file, with the patterns of the finding.
- **The test key for Android** has the name of Android's own test keys, is in the folder for data, and the library says in one line whenever it is used.

**Found on the way:** an app with an accent in the name of a file didn't pass `codesign --verify` in its own `.dmg`, because the image writes the accent in another way than the list of signed files. Now both write it in the same way.

**Minor:** all done. The oldest system is at least macOS 11 and iOS 14. iOS gets identifiers for files of others (`FileType::identifier`, new, and a table that was compared with what macOS answers). A name with `#`, too many files in an `.msi` or `.apk`, the product code, data behind a signature, scripts among the files, Bluetooth, autofocus, alignment, backslashes in the `.aab`, two builds at once, a missing `HOME`, messages about keys and of Java, temporary folders.

**New:** `MOSAIC_WINDOWS_DLIB` and `MOSAIC_WINDOWS_METADATA` for certificates in a cloud, both or none. With or without `MOSAIC_WINDOWS_CERTIFICATE`.

**Decided otherwise than the finding, or left out**

- **`.exe` with files of the app:** of the three ways, the error. Leaving them out with only a line in the README is still silent for whoever doesn't read it, and files next to the `.exe` could replace others in the folder for results. The error names the `.msi`.
- **Start menu:** two apps with one name still share the entry there. A folder of its own for each app would be a click more for everybody, for a rare case. The README says it.
- **iOS, "nothing is imported" for `txt md`:** for `md`, `docx`, `epub` and `webp` the identifier is also imported. They don't belong to Apple, and I couldn't find out whether iOS 14 has all of them. What the system declares itself counts more, so it does no harm.
- **Owner and rights of the test key's file** aren't checked. The key now only comes from the user's own folder, or from one that the caller names.
- **Oldest system:** as the finding says itself, `.min()` would have been wrong.

## How it was tested

Mac (M1 Max, macOS 26.3.1, Rust 1.98.1), other things compiling at the same time.

| What | How | |
| --- | --- | --- |
| `cargo fmt -p mosaic_bundle --check`, clippy with `-D warnings` | macOS, clippy also for Linux and Windows | clean |
| `cargo test -p mosaic_bundle` | 47, 15 and 1. The untouched shared branch has 28, 10 and 1 | pass |
| `cargo test -p mosaic_bundle -- --ignored` | downloads the beginning of an AppImage | passes |
| Install, update twice (the second time with an older library), remove, with a second app of the same name | real Windows in CI, `windows_installs_updates_and_removes` | fails before in three points, passes now |
| `.dmg` | mounted, `codesign --verify --deep --strict` on the app in it, all files the same as in the `.app` | passes |
| `.apk` and `.aab` | `zipalign -c 4`, `apksigner verify`, `aapt`, and what bundletool 1.18.3 makes from the `.aab`: name, patterns, permissions and features | accepted, and the same in both |
| `Info.plist` | that of the `.app` is the same as before, that of iOS has identifiers, `plutil` accepts both | good |
| CI | Linux and Windows: running | |

**Nobody has tried:** a certificate in a cloud (only a script that writes down the call, compared with Microsoft's page); opening a file of an own kind on an Android phone, and `Open in` on an iPhone; Bluetooth on Android 6 to 11; how Explorer shows the icons of a program with several; whether Google Play refuses the test key; and still everything that needs a real Developer ID or a real certificate for Windows.

## Questions

None that stop anything. For Jay, as before: who has the certificates? And whoever has a phone can tap `my.list.todo` in the Files app, once with an app that has invented `todo`.

## For others

- `Options` has `windows_dlib` and `windows_metadata`, and `FileType` has `identifier`, empty for most. Whoever writes them out has to add these.
- `mosaic build` doesn't have to say that the test key is used, because the library does. An app with files needs `Kind::Msi` on Windows: `Kind::Exe` is an error then.
- `mosaic_shell`: nothing asks for the camera, the microphone, the place, photos, contacts, calendars or Bluetooth while an Android app runs, so declaring them isn't enough. The review says so too.
- CI is red without this branch too: `zz` in `crates/mosaic_paint/tests/zz_mem.rs` on macOS and Windows, `hlsl_and_cuda_compute_the_same` in `mosaic_shader` on Windows, the format of `mosaic_ir`, the jobs for the editors and the specification.
