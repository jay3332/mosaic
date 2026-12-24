# What the review of the package builder found
Status: ready
Updated: 2026-12-24 22:53 UTC
Paths: as on the board (`crates/mosaic_bundle`), and small changes in `mosaic_image` and `mosaic_base`, see *For others*

## Done

All four parts of the findings: Apple and Windows, Android, Linux, and what an app gives. Each was checked first. Each serious one is a commit of its own with its test, and nearly all minor ones too. Not touched: `targetSdkVersion`, which the cloud does.

**Serious, Apple and Windows**

- A program with somebody's signature is an error when it can't get a new one. An ad-hoc one is replaced as before.
- Accents are in the order of Unicode 3.2. macOS agrees: its own HFS+ stored 67,442 names exactly as this code writes them. `fsck_hfs` calls the image with Vietnamese names corrupt before, and good now.
- An `.exe` keeps its own data, icons and rights.
- Libraries survive an update with an `.msi`. The loss was only a conclusion in the finding. It is real: Windows in CI wrote `Disallowing installation of component … since the same component with higher versioned keyfile exists`, and the library was gone.
- Two apps with one name don't share a folder. Names of files that clash are errors.

**Serious, Android and Linux**

- An app is offered for files of its own kinds, by their names. The test key has the name of Android's own test keys, and every use of it is said in one line.
- A package for Debian has the name of the identifier. Only programs for the terminal get a command in `/usr/bin`.
- Every library that isn't known needs an entry: `libpng16.so.16=libpng16-16t64 | libpng16-16`. The package says which version of the library for C++ it needs. GCC's own list confirms the table of the finding.
- All programs and libraries among the files count too. An AppImage has no field for what it needs, so `Package::glibc` and `Package::libraries` say it.
- Scripts and programs among the files can be started.

**Serious, what an app gives**

- The project for iOS keeps everything that wasn't made here, and stops when a file was changed. `.mosaic-bundle` in it is the list. An `.app` is only replaced by the same app.
- Packages get their name when they are complete. A full disk or a stopped run leaves the old one.
- Names of devices such as `con` and `aux` are refused, for files, commands and apps.
- The `.msi` leaves `mailto`, `https` and others with the program that has them. Windows offers the app in its settings.
- An icon with text, pictures or nothing in it is an error.

**Found on the way**

- An app with an accent in the name of a file didn't pass `codesign --verify` in its own `.dmg`.
- `ß.txt` and `ss.txt` are one file on a Mac, so one of them was lost.

**New**

- `MOSAIC_WINDOWS_DLIB` and `MOSAIC_WINDOWS_METADATA` for certificates in a cloud, both or none, with or without `MOSAIC_WINDOWS_CERTIFICATE`.
- `App::check(kinds)` is public and names all mistakes at once, one for each part of the description.
- `Package::warnings`: an icon with few pixels, or with filters, patterns or markers.

**Decided otherwise than the finding**

- **`.exe` with files:** an error that names the `.msi`, not a folder with both.
- **Start menu:** two apps with one name still share the entry there. A folder for each app would be a click more for everybody. The README says it.
- **iOS and `md`:** the identifiers of `md`, `docx`, `epub` and `webp` are also imported, because I couldn't find out whether iOS 14 knows them. What the system says itself counts more.
- **Project for iOS:** a change in any file that was made stops it, not only in three.
- **Lengths:** 246 bytes for a part (what `dpkg` can install, as the part about Linux says, and not 255), 750 for a path.
- **musl:** an error for Debian. For an AppImage it is only named, because Alpine can start it.
- **Schemes:** the list of those that many programs open is longer than in the finding, for example `webcal`, `sip` and `magnet`.
- **Owner of the test key's file:** not checked. The key only comes from the user's own folder now.
- **Progress:** left out, as the finding suggests.
- **Oldest system, start of an AppImage:** nothing was wrong any more, as the findings say. I checked that the four known files are as long as their headers say.

## How it was tested

Mac (M1 Max, macOS 26.3.1, Rust 1.98.1), and Windows and Ubuntu in CI.

| What | How | |
| --- | --- | --- |
| `cargo fmt --check`, clippy with `-D warnings` | clippy also for Linux and Windows | clean |
| `cargo test -p mosaic_bundle` | 70, 18 and 1. Before this branch it was 28, 10 and 1 | pass |
| `cargo test -p mosaic_bundle -- --ignored` | downloads the beginning of an AppImage | passes |
| `.msi` on real Windows, in CI | installed, updated twice, removed, next to an app of the same name. `mailto` in the registry is the same before, during and after | failed before, passes now |
| `.deb` on real Ubuntu, in CI | installed by `apt`, started, removed, with 9,000 files in one folder, long names and a library of its own. `/usr/bin/time` stays | passes |
| AppImage on real Ubuntu, in CI | started, and unpacked with the same 9,000 files | passes |
| `.dmg` | mounted. `codesign --verify --deep --strict` on the app in it, all files as in the `.app` | passes |
| `.apk`, `.aab` | `zipalign`, `apksigner`, `aapt`, and what bundletool makes from the `.aab` | accepted, and the same in both |
| Damaged programs | 4,600 changed headers of four programs in each run of the tests | no panic, all end |
| The same with 40,000 for each kind, once | `.app`, `.exe` and `.deb` got through. I stopped the run in the part for `.apk`, which was slow, so the test as a whole never ended | no panic until then |
| CI, run `51680309513` | on Ubuntu and Windows all tests of the repository pass, with 70 + 19 of this crate on Windows | *Format and lint* and *Runtime library* fail |
| The untouched shared branch, run `51679449935` | the same two jobs, for the same reasons: a lint in `mosaic_paint/src/png.rs`, and the same 20 tests of `mosaic_rt` | fail there too |

**Nobody has tried:** a certificate in a cloud (only a script that writes down the call, compared with Microsoft's page). Opening a file of an own kind on an Android phone, and *Open in* on an iPhone. Bluetooth on Android 6 to 11. How Explorer shows a program with several icons. Whether Windows lists the app for `mailto` in its settings. A full disk: only a write that fails in the middle. Everything that needs a real Developer ID or certificate for Windows.

The lint job of CI stops at `mosaic_paint`, so it doesn't reach this crate. That it is clean for all three systems is from the Mac.

**Not covered:** versions of other libraries than those of glibc, C++ and GCC. A program that needs a function that is new in OpenSSL 3.2 gets `libssl3` without a version.

## Questions

None that stop anything. For the user, as before: who has the certificates? And whoever has a phone can tap `my.list.todo` in its list of files, with an app that has invented `todo`.

## For others

- **`mosaic_image`** (`200941f`): `left_out` names what of an SVG isn't drawn.
- **`mosaic_base`**: the shared branch moved `decompose` there while I corrected it. In the merge, the order of accents and its table went along. `mosaic_package` sorts accents itself, which does no harm.
- **`mosaic_package`**: `names_that_are_the_same_elsewhere` fails on a Mac, on the shared branch too: `ß` and `ss` are one name there. That is a mistake in the rule and not only in the test, because such a version can't be put on the disk of a Mac.
- **`mosaic build`**: `Options` has `windows_dlib` and `windows_metadata`, `FileType` has `identifier`, `Package` has `glibc`, `libraries` and `warnings`. Call `App::check` before compiling, and print the last three. An app with files needs `Kind::Msi` on Windows.
- **`mosaic_shell`**: nothing asks for the camera, the microphone, the place, photos, contacts, calendars or Bluetooth while an Android app runs, so declaring them isn't enough. The review says so too.
