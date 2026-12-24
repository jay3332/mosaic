# What the review of the package builder found

One reader searched, another tried to show that the first is wrong. What stands here is what the second one says after trying it. *Serious* means that somebody gets a broken package or loses something without a message. The readers saw the crate as it was before `local/signing`, which has corrected a part of the first one.

## Apple and Windows

### A .dmg or .msi can't hold a program with a real signature: both kinds always sign again ad hoc, or strip the signature

Serious. crates/mosaic_bundle/src/macos/mod.rs:37 and src/macos/sign.rs:103; src/windows/msi.rs:26 and src/windows/pe.rs:206

Seen for Windows: hello.exe from Kind::Exe was signed with osslsigncode and verified (`Succeeded`), then packed with Kind::Msi. After msiextract, `osslsigncode verify` says `Unable to extract existing signature / Failed`.

macOS, from the code: `dmg()` always calls `contents()`, which always calls `sign::program`. That cuts off any signature and writes flags = 2 (ad hoc). No option takes a finished .app. Apple's notarization needs a Developer ID signature, the hardened runtime and a secure timestamp on all code in the image. So a .dmg from Kind::Dmg can't be notarized.

Limits:
- On macOS there is a way around it: Kind::MacApp, `codesign`, then `hdiutil create`. With Kind::Msi there is none.
- The Windows half weighs less. A signed .msi satisfies SmartScreen at download. Only the installed program stays unsigned, which matters for company policies, Smart App Control and virus scanners.
- `docs/work/board.md`, task `signing`, already plans codesign, notarytool and signtool. What the finding adds is the order: the signature has to go in before the volume or cabinet is built. Signing the results can't work.

**Correction.** Put the step inside the pipeline, not after it:
- `.msi`: after `finished()` and before `installer()`, so that FileSize, the cabinet and the hash for ProductCode are those of the signed file.
- `.dmg`: write `contents()` to a temporary folder, sign there, and read the folder back into the `Tree`. Keep symbolic links and execute bits, and do not call `sign::program` again.
- Order on macOS: sign the .app, make the .dmg, notarize it, staple it.
- When a program comes in with a signature that isn't ad hoc and no signing is set, return an error instead of dropping it. Ad hoc ones (flag 2) must still be accepted, because Apple's linker and lld write one into every arm64 program.
- README: today's .dmg can't be notarized. The promise of identical bytes ends with a signature that has a timestamp.

Tests:
1. Use a stand-in for signing that appends known bytes. The program from the unpacked .msi and from the volume has to be byte-identical to the signed one.
2. With osslsigncode and a test certificate, `verify` succeeds on the file from msiextract.
3. On a Mac, `codesign --verify --deep --strict` on the app in the mounted image shows the identity, not `adhoc`.

### Names with two accents in another than the canonical order make a corrupt disk image

Serious. crates/mosaic_bundle/src/decompose.rs:14 (push), used by src/macos/hfs.rs:56

Seen, both cases:
- App name `Tiếng Vi` + U+00EA U+0323 + `t`: fsck.hfsplus says `Illegal name` twice, then `was found corrupt and needs to be repaired`.
- A file with that name: once. With U+1EC7 the volume is OK.

Proved from Apple's source. I compiled xnu's bsd/vfs/vfs_utfconv.c; `utf8_decodestr` with UTF_DECOMPOSED gives `0065 0323 0302` for both spellings. `buildkey` in hfs_catalog.c uses exactly that function. The crate stores `0065 0302 0323`, so the kernel looks for a key that isn't there.

The comparison of the tables is right too: 34 differences, all Hebrew, U+FB1D to U+FB4E.

The proposed correction is wrong in one point. `unicodedata.combining` of today's Python has classes for about 400 newer signs that Apple's table doesn't sort. Example: U+0358, used in Taiwanese. Apple's code leaves `o 0358 0301` as it is, but the new classes would turn it into `o 0301 0358`. A program that opens the file by its own spelling would then not find it. Today that name works, so the correction as written would break it.

**Correction.** Sort every run of signs with class > 0, stably, by the classes of Unicode 3.2. In `tools/decompose.py` that is `unicodedata.ucd_3_2_0.combining(chr(c))`, not `unicodedata.combining`. I compared it with Apple's table (a sign that `unicode_combinable` doesn't know counts as class 0) for all signs from U+00C0 to U+FFFF, without Hangul and surrogates: no difference.

Add the range (0xFB1D, 0xFB50) to `ranges`. The filter on `<` already leaves out the compatibility forms there.

I tried the sorting in a copy: the volume with the Vietnamese app name, the Vietnamese file and `o 0358 0301` is clean in fsck.hfsplus.

Tests:
- "\u{ea}\u{323}" gives "e\u{323}\u{302}", the same as "\u{1ec7}".
- "o\u{358}\u{301}" stays as it is. This one catches the wrong table.
- After the new range: "\u{fb2c}" gives "\u{5e9}\u{5bc}\u{5c1}".
- Where fsck.hfsplus is installed, a volume with such a name is clean.

### Paths in `files` that clash give a corrupt disk image, a broken installer or lost files, with no error

Minor. crates/mosaic_bundle/src/app.rs:341 (check); effects at src/macos/hfs.rs:88, src/macos/mod.rs:81-85, src/windows/msi.rs:40

Seen:
1. `data` and `data/x.txt`: Kind::Dmg says OK, and fsck says `Missing thread record`, `Invalid directory item count`, corrupt. Kind::Msi says OK, and MsiInstallProduct in Wine gives 1603. Kind::MacApp fails with `Is a directory`.
2. `é.txt` in both spellings: corrupt volume.
3. Own `Licenses.txt` plus a license: on macOS the app's file is replaced. The .msi has F1 and F2 with the same path, and C1 and C2 with the same GUID. In Wine only one of the two files is left.
4. `Data/x.txt` and `data/y.txt`: accepted, and the volume itself is clean. The damage after copying to a normal Mac disk is a conclusion, not seen.
5. iOS: `Files/hello` and `Files/Info.plist` are written, and the script copies `Files/` after the program, by the code.

Also seen: `ä.txt` and `Ä.txt` pass the check, because it only folds ASCII. The .msi then has two components with one GUID.

By the code, a file `AppIcon.icns` replaces the app's icon on macOS.

Minor, because each case needs a list that contradicts itself, which a folder on a disk hardly gives. `Licenses.txt` is the likely one.

**Correction.** In `App::check`, compare a key for each path: `decompose(name).to_lowercase()`. Refuse:
- two files with the same key (this replaces `eq_ignore_ascii_case`);
- a file whose key is the beginning of another file's key followed by `/`;
- two folders with the same key but another spelling, at every level;
- as the first part of the path, whether it is a file or a folder, what a package itself has there: `Licenses.txt`, `AppIcon.icns`, `{command}`, `{command}.exe`, `Info.plist`, `PkgInfo`, `Assets.car`, `_CodeSignature`, and for iOS `embedded.mobileprovision`.

The last rule counts only for the first part: `data/Info.plist` is fine.

The check for `{command}.exe` in msi.rs can then go.

Tests: one case for each rule that has to give `Error::Invalid` for `files`, `ä.txt` with `Ä.txt` among them. Also a list that has to pass: `a/x`, `a/y`, `ab`, `data/Info.plist`.

### An .exe loses all of its own RCDATA and icons, not only those that are replaced

Serious. crates/mosaic_bundle/src/windows/pe.rs:241

Seen. Before: RCDATA MYDATA, icon group 5, manifest with requireAdministrator. After packing with a license and an icon: RCDATA has only LICENSES, the only icon group is 1, the manifest says asInvoker. In Wine the program prints `found` twice before, `MISSING` twice after. Without a license MYDATA stays, so it depends on the license.

Two of the proposed corrections would do new harm:
- **Keep a manifest that is there.** GCC's MinGW specs link `default-manifest.o` into every program when it is installed (`%:if-exists(default-manifest.o%s)`, seen with -dumpspecs). Programs from such a toolchain would keep that plain manifest. They would lose what this crate adds: sharp displays, UTF-8 and the modern controls.
- **Keep all other icon groups.** Groups with a text as name come before numbers in the resource table. With a group `MAINICON` and a group 1, ExtractIconEx(…, 0) in Wine gives MAINICON. So the app's icon, and `[#F0],0` in the registry, would show the wrong picture.

**Correction.** - RCDATA: `all.0.entry(kind).or_default().extend(names)`. I tried it: MYDATA, group 5 and LICENSES are all found.
- VERSION: keep replacing the whole kind.
- Manifest: keep replacing it, but take `level` and `uiAccess` of `requestedExecutionLevel` from the program's own manifest. The simpler way is an error when it asks for more than asInvoker.
- Icons: keep the program's own groups with numbers above 1, replace group 1, and give the new pictures numbers that no old ICON has. When there is a group with a text as name or number 0, return an error or drop that group, because it would come before the app's icon.
- README: say what is replaced.

Tests:
1. A program with MYDATA, group 5 (its picture has number 1) and a license keeps MYDATA and group 5, and group 5 still points to its old picture.
2. The first icon group in the table is the app's.
3. requireAdministrator stays, or gives the error.
4. A program with a plain asInvoker manifest gets PerMonitorV2 and UTF-8.

### The .msi declares files that have a version as files without one, so a DLL can vanish on an update

Serious. crates/mosaic_bundle/src/windows/msi.rs:475

The declaration was seen: a lib.dll with FILEVERSION 3,0,0,0 is in the File table with Version and Language empty.

Microsoft's File table page: `This field is blank for non-versioned files. The file version entered into this field must be identical to the version of the file included with the installation package.` So the table is wrong by the documentation.

The loss of the DLL is a conclusion that nobody has seen here:
- By the File Versioning Rules, a file with a version wins over one without.
- Costing (800 to 1000) runs before RemoveExistingProducts (1450).
- Microsoft's Aaron Stebner describes the same mechanism for a lower version.

In Wine 9 the DLL survives 1.0.0 to 2.0.0, so Wine can neither prove nor refute it.

**Correction.** For every PE among the files, read VS_FIXEDFILEINFO (dwFileVersionMS and dwFileVersionLS) from its VERSION resource. Write `a.b.c.d` into Version, and the language from VarFileInfo\Translation as a decimal number into Language, 0 if there is none. Files without such a resource stay empty.

This alone doesn't cover Stebner's own case, a DLL that goes back to a lower version. All files are in the app's own folder, so the property `REINSTALLMODE` = `amus` in the Property table covers that too. Microsoft documents that it also counts for a first installation. Leave it out only on purpose.

Tests:
1. The File table (msiinfo export) has 3.0.0.0 and 1033 for a DLL with that resource. A DLL without one and a text file stay empty.
2. On real Windows, 1.0 to 2.0 with the same DLL, and once with an older DLL. The file is there afterwards, and `/l*v` has no `Disallowing installation of component`. Try the old package first, to learn whether the loss really happens.

### Two apps with the same name install into the same folder, and removing one deletes the other

Serious. crates/mosaic_bundle/src/windows/msi.rs:451

Seen in Wine with `Notes`, org.a.notes and org.b.notes. After both installations there is one folder, one notes.exe and one shortcut. After `msiexec /x` of the first, folder and shortcut are gone, while the second is still installed.

Microsoft says the same in "What happens if the component rules are broken?": two components with the same resource in the same folder means `the removal of either component removes the common resource, which damages the remaining component`.

Rare for one person. But it is silent, and changing the folder later means new component GUIDs. So it should be decided before the first release.

The proposed folder of the publisher works, but brings a new fault. I tried it in Wine: after removing the app, the empty folder `Program Files\Aa` stays. A row in the RemoveFile table for it didn't help there. packaging.md names `removing leaves nothing` as tested. I don't know what real Windows does with that folder. The shortcut, which I left where it was, still disappeared for both apps.

**Correction.** Better one folder that is unique by itself, for example `Program Files\{id}`:
- the id is checked already and is unique by its form;
- it also works without a publisher, and doesn't change when the publisher's name does;
- the structure of folders stays as it is, so removing leaves nothing.

If it has to be the publisher: clean the name as `file_name()` does (`Example Inc.` ends with a dot), use the id when it is empty, and check on real Windows that the empty folder goes.

The component GUID has to include the folder of installation, because Microsoft wants a new code when the place of a file changes. Now it has only the id, the template and the path below the folder.

Shortcut: the same name in the same place still clashes. Either put it into a folder of its own and check that removing leaves nothing, or write into the README that the second one replaces the first.

Test: install two packages with the same name and different ids, remove the first. The second's program and files are still there, and it starts. Remove the second, and nothing is left.

### The oldest system is the highest of all programs, so older Intel Macs and iPhones are shut out (not so, see below)

Minor. crates/mosaic_bundle/src/macos/mod.rs:56 and src/macos/ios.rs:29

The numbers are right: 10.12 with 11.0 gives 11.0, and iOS 15.0 with 16.0 gives 16.0. The harm isn't there for apps made with Mosaic, and the correction would cause some.

`crates/mosaic_shell/README.md` says **macOS 11 and later** and **iOS 14 and later**.
- macOS: Rust's defaults, 10.12 and 11.0, give 11.0, exactly what the shell needs. With `.min()` the package would say 10.12 and offer itself on systems that the shell doesn't support.
- iOS: Rust's defaults, 10.0 for devices and 14.0 for simulators, give 14.0, again what the shell needs. Taking only the device program gives 10.0. By the code, `ios/dialog.rs` links UniformTypeIdentifiers, which exists from iOS 14 on, so the app would not start on iOS 10 to 13.
- `.min()` is also wrong for other programs. An Intel half for 12.0 with an Apple half for 11.0 would give 11.0 and let Intel Macs with 11 start a program made for 12.

What is left is a device program with a lower target than the simulator's, both above 14. That takes different settings for the two builds.

**Correction.** Don't use `.min()`. The fault is the other way round, seen: one Intel program alone gives LSMinimumSystemVersion 10.12, and one iPhone program alone gives IPHONEOS_DEPLOYMENT_TARGET 10.0. Both are below what the shell supports.

Use at least 11.0 on macOS and 14.0 on iOS: `oldest.max(Some((11, 0)))` and `.max(Some((14, 0)))`. Put the numbers next to a comment that names the shell's README.

If wanted, for iOS take the maximum over the device programs, and the simulator's only when there is no device program, with the same lower limit.

Tests: Intel 10.12 alone gives 11.0; Intel 10.12 with Apple 11.0 gives 11.0; Intel 12.0 with Apple 11.0 gives 12.0; device 10.0 alone gives 14.0; device 15.0 with simulator 16.0 gives 15.0.

### On iOS, kinds of files that the app didn't invent are declared with keys that only macOS reads

Minor. crates/mosaic_bundle/src/macos/mod.rs:138

Seen: the Info.plist of the iOS project has CFBundleTypeExtensions and CFBundleTypeMIMETypes for `txt md`, and no LSItemContentTypes.

Apple's Core Foundation Keys reference gives `macOS` as the platform of the first two, both `Deprecated in OS X v10.5`, and `iOS, macOS` for LSItemContentTypes. Not seen on a device.

The correction isn't complete. An identifier of our own as an imported type only helps when nobody else has declared the ending. If iOS or another app knows the ending under another identifier, the file has that one, and ours doesn't match.

**Correction.** Only for iOS, because on macOS LSItemContentTypes takes precedence over the endings that work there today. Write LSItemContentTypes for every kind that isn't the app's own, in this order:
1. A new optional field of `FileType` with the identifier, for formats that somebody else has invented.
2. A small table for common endings and MIME types: txt public.plain-text, pdf com.adobe.pdf, png public.png, jpg public.jpeg, json public.json, html public.html, csv public.comma-separated-values-text, zip public.zip-archive, md net.daringfireball.markdown.
3. Otherwise `{id}.{extension}`, declared under UTImportedTypeDeclarations, not under exported, with ending and MIME type.

Look at every ending: one kind can need several identifiers, as `txt` and `md` do.

Tests: for `txt md`, both identifiers are in LSItemContentTypes and nothing is imported; an unknown ending gives the import; the plist for macOS stays as it was. Then on an iPhone or simulator, `Share` or `Open in` on a .txt file offers the app.

### A name of a file type that begins with # is written to the registry as a number

Minor. crates/mosaic_bundle/src/windows/msi.rs:518

Seen in Wine: `#1 list` becomes REG_DWORD 0x1, `#%PATH% x` becomes REG_EXPAND_SZ `PATH% x`, and `#x0102` becomes REG_BINARY 0102.

Microsoft's Registry table page describes the prefixes `#`, `#x` and `#%`, and says: `If the value begins with two or more consecutive number signs (#), the first # is ignored and value is interpreted and stored as a string.`

`kind.name` is the only text from outside that can stand at the beginning of a value. The others begin with `URL:`, `[#F0]`, a quotation mark, the id or a MIME type.

**Correction.** As proposed, after `formatted()`: when the text begins with `#`, put one more `#` in front. I tried it in a copy: `#1 list` and `#%PATH% [x` arrive as REG_SZ with exactly these texts.

Put it into the closure `set`, but only for texts from outside. `[#F0],0` begins with `[` and isn't affected.

Test: in the Registry table (msiinfo export), the name `#1 list` stands as `##1 list`, and a name with `#` in the middle is unchanged. In Wine, `reg query` gives REG_SZ `#1 list`.

### An .msi with about 16,400 files or more panics instead of giving an error

Minor. crates/mosaic_bundle/src/windows/msi.rs:201

Seen: 16,500 files of one byte give `panicked at crates/mosaic_bundle/src/windows/msi.rs:201:20: attempt to add with overflow`. 16,200 files work, 2.2 MB in 3 s. A program with so many files is unusual, and no wrong package comes out.

**Correction.** `Texts::number` returns `Option<u16>`, with `u16::try_from(self.all.len() + 1).ok()?`. Pass it up through `store` and `database` to `installer`, which returns `Option` already, so the error `files … are too large for an installer` appears. Better a text that speaks of too many files.

References of 3 bytes would only move the limit to 32,767 files, where `i16::try_from(files.len())` already gives the error. So the error is enough.

Test: 65,535 different texts get numbers, the next one gives `None`, in a unit test of `Texts` without any files. It has to pass with `--release` too, where the addition would wrap around.

### The product code depends on the folder in which the app was built

Minor. crates/mosaic_bundle/src/windows/msi.rs:437

Seen: the same file and name, read from d/one and from d2/one, give the ProductCodes {CCA897CC-…} and {356BDB07-…} and different SHA-256 of the installers. The cause is `format!("{rest:?}")`, which prints `File::path`. The README promises: `The same input gives the same package, byte for byte`.

**Correction.** As proposed: `files: Vec::new()` in `rest`, next to `icon: None`. I tried it: both installers then have the same SHA-256. Names and contents are in the hash through `files`.

Test: write the same content into two folders and make the .msi from each. The bytes are the same. With another content or another name in the package, the ProductCode differs.

### Kind::Exe leaves out the app's `files` without a word

Minor. crates/mosaic_bundle/src/windows/mod.rs:15

Seen: with `data/a.txt` and Kind::Exe only hello.exe is in the result folder, and there is no message. The README says without exception: `Files that go with the program are next to it on Windows and Linux`.

Returning an error isn't free: `tests/packages.rs` and `examples/pack.rs` go through `Kind::ALL` with an app that has a file, so both would fail.

**Correction.** The smallest one: say it in the README's table and in the comment of `Kind::Exe`: this kind is only the program, files are in the .msi.

If the files should come along, write them into the result folder next to the .exe and add them to `parts`. `Package::size` has to count them, because the test compares it. With several processors they are written once.

If it should be an error, name Kind::Msi in it, and give the test and the example an app without files for this kind.

Test: with a file and Kind::Exe either the file is there with its content, or `Error::Invalid` for `files` comes. Never a success without it.

### Data behind the signature of a Mac program is thrown away silently

Minor. crates/mosaic_bundle/src/macos/sign.rs:103

Seen: a signed arm64 program with bytes appended is packed with success, and the bytes are gone. With an Intel program without a signature they stay and are signed. pe.rs has an error for the same case (`has a signature that isn't at its end`).

It hits more programs than it seems, because linkers sign every arm64 program for macOS ad hoc. Seen with lld.

**Correction.** In the branch `Some(at)` of `sign::program`: when `dataoff + datasize` isn't the length of the file, return an error. A valid file ends exactly there. In lld's output, 16,512 + 288 = 16,800, the size of the file.

`program()` returns `Option`, and `contents()` makes of every `None` the text about `-headerpad`, which would be wrong here. So return `Result<_, &'static str>` as `pe::with_resources` does, with its own text: `has data behind its signature`. ios.rs copies programs without signing and isn't affected.

Test: a signed program with 100 bytes appended gives this error for Kind::MacApp and Kind::Dmg. Without them it is packed. Packing the result once more works.

### Helper programs among `files` lose the right to be run

Minor. crates/mosaic_bundle/src/tree.rs:70

Seen: a script with mode 0755 is `-rw-r--r--` in Contents/Resources. By the code it is the same in the .dmg (0100644), and in the .deb and the AppImage, whose files also go through `Tree::file`.

Taking the execute bit from the disk contradicts the README. Windows has no such bit, so the same input would give another package there.

**Correction.** Don't read the bit from the disk. Either:
- add a field `is_program: bool` to `File`. It has no `Default`, so the test in app.rs, `tests/packages.rs` and `examples/pack.rs` need the field; or
- decide by the content: `#!`, ELF, or the magic numbers of Mach-O. That gives the same result on every system and needs no change of the interface.

Then call `Tree::program` instead of `Tree::file` in macos/mod.rs and linux/mod.rs.

README: a helper program for macOS needs a signature of its own before the app can be notarized. On iOS and Android files can't be run.

Tests: a helper and a text file in Kind::MacApp have 0755 and 0644. The same modes are in the catalog of the .dmg and in the listing of `dpkg-deb -c`. The packages are the same whatever mode the source file has.

## Android, and names and keys of apps

### targetSdkVersion is 35, but Google Play has demanded 36 since 31 August 2026

Blocks. crates/mosaic_bundle/src/android/mod.rs:23

Seen: aapt prints targetSdkVersion:'35' for a package made here. Google's page says, word for word: "Starting August 31 2026: New apps and app updates must target Android 16 (API level 36) or higher to be submitted to Google Play". Lower limits exist only for Wear OS, Automotive, TV and XR. The extension ended on 1 November 2026, and private apps inside one organization are exempt. It blocks Play only: an .apk on a web site isn't affected.

**Correction.** `const NEWEST: u32 = 36;`. Built: the .apk verifies, and both it and the APK that bundletool makes from the .aab show 36.

What changes in the shell, from AOSP's WindowOnBackInvokedDispatcher: with target 35, registerOnBackInvokedCallback is refused with a log line, because the manifest doesn't enable it. So the path in MosaicActivity.handleBack has never run on Android 13 to 15 either. With 36, on Android 16, it is the only path, and KEYCODE_BACK isn't sent any more. By reading, it works: tap(KEYCODE_BACK) reaches Event::Key, and mosaic_rt closes the program when nobody uses the key. Nobody has seen it on a device.

Put the date of the next check (every August) into the comment.

A test has to check that the manifest has targetSdkVersion 36. By hand, once on Android 16: Back in a page of the app, and Back at the start of the app.

### An app's own file `Licenses.txt` gives an .apk and .aab that are broken, reported as success

Serious. crates/mosaic_bundle/src/android/mod.rs:72

Seen: Ok for both kinds, two entries in each, `apksigner verify` says "DOES NOT VERIFY / ERROR: Duplicate entry: assets/Licenses.txt", and bundletool says "Multiple entries with same key". Android itself refuses such a file: libziparchive returns kDuplicateEntry ("We don't accept it", zip_archive.cc of Android 8).

I also tried the other kinds, which the finding only read:
- .app and the iOS project: the app's file is silently replaced by the licenses.
- .msi: two rows in File for the same path, and two components with the same ComponentId.
- `licenses.txt` in lower case: the .msi is broken in the same way, and .app and iOS get two files that differ only in case, which can't both exist on a usual Mac.
- `Licenses.txt/a`: .app and iOS stop with "Is a directory", but only after half of the folder is written.

**Correction.** The proposed check is right, with two additions:
- Also refuse names that begin with `Licenses.txt/`, ignoring case.
- Do the same among the app's own files: one file must not be the folder of another (`a` and `a/b`).

Put it in App::check, so that it holds for all kinds. Do it only when licenses() isn't empty, or always, which is easier to explain. Keep the safety net in Zip::add: a repeated name makes finish() and sign_package() fail.

A test has to check: `Licenses.txt`, `licenses.txt` and `Licenses.txt/a` with a license give Error::Invalid for `files`; `docs/Licenses.txt` is allowed; and a Zip with the same name twice doesn't finish.

### With Permission::Bluetooth, scans find nothing on Android 6 to 11

Minor. crates/mosaic_bundle/src/android/mod.rs:123

The manifest is as described, seen with aapt, and Google's page says that ACCESS_FINE_LOCATION "is necessary" on Android 11 and lower. Its example for neverForLocation has exactly `ACCESS_FINE_LOCATION` with maxSdkVersion 30.

Less severe than stated, because no app made with Mosaic can use Bluetooth yet. BLUETOOTH_SCAN also needs consent at runtime on newer phones, and nothing in the shell asks for it. The only call of requestPermissions in the crates is in mosaic_rt's Services.java, for notifications. That file isn't among the four that dex.rs compiles. So "works on the developer's newer phone" holds only for an app that brings its own Java. It becomes serious as soon as the shell can ask.

**Correction.** As proposed: ("ACCESS_FINE_LOCATION", 30) for Bluetooth when Permission::Location isn't in the list, and `location` in its list of features that aren't required. Tried: aapt shows the permission with maxSdkVersion 30 and android.hardware.location as not required, in the .apk and in what bundletool makes. Declaring it twice would do no harm on a device, because the parser ignores the second one, but leaving it out is cleaner.

Worth its own note: Camera, Microphone, Location, Photos, Contacts and Calendars are declared too, but nothing can ask for them at runtime.

A test has to check: Bluetooth alone has ACCESS_FINE_LOCATION once, with 30; Bluetooth with Location has it once, without a limit; and the feature `location` isn't required in both cases.

### Files of a kind that the app invented are not offered to it on Android

Serious. crates/mosaic_bundle/src/android/mod.rs:190

Confirmed in the source of Android 14: FileSystemProvider.getDocumentType takes the type from the ending and otherwise returns MIME_TYPE_DEFAULT. IntentFilter.matchData refuses when the type isn't in the filter, and compares with case. The manifest has only the app's MIME type.

"Silently does nothing" is too strong: the filter works when the sender states the type, such as mail or a download whose server names it.

The correction isn't enough as proposed. I ran Android's own PatternMatcher: `.*\.todo` fits `/document/primary:Download/x.todo`, but not `my.list.todo` and not `v1.2/x.todo`. The pattern stops at the first dot.

**Correction.** For each ending of a kind with is_own, one separate filter with VIEW and DEFAULT and these data elements:
- scheme=content, host=*, mimeType=application/octet-stream
- one pathPattern for each number of dots before the ending: `.*\.todo`, `.*\..*\.todo`, `.*\..*\..*\.todo`, and one more
- pathSuffix=`.todo`, which Android 12 and later use for any number of dots

Numbers from public-final.xml: host 0x01010028, pathPattern 0x0101002c, pathSuffix 0x0101061e. In the binary form the text has one backslash, not the two of XML sources. In the .aab it has to be doubled, so do the finding about backslashes first. Built with both: the .apk and bundletool's APK have the same patterns.

Limits for the README: addresses without a name (`/document/msf:33` of the downloads) and endings in capitals still don't fit. Only a filter for every application/octet-stream would catch those, and then the app is offered for every unknown file.

Write MIME types with to_ascii_lowercase().

A test has to check the texts of the patterns in both forms, that there is one filter for each ending and none for kinds that aren't is_own, and that `application/X-Todo` is written in lower case. By hand: tap `my.list.todo` in the Files app on a device.

### Nothing marks the test key as one, nothing says that it was used, and it lies in a cache folder

Serious. crates/mosaic_bundle/src/android/sign.rs:147

Seen: with misspelled variables bundle() returns Ok and nothing is said. The certificate is CN=Android Test, 2048 bits, until 2099-12-31. Google's page says that stores don't accept "apps signed with a debug certificate", and that keys must be valid past 22 October 2033, which this one is. So nothing supports the README's promise that stores refuse this key. Whether Play takes it stays open.

Two limits:
- The README and the comment on Signing do say that a test key is used without variables.
- On Play the damage is smaller: the key would only be the upload key, which can be reset there. Losing it is final only for an .apk that is given out directly.

**Correction.** 1. The warning needs no new field: Options::signing is public, so the command can test `matches!(options.signing, Signing::Test(_))`. Show it with every .apk and .aab. A field in Package is fine too. Best is an explicit release build that is an error without a key.
2. Subject C=US, O=Android, CN=Android Debug: harmless and useful, but it doesn't prove that stores refuse it. certificate() writes only one name part today and needs three. Keys that exist keep their old certificate, because it is in the same file.
3. Keep the key in the folder for data: XDG_DATA_HOME or ~/.local/share, ~/Library/Application Support, LOCALAPPDATA. The AppImage runtimes can stay in the cache.
4. README: say "never publish with it" instead of "which stores don't accept".

A test has to check that openssl or keytool reads the new subject, that the path of the key isn't below the cache, and that the command prints the warning with Signing::Test and not with the others.

### Making the test key fails when two builds start together, and an interrupted write breaks all later builds

Minor. crates/mosaic_bundle/src/android/sign.rs:111

Seen: two processes with an empty folder, 15 times, and in all 15 one of them ended with "File exists (os error 17)". On a full tmpfs: "No space left on device", a file of 0 bytes stays, and with free space again the next build says "the key for signing isn't in its file", without the name of the file.

**Correction.** The proposed way is right. Built: three processes at once, 12 times, 36 of 36 worked, and only android-test-key.pem was left.
- Call Signer::read first and make a key only on NotFound.
- Write to a .part file with a name of its own.
- Then hard_link, and treat AlreadyExists as success.
- Remove the .part in every case, also after an error.
- Return Signer::read(path).

Don't fall back to rename blindly: it replaces the key that another process may have used already. Without hard links use create_new on the final path, and when that says AlreadyExists, read the file.

Empty files from the old version still stop the build, so the message has to name the file (see the finding about messages).

A test has to check: several threads call Signer::test on the same new path, all succeed with the same certificate, and exactly one file is in the folder. Its mode is still 0600.

### Without HOME the test key is taken from the shared temporary folder, whoever put it there

Minor. crates/mosaic_bundle/src/lib.rs:135

Seen: user nobody made the key in $TMPDIR/mosaic. Then root without HOME and XDG_CACHE_HOME signed with it, and both packages had the same certificate (6666e916…). A key file with mode 0666 is taken too. By the code, the AppImage runtimes come from the same folder. That matters more, because this program would be in the AppImage that strangers start. It is rare, because HOME has to be missing.

**Correction.** Right in substance, but Options::default() can't return an error. So let cache() give an empty path when no folder is known, and make Signer::test and the search for the runtimes stop on an empty path with Error::Missing: "a folder for the test key … set HOME, or choose one in Options". Remove temp_dir() from cache().

The check of owner and rights is a second line of defence. Create the folder with mode 0700, and refuse a key file that others can write to (mode & 0o022). To compare the owner without unsafe code, compare the uid of the file with that of a file that was just created.

A test has to check, in a process of its own without HOME, XDG_CACHE_HOME and LOCALAPPDATA: with a key in $TMPDIR/mosaic, the .apk is an error and nothing is signed. With Signing::Test(path) given, it works.

### The camera permission still hides the app from devices without autofocus

Minor. crates/mosaic_bundle/src/android/mod.rs:133

Google's table of permissions that imply features has `CAMERA` → `android.hardware.camera` and `android.hardware.camera.autofocus`. Its text says that both lines with required="false" are needed to switch the filter off. The manifest made here has only the first, seen with aapt.

**Correction.** `Permission::Camera => &["camera", "camera.autofocus"]`. Built: aapt lists both as not required, in the .apk and in what bundletool makes from the .aab.

Other rows of the same table that matter here are covered: microphone, bluetooth, and location. The parts location.gps and location.network are only implied up to target 20.

A test has to check that the manifest for Camera has both features with required=false.

### Files that don't get smaller are stored without alignment, so zipalign refuses the .apk

Minor. crates/mosaic_bundle/src/zip.rs:71

Seen: with 5,001 random bytes and a file of 3 bytes, `zipalign -c -v 4` prints "assets/big/日本.bin (BAD - 2)", "assets/s.txt (BAD - 1)" and "Verification FAILED". Google's page on zipalign asks for all uncompressed files to be aligned. AOSP's Asset.cpp (ensureAlignment) copies the whole file when it isn't at a multiple of 4. The app runs anyway, and only uses more memory.

**Correction.** As proposed: stored files of Pack::Small get the same extra field with 4. Built: `zipalign -c -v 4` says "Verification successful", apksigner verifies, and bundletool takes the .aab.

A test has to check in zip.rs: a file that can't be compressed, added with Pack::Small after a name of odd length, begins at a multiple of 4. A file that is compressed gets no extra field. Include an empty file.

### A backslash in the app's name disappears in what Play makes from the .aab

Minor. crates/mosaic_bundle/src/android/xml.rs:218

Seen with bundletool 1.18.3 and aapt2: `TeX\Edit` becomes `TeXEdit`, `¯\_(ツ)_/¯` becomes `¯_(ツ)_/¯`, `a\u` becomes `a`, and `x\ny` gets a line break. The .apk is right in all four cases.

**Correction.** `Value::Text(text) => (text.replace('\\', "\\\\"), None)` in Element::node. Built: label and patterns are then the same in the .apk and in bundletool's APK, both as value and as raw text. Do this together with the patterns for file endings, which contain backslashes and would lose them otherwise.

A test has to check that the protobuf form of a label `a\b` has two backslashes and the binary form has one. By hand once: bundletool build-apks and `aapt dump badging` give the same label as the .apk.

### More than 65,535 files give a broken package without an error

Minor. crates/mosaic_bundle/src/zip.rs:96

Seen: a development build panics at zip.rs:96 ("attempt to add with overflow"). A release build doesn't check overflow, so the counter wraps. I made a ZIP by hand with 65,618 entries and the wrapped count 82, and apksigner prints exactly "DOES NOT VERIFY / ERROR: Missing META-INF/MANIFEST.MF". aapt and zipalign can't open it. Very few apps have that many files.

**Correction.** `count: usize`, written as u16 in end(), and None from finish() and sign_package() from 65,535 on. That value means ZIP64 in the format (APPNOTE 4.4.1.4), so 65,534 is the most. Built: 65,600 files give an error. Its text "are too large for a package of Android" has to name the number of files, or people look for a large file.

In App::check, compare the names with a HashSet of lower-case names instead of each with all before it. With 65,500 files the program was still running after 100 seconds here, on a busy machine.

A test has to check on Zip alone: 65,534 entries finish and 65,535 don't, for both functions, also with overflow checks switched on.

### Messages of failed Java tools repeat JAVA_TOOL_OPTIONS, including passwords in it

Minor. crates/mosaic_bundle/src/android/dex.rs:122

Seen for apksigner and jarsigner: the first line of the message is "Picked up JAVA_TOOL_OPTIONS: -Djavax.net.ssl.trustStorePassword=SECRETPW". The password of the keystore wasn't in any message. Without Java, apksigner gives "exec: java: not found" as Error::Tool.

The correction leaves a gap. With JDK_JAVA_OPTIONS the line is "NOTE: Picked up JDK_JAVA_OPTIONS: -Dhttps.proxyPassword=SECRET2", seen with apksigner. `starts_with("Picked up ")` doesn't catch that.

**Correction.** In `noise`: `|| l.trim_start_matches("NOTE: ").starts_with("Picked up ")`. Built: with both variables set, neither value is in the message. `\t... 9 more` is noise too.

For missing Java, don't look for the English text, because shells translate it. apksigner is a shell script that ends with `exec java`, and its exit code without Java is 127, seen. So on Unix treat `output.status.code() == Some(127)` as Error::Missing for a JDK. By their form this holds for d8 too, which I couldn't try.

A test has to check run() with a small script that prints both kinds of lines and fails, where the message has neither value, and one that ends with 127, which gives Error::Missing.

### The temporary folder has a name that can be foreseen, and one left over stops the build

Minor. crates/mosaic_bundle/src/android/dex.rs:140

Seen: with the folder mosaic-bundle-<process number>-0 already there, signing with a keystore ends with "File exists (os error 17)". It also happened by itself: a build that I killed left mosaic-bundle-28295-1 with unsigned.aab in /tmp. The code creates it with usual rights, so others can only write to it with an umask such as 000. An existing folder of a stranger is refused, not used.

**Correction.** As proposed: 8 random bytes from getrandom, which the crate has already, a new attempt on AlreadyExists, and on Unix DirBuilder with mode 0700.

A test has to check that two folders in one process have different names that don't follow from the process number, that the mode is 0700 on Unix, and that the folder is gone after drop.

### Messages about key files name neither the file nor the reason

Minor. crates/mosaic_bundle/src/android/sign.rs:67

Seen, each as described:
- EC key as `BEGIN EC PRIVATE KEY`: "isn't in its file"
- .p12, DER and UTF-16: "stream did not contain valid UTF-8"
- EC key as PKCS#8: a good reason, but without the file
- no Error::Key has the path

UTF-8 with a mark at the beginning works. An EC keystore works for the .apk and fails for the .aab with "key algorithm not compatible with signature algorithm".

**Correction.** As proposed: read bytes, and say for anything that isn't UTF-8 that it isn't a PEM file and that a .p12 or .jks goes into MOSAIC_ANDROID_KEYSTORE with MOSAIC_ANDROID_KEY_ALIAS and the password. That advice is right: a .p12 as the keystore signed an .apk here. Add an arm for "EC PRIVATE KEY", and put the path into every error of Signer::read, so that a broken test key can be found and deleted. UTF-16 from PowerShell deserves its own words, because that file is a PEM file.

A test has to check that the message for each of these files contains the path and the way out, and still nothing from the file, as a_test_key_is_kept_and_stays_secret does today.

## Linux

### A .deb takes over a system package of the same name, and `apt upgrade` replaces the app with that package

Serious. crates/mosaic_bundle/src/linux/mod.rs:141

Seen in an Ubuntu 24.04 chroot, both directions. `apt-get install ./time_2.0_amd64.deb` printed `The following packages will be upgraded: time` and `Unpacking time (2.0) over (1.9-0.2build1)`, and /usr/bin/time was then the app. `units_1.0.0` was replaced by `apt -y upgrade`: `Unpacking units (2.23-1build2) over (1.0.0)`. One detail: `apt-get upgrade` keeps it back, because the real `units` needs a new library (libreadline8t64). `apt upgrade` does replace it. calendar, sudoku, sketch, aurora, radio, translate, anki, note and ledger all exist in 24.04.

**Correction.** Naming the package after the identifier is right. I built it that way: apt installed `com.example.time` and `com.example.units`, and `apt upgrade` left them alone.

It isn't complete, because /usr/bin/{command} still collides, now as an error:
- With `time` installed, dpkg refuses the app: `trying to overwrite '/usr/bin/time', which is also in package time`.
- With the app installed, `apt install units` fails in the same way. An upgrade that pulls such a package in would stop half way too.

So:
1. `let name = app.id.to_ascii_lowercase()` for the field Package, for usr/share/doc/{name}, and for the program's folder too: usr/lib/{id} instead of usr/lib/{command}, which can be another package's folder.
2. For apps with a window, put the program into usr/lib/{id}/ always and write that absolute path into `Exec=`, without a link in /usr/bin. Keep /usr/bin/{command} for `has_console`. If the link stays for all, document at `App::command` that a name that another package has makes the installation fail.

The entry in the AppImage keeps the bare command as `Exec`, and `AppRun` has to point at the new place.

Tests:
- For App::new("Time", "com.example.Time", "2.0"), Package is `com.example.time`.
- usr/share/doc and usr/lib use the same name.
- There is no usr/bin/time for an app with a window, and `Exec` names a path that is in the package.

### One entry in `debian_depends` silences the error about every library whose package isn't known

Serious. crates/mosaic_bundle/src/linux/mod.rs:219

Seen. A program linked with libpng16.so.16 is refused without entries. With `debian_depends = ["xdg-utils"]` it was packed without a word, with `Depends: libc6 (>= 2.34), xdg-utils`. It installed in the chroot, and the program ended with `libpng16.so.16: cannot open shared object file`, rc 127. `dpkg-shlibdeps` gives `libpng16-16t64 (>= 1.6.2)` for the same program. The part about `dedup` is only cosmetic: `libc6 (>= 2.34), libc6` is a valid field that means the same.

**Correction.** Remove the arm `None if !app.debian_depends.is_empty() => {}`. Let an entry say which library it covers: `libpng16.so.16=libpng16-16t64 | libpng16-16`. Text before `=` that contains `.so` is the exact name of the library, and entries without `=` are packages as before. `=` also occurs in versions such as `foo (= 1.2)`, so split only when the part before the first `=` contains `.so` and no space. A library without an entry stays an error, and the message should show this form. An entry for a library that the program isn't linked with should be an error too, because it is usually a slip.

Remove duplicates by comparing the whole list, not only neighbours.

Tests, with a small ELF that has a NEEDED entry for an unknown library:
- ["xdg-utils"] still gives the error that names the library.
- ["libfoo.so.1=libfoo1 | libfoo1t64"] writes exactly `libfoo1 | libfoo1t64`.
- `foo (= 1.2)` is passed on unchanged.

### The dependencies don't name what real Mosaic programs open at run time: without fonts all text is boxes, and libcurl and EGL are missing

Minor. crates/mosaic_bundle/src/linux/mod.rs:15

The core is true. A compiled Mosaic program with /usr/share/fonts hidden shows boxes for every letter and digit; with fonts it is right. `apt-get install -s` with all Recommends pulls in no font, no libcurl and no libegl1. With only the Depends, the packed `hello` of the shell ends with `libX11 can't be loaded` (rc 101 here).

Less serious than reported:
- libdbus-1-3 does come, through xdg-desktop-portal.
- Missing EGL breaks nothing: crates/mosaic_rt/README.md says that the processor paints when the machine offers no graphics processor.
- Any system with a GTK or Qt program has fonts through fontconfig-config.
- apt installs Recommends by default.

Only unusually small installations are affected.

**Correction.** Add to `LOADED`: `fonts-dejavu-core | fonts-noto-core, libcurl4t64 | libcurl4 | libcurl3t64-gnutls | libcurl3-gnutls, libdbus-1-3`. All of these are right in Ubuntu 24.04, where libcurl4 and libcurl3-gnutls are provided by the t64 packages. `libegl1, libgles2, libwayland-egl1` are optional and only make painting faster.

Put `libx11-6 | libwayland-client0` into Depends when `has_console` is false. Debian Policy 7.2 wants Depends for what is needed to provide `a significant amount of functionality`, and without either nothing starts. Correct the comment above `LOADED`: the runtime opens libraries too.

Tests:
- `Depends` has that alternative without `has_console` and lacks it with it.
- `Recommends` names a font and libcurl.
- Better still, a test that collects the names of libraries that mosaic_shell, mosaic_rt and mosaic_gpu open and demands a package for each.

### A cut-off download of the AppImage start is padded with zeros, and the AppImage crashes at every start

Minor. crates/mosaic_bundle/src/linux/mod.rs:344

True for the version that was reviewed (commit 36a6325): with the first 500000 bytes of runtime-x86_64 an AppImage was made without a message, and it ended with a segmentation fault, rc 139. All four files are exactly as long as their header says.

It is ALREADY CORRECTED in the repository. crates/mosaic_bundle/src/linux/runtime.rs now accepts only the four known SHA-256 hashes and downloads into a `.part` file that is renamed when it is right. I built that state: a cut file and one with extra bytes are both refused with `isn't the start of an AppImage that Mosaic knows`, and a missing one is fetched. The four hashes there equal those of the files that I downloaded.

**Correction.** Nothing has to be done for safety. Left over:
- The `resize` in runtime.rs can never do anything, because all known files already have the size from their header.
- The comment at `Options::appimage_runtimes` in lib.rs still says that the error has the command that gets the file. Now Mosaic gets it itself.

A test should check that a file with the right beginning (`\x7fELF`, `AI\x02`) but another hash is an error and that no AppImage is written.

### An AppImage is made without a word about needing a very new glibc or libraries that the .deb would refuse

Serious. crates/mosaic_bundle/src/linux/mod.rs:291

Seen. The example `hello`, built here with Rust, needs GLIBC_2.39, only for the weak symbols pidfd_spawnp and pidfd_getpid, but the version entry has no weak flag. With the loader and glibc 2.35 of Ubuntu 22.04 it ends with `version `GLIBC_2.39' not found`, rc 1. The .deb says `libc6 (>= 2.39)`; the AppImage of the same program is made without any message. A program linked with libbz2.so.1.0, which the .deb refuses, also becomes an AppImage silently. lib.rs promises `runs on most distributions`.

**Correction.** As proposed: call `Elf::needs()` in `appimage()` too and return the result with the `Package`, for example `glibc: Option<(u32, u32)>` and `libraries: Vec<String>`. Leave out parts of glibc and libraries that are among `files`. The command line then prints it.

Also look at programs and libraries among `files`, here and in the .deb. A helper that needs GLIBC_2.39 beside a program that needs 2.34 gave a .deb with `libc6 (>= 2.34)`. Take the newest version over all ELF files in the package.

Say in the README and at `Kind::AppImage` that it runs only where glibc is at least as new as the one it was linked with, so releases should be built on the oldest supported system.

Tests:
- An ELF with a version table for GLIBC_2.39 and an unknown library: both are in the result of the AppImage.
- The same ELF as a file next to an older program: the .deb says 2.39.

### C++ programs get `libstdc++6` without a version, so the package installs where the program can't start

Serious. crates/mosaic_bundle/src/linux/mod.rs:21

Seen. g++ 13.3 gives GLIBCXX_3.4.32 and GLIBC_2.34, and the package says `libc6 (>= 2.34), libstdc++6`. With glibc 2.35 and libstdc++6 12 from Ubuntu 22.04, which satisfy both, it ends with `version `GLIBCXX_3.4.32' not found`, rc 1. Debian's own `dpkg-shlibdeps` writes `libstdc++6 (>= 13.1)` for the same file.

**Correction.** The proposed table would make new mistakes:

1. CXXABI versions count too. A program that needs only CXXABI_1.3.15 (`__cxa_call_terminate`, new in GCC 14) has no high GLIBCXX number, and dpkg-shlibdeps gives `>= 14`.
2. The table starts at 29 and `an error for a number that isn't in the table` would refuse programs built on Ubuntu 20.04 or Debian 11 (3.4.28), exactly the old systems that releases should be built on.
3. It lacks 34.

Right, from GCC's abi.xml and the .symbols file of libstdc++6:
- GLIBCXX_3.4.N: up to 28 no version, 29 is 11, 30 is 12, 31 is 13, 32 is 13.1 (13.2 also works), 33 is 14, 34 is 15. Larger is an error.
- CXXABI_1.3.N: up to 12 no version, 13 is 11, 14 is 13, 15 is 14, 16 is 15 (only RISC-V), 17 is 16. Larger is an error.
- Write the larger of both. Use `12` and `14`, not `12.1` or `14.1`: Ubuntu 22.04 was released with 12-20220319, which is older than 12.1 for dpkg.

Tests:
- 3.4.32 gives `libstdc++6 (>= 13.1)`.
- 3.4.28 gives it without a version.
- CXXABI_1.3.15 with GLIBCXX_3.4 gives `>= 14`.
- 3.4.99 is an error that names the version.

### Programs and scripts among `files` lose the right to be run

Serious. crates/mosaic_bundle/src/linux/mod.rs:56

Seen. A compiled helper and helper.sh, both 0755 on disk, are `-rw-r--r--` in the .deb and in the AppImage, and both give `Permission denied` when started from the unpacked .deb. The .app has the same mistake: helper.sh is 0644 in Contents/Resources there. The .dmg follows the same mark in hfs.rs.

**Correction.** Going by content is right, but the proposed rule misses two common kinds:
- Static PIE programs have type DYN and no interpreter. `gcc -static-pie` gives exactly that.
- Universal programs of macOS begin with 0xcafebabe and not with a Mach-O header.

Rule for `is_program`:
- It begins with `#!`, or
- ELF: type EXEC, or a segment of kind 3 (interpreter), or DYN with an entry point other than 0. That is the rule that `elf()` in program.rs already has; ordinary shared libraries have entry 0. Or
- Mach-O of type 2, thin, or inside a universal file. Java classes also begin with cafebabe, so read the type of the first part instead of trusting the beginning.

Put it into `Tree::file`, so that .deb, AppImage, .app and .dmg all get it, and document it at `App::files`.

Tests:
- `#!/bin/sh`, an ELF of type EXEC, a static PIE (DYN, entry not 0, no interpreter) and a universal Mach-O program get 0755 in tar, SquashFS and HFS+, and in the .app on Unix.
- A text, a shared library (DYN, entry 0) and a Java class get 0644.

### A program linked dynamically with musl gets a .deb without any dependency and doesn't start on Debian or Ubuntu

Minor. crates/mosaic_bundle/src/linux/mod.rs:210

Seen. A `musl-gcc` program (interpreter /lib/ld-musl-x86_64.so.1, NEEDED `libc.so`) is packed without a `Depends` line. In the chroot it gives `cannot execute: required file not found`, rc 127. After `apt-get install musl` that console program runs.

**Correction.** Of the two proposals only the error is right. A dependency on `musl` helps only programs that need nothing but libc. musl can't load the libraries of Debian: with a program from musl-gcc, dlopen of libX11.so.6 fails with `__strcat_chk: symbol not found` and of libgcc_s.so.1 with `_dl_find_object: symbol not found`. So no app with a window can work that way.

In `deb()`: when the segment of kind 3 names a loader with `ld-musl-`, return an error that says the program is linked with musl and has to be built for glibc (`…-linux-gnu`), or statically if it has no window. For the AppImage return the same error, or report it with what it needs, since it does run on Alpine. Compare whole names in line 210, so that `libc.so` isn't taken for glibc.

Tests:
- An ELF with interpreter /lib/ld-musl-x86_64.so.1 and NEEDED libc.so is refused with a message that names musl.
- A static program still gets a package without `Depends`.

### Parts of glibc, and libraries that the app brings itself, are refused as unknown

Minor. crates/mosaic_bundle/src/linux/mod.rs:210

Seen: libresolv.so.2, libmvec.so.1 and libmine.so.1 (in `files`, with rpath `$ORIGIN/lib`) are refused. With `debian_depends = ["libc6"]` the last one was packed and ran. libc6 of 24.04 has libresolv, libutil, libanl, libmvec, libnsl.so.1 and libthread_db.

**Correction.** Both proposals need a change, or they hide real gaps:

1. Compare whole names, not the part before `.so`. libnsl.so.1 is in libc6, but libnsl.so.2 is in the package libnsl2, and the base name `libnsl` would drop it silently. Accept: libc.so.6, libm.so.6, libdl.so.2, libpthread.so.0, librt.so.1, libresolv.so.2, libutil.so.1, libanl.so.1, libmvec.so.1, libnsl.so.1, libthread_db.so.1, and names that begin with `ld-linux`.

2. A library among `files` isn't enough. Without an rpath the same program ends with `libmine.so.1: cannot open shared object file`, rc 127, though the file is there. Skip it only if DT_RUNPATH (29) or DT_RPATH (15) has an entry that begins with `$ORIGIN` and leads to that file. Otherwise return an error that says to link with `-Wl,-rpath,'$ORIGIN/lib'`. The libraries that the app brings have needs of their own, so run `needs()` on them too.

Tests:
- libresolv.so.2 passes and libnsl.so.2 is an error.
- An own library passes with a fitting rpath and is an error without one.
- An own library that needs an unknown library is an error.

### Programs with packed relocations get a glibc that is too old as their dependency

Minor. crates/mosaic_bundle/src/program.rs:312

Seen. `gcc -Wl,-z,pack-relative-relocs` gives GLIBC_2.34 and GLIBC_ABI_DT_RELR, the package says `libc6 (>= 2.34)`, and with glibc 2.35 it ends with `version `GLIBC_ABI_DT_RELR' not found`, rc 1. The NEWS of glibc names DT_RELR for 2.36, and Debian's symbols file of libc6 says `GLIBC_ABI_DT_RELR 2.36`. Even `dpkg-shlibdeps` writes 2.34 here, and few build settings use it, so it is rare.

**Correction.** As proposed: `ABI_DT_RELR` counts as (2, 36), `PRIVATE` is skipped, and any other name after `GLIBC_` that isn't a number is an error that shows the name. Such names exist already: glibc's sources have GLIBC_ABI_DT_X86_64_PLT. `needs()` returns an Option today, which would become `is damaged`, so it needs a way to give this reason.

Tests:
- A version table with GLIBC_2.34 and GLIBC_ABI_DT_RELR gives `libc6 (>= 2.36)`.
- With GLIBC_2.39 and GLIBC_ABI_DT_RELR it stays 2.39.
- GLIBC_ABI_SOMETHING is an error with that name in it.

### A folder with more than about 64 kB of entries makes the AppImage impossible, and the message gives a wrong reason

Minor. crates/mosaic_bundle/src/linux/squashfs.rs:114

Seen: 3000 files of a few bytes in one folder give ``files` of the app are too large for an AppImage`, while the .deb of the same app is made.

**Correction.** The correction is right and complete. I wrote it into a copy as described: kind 8, then u32 links, u32 size + 3, u32 start.0, u32 parent, u16 0, u16 start.1, u32 0xffffffff.

With two folders of 9000 files each, unsquashfs unpacked files identical to the originals. Linux's own squashfs driver listed 9000 in each and the content was the same. The FUSE mount of the AppImage's runtime listed 9000 and read a file correctly. Small folders keep kind 1, so existing packages don't change.

Tests:
- An image with 3000 files in one folder is made, and where `unsquashfs` is installed it lists all of them.
- The inode of that folder has kind 8 and that of a small one kind 1. Check on both sides of the limit: size + 3 = 65535 and 65536.

### Files of the app's own kind don't get the app's icon on Linux, though the documentation promises it

Minor. crates/mosaic_bundle/src/linux/mod.rs:114

Seen with an unpacked .deb and update-mime-database: `gio info -a standard::icon` gives `application-x-owntype, application-x-generic`, and no icon has the first name. The text at `FileType::is_own` promises the icon of the app.

**Correction.** The correction is right. With `<icon name="{app.id}"/>` after `<comment>`, update-mime-database wrote `application/x-owntype:com.example.own-type` into mime/icons, and gio named `com.example.own-type` first. The definition in freedesktop.org.xml allows `icon` there. `mime_types` has to learn whether there is an icon.

Tests:
- With an icon the XML has `<icon name="com.example.todo"/>`, and an icon with that name is in the package below usr/share/icons/hicolor.
- Without an icon the element is missing.
- Kinds with `is_own: false` still don't appear.

### The processor's variant isn't looked at: ARM without hardware floating point is called armhf, and x32 is called amd64

Minor. crates/mosaic_bundle/src/program.rs:172

Seen: flags 0x5000200 (soft-float ABI) become `Architecture: armhf`, and an ELF32 x86-64 program becomes `amd64`. gcc uses /lib/ld-linux.so.3 as the loader for the first and /lib/ld-linux-armhf.so.3 for armhf. Rare.

**Correction.** DON'T do it as proposed. `require bit 0x400` in `Elf::new` (the named place) would break Android: libraries for armeabi-v7a carry the soft-float flag by design. clang with target armv7a-linux-androideabi21 gives 0x5000200, and `Program::read` would then refuse every 32-bit library for Android. Static armhf programs can also have neither bit: Go with GOARM=7 gives 0x5000002.

Right: only for programs for Linux (in `elf()`, after the question about Android, or in `deb()` and `appimage()`), refuse machine 40 when bit 0x200 is set, with a message that names hardware floating point and `armhf`. Accept 0x400 and neither bit. For machine 62 with `data[4] != 2` return an error everywhere.

Tests:
- Machine 40 for Linux: 0x5000400 and 0x5000002 pass, 0x5000200 is refused.
- An Android library with 0x5000200 still becomes an .apk.
- Machine 62 with class 1 is refused.

### Names of files over 255 bytes are accepted and give packages that can't be installed

Minor. crates/mosaic_bundle/src/app.rs:328

Seen with 300 letters: the .deb and the AppImage are made without an error, `dpkg -i` fails, and `--appimage-extract` ends with `fopen error: Filename too long`.

**Correction.** The proposed limit is wrong. The claim that 255 bytes work in both isn't true for the .deb. dpkg 1.22.6 on ext4 installs names up to 246 bytes; with 247, 248 and 255 it fails with `unable to clean up mess surrounding … File name too long`, because it puts `.dpkg-tmp` (9 bytes) behind the name. In the AppImage 255 works and 256 doesn't.

So in `is_good`: `p.len() <= 246`, in bytes, for each part of the path.

The limit for the whole path is right. The runtime's runtime.c copies folder and path into `char prefixed_path_to_extract[1024]`. With a short command, `--appimage-extract-and-run` worked with a name of 940 bytes and ended with rc 132 (illegal instruction) from 960 on. Limit `usr/lib/{folder}/{name}` as it is in the package to 900 bytes, not only `name`, because the command or the identifier is part of it.

Tests:
- A part with 246 bytes passes and 247 is refused.
- 83 letters of 3 bytes (249 bytes) are refused, which shows that bytes count and not letters.
- A path of several short parts with more than 900 bytes in total is refused.

## What an app gives, and the interface

### Making the iOS project deletes a folder that belongs to the user

Serious. crates/mosaic_bundle/src/macos/ios.rs:64 (and macos/mod.rs:24, tree.rs:94)

Seen as described. `f1/Hello-ios` with Info.plist, Sources/main.swift and an own project: Ok, main.swift and the project are gone. Without Info.plist the folder is refused and stays. An app of another maker (`com.other`) under the name Hello.app is replaced too.

Serves less often as a blocker, because the folder needs exactly the name `<App>-ios` inside of `out`. But there is an everyday case that the report misses. The comment in project.pbxproj tells people to write `-archivePath App.xcarchive` and `-exportPath .`, so the archive and the finished .ipa land in this very folder. I put App.xcarchive with dSYMs and Hello.ipa there and changed the method in ExportOptions.plist: after the next build all three were gone, and the result was Ok. The archive holds the symbols for reports of crashes and can't be made again.

The proposed correction is not enough. With a mark and a hash of project.pbxproj only, the archive, the .ipa and every own file beside an unchanged project are still deleted.

**Correction.** Don't delete the project's folder. Replace only what this crate wrote:
1. Write a file `.mosaic-bundle` into the folder with the path and SHA-256 of every file that was made. It has to be part of the tree, so that `Package::size` stays right, and it is the same for the same input.
2. No folder: write everything. Folder without this file: today's error, and the text should say what to do (delete it, or choose another folder).
3. With the file: when project.pbxproj, Info.plist or ExportOptions.plist don't have the hash in the list, return an error that names the file and the way out: `DEVELOPMENT_TEAM` on the command line, or delete the folder. Xcode itself rewrites project.pbxproj when a team is chosen, so this will happen and the text matters.
4. Otherwise replace the listed files one by one through a temporary name, remove those in the old list that aren't in the new one, and leave everything else.
5. Write the new list before the files, joined with the old one, so that a stopped run is recognized.
For `.app`: no mark is possible, because codesign refuses strange files in the bundle. Compare the identifier before deleting: the file has to contain `<key>CFBundleIdentifier</key>` followed by `<string>{id}</string>`. A binary Info.plist then counts as somebody else's, which is right.
Also let the comment in project.pbxproj put the archive outside of the folder.

Tests: (a) an own project without the mark is refused, and every file is still there; (b) App.xcarchive, Hello.ipa and a README beside the project survive a second build; (c) a changed project.pbxproj gives an error that names it, and nothing changes; (d) a file that was in the first build and not in the second is gone from Files/; (e) Hello.app with another identifier is refused, with the same one replaced.

### A full disk or a stopped run destroys the last good package and leaves half a one under the final name

Serious. crates/mosaic_bundle/src/lib.rs:186, src/tree.rs:59-63

All of it seen on a small tmpfs. A good AppImage of 965,112 bytes became an executable file of 1,536,000 bytes with the final name; the same for .deb. The iOS folder was left without Info.plist, and the next run says `is there already and isn't a package`. The link in `out` was followed, and `precious` was overwritten. While the old AppImage ran: `Text file busy (os error 26)`.

I built the correction for single files. On the full disk the old package kept its SHA-256 and nothing else was left. The link was replaced and `precious` kept its content. The build worked while the old AppImage ran.

**Correction.** Right, with these additions:
- `runtime.rs` has the pattern already (`name.<pid>-<n>.part`, rename, remove on error). Make one function of it for both.
- Set the mode before the rename. Today `make_program` runs after `write`, so the AppImage would be visible for a moment without the right to run.
- Folders (.app): write the new tree into a temporary folder in `out`, rename the old one aside, rename the new one, delete the old one. When the second rename fails, rename the old one back. These are two steps, so a stop between them leaves no .app, but both folders are still there.
- The iOS project shouldn't be swapped as a whole, because people keep things in it (see the first finding). There, replace the files one by one.
- A killed run leaves its temporary file for ever, because the next one has another number. Remove those with this form that are older than a day.
- `App::check` and everything that can fail comes before the first change, as today.

Tests, without a full disk: (a) `write` onto a path that is a folder gives an error, and no temporary file is left; (b) on Unix, `x.deb -> other` is replaced and `other` keeps its content; (c) `Tree::write` over an existing .app with a name of 300 bytes in it fails in the middle: the old .app is complete, and `out` has nothing new in it; (d) an AppImage has mode 755.

### Files with the name of something the package makes itself, or a file and a folder at the same path, give broken packages and Ok

Serious. crates/mosaic_bundle/src/tree.rs:20, src/app.rs:341, src/linux/mod.rs:50, src/android/mod.rs:72, src/windows/msi.rs:40, src/macos/ios.rs:114

Seen, each case:
1. `Licenses.txt` with a license: `apksigner` says `Duplicate entry: assets/Licenses.txt`, the .aab has it twice, the .msi has two rows with one ComponentId, and .app and iOS keep only the generated text.
2. `hello/x.txt` with the command `hello`: dpkg-deb and unsquashfs fail. This is a likely name for a folder with data.
3. `a` and `a/b`: .deb and AppImage can't be unpacked, the .dmg is corrupt, and Wine doesn't install the .msi.
4. `hello.exe/x`: exit 67 in Wine.
6. `AppIcon.icns` replaces the icon. A file named `hello` is refused by .deb and AppImage only.

One proof doesn't hold: number 5 can't be seen with the script on Linux. GNU's `cp -R Files/ dest/` makes `dest/Files`. On a Mac it is still true: the manual of BSD's cp says that with a `/` at the end `the contents of the directory are copied rather than the directory itself`, and this happens after the program was copied.

Parts of this are in findings/bundle.md already, under Apple and Windows and under Android.

**Correction.** Put the check into `App::check` instead of `Tree`, so that it also covers .apk, .aab and .msi and speaks before anything is written. I built it like this and tried it:
- key of a path: `decompose(name)`, then `char::to_lowercase` for each sign;
- a map from the key to its spelling and whether it is a folder. For each file, enter every folder above it and then the file itself. An error comes when the key is there already, except for a folder with the same spelling.
This found `a` + `a/b`, `A` + `a`, both spellings of `é.txt`, `ä.txt` + `Ä.txt` and `Data/x` + `data/y`. It let `a/x` + `a/y` pass.

Reserved as the first part of a path, for files and folders, compared by the same key: `Licenses.txt`, `AppIcon.icns`, `{command}`, `{command}.exe`, `Info.plist`, `PkgInfo`, `Assets.car`, `_CodeSignature`, `embedded.mobileprovision`. Not `PrivacyInfo.xcprivacy`, which an app may replace on purpose. The special checks in linux/mod.rs and msi.rs can go.

Keep a net below it: `Tree` and `Zip::add` fail when a name comes twice.

The text for a file below another one has to be its own. In my try it said that `a` and `a` are the same.

Tests: one case for each rule gives `Error::Invalid` for `files`, also `licenses.txt`, `Licenses.txt/a` and `hello/x.txt`. `data/Info.plist`, `docs/Licenses.txt` and `ab` beside `a/x` pass. An app that replaces PrivacyInfo.xcprivacy passes. A `Zip` with a name twice doesn't finish.

### Program::read panics on a file of 4 bytes and doesn't end on damaged headers

Minor. crates/mosaic_bundle/src/program.rs:221, :134-142, :308-321, :330; src/macos/sign.rs:78; src/windows/pe.rs:195, :275, :288

Seen: the panic at program.rs:221 for a file of 4 bytes, and only for 4: 0 to 3 and 5 to 24 give errors. Mach-O with ncmds 0xffffffff took 67 s. With such commands behind the version, `Kind::MacApp` didn't end in 20 s. The ELF with vn_next 0 didn't end in 20 s. The PE panics at pe.rs:275; without overflow checks it says Ok, and `.rsrc` gets the address 0xb000 that `.reloc` has. File alignment 2^31 ended with the process killed for lack of memory.

Minor, because it needs damage that a stopped linker doesn't make: a file that is cut gives an error or, much worse, nothing. That is the real mistake behind this finding, and the report misses it: `Kind::AppImage` packed a program cut at 30 % with Ok, and the AppImage ended with `Segmentation fault` (139). A cut library for Android and a Mach-O cut at 99 % are accepted too. Only .exe refuses all of them.

I built the corrections, among them the check of all sections: 42,000 changed headers of four programs, no panic and no hang.

**Correction.** As proposed, and:
- FileAlignment above 0x1_0000 is refused: the PE format says `a power of 2 between 512 and 64 K, inclusive`. Don't refuse values below 512, because the same page allows them when SectionAlignment is smaller than a page.
- Stop the version table when `vn_next` is 0. The step inside (`one`) needs only `checked_add`, because its count has 16 bits.
- Refuse programs that are cut, in `Program::read`, with the text `is cut off: it says that it has N bytes and has M`. ELF: `Elf.size` (end of the table of sections) and `offset + size` of every loaded segment have to be inside of the file. Of 1,086 ELF files on this computer none has its table behind its end. Mach-O: `fileoff + filesize` of every segment, and `dataoff + datasize` of the signature.

Tests: (a) every header of the tests cut at each length from 0 to 1,024: an error, never a panic; (b) the four damaged programs above give an error within a second: ncmds 0xffffffff with size 0, the same behind the version, vn_next 0 with a count of 2^64-1, a section with the size 0xfffffff0; (c) each program cut at 30, 60 and 99 % is refused by `Program::read`, also for Android; (d) run (b) with overflow checks switched off too.

### Two first builds at the same time: one fails, and a half-written test key blocks Android for good

Minor. crates/mosaic_bundle/src/android/sign.rs:110-135

Seen: .apk and .aab at once with an empty folder, 3 of 3 rounds, one of them with `key.pem: File exists (os error 17)`. An empty key file gives `the key for signing isn't in its file`, one cut at 700, 1,720, 1,800 and 2,400 of 2,697 bytes `is damaged`, never with the path. Three builds of the same .app at once: 9 of 18 failed with `isn't a package`.

Minor: no broken package comes out, the race exists only until the key is there, and a file of 2.7 kB is rarely cut. The part about the key is in findings/bundle.md already, seen by another reader. The part about three builds of one .app is new, but rare in practice.

**Correction.** As in findings/bundle.md: read first and make a key only when the file isn't there, write into a file of its own with mode 0600, `sync_all`, `hard_link`, take AlreadyExists for success, always remove the temporary file, and return what `Signer::read(path)` gives.

The proposal is incomplete in one point: some file systems have no hard links, and there every first build would fail. When `hard_link` gives another error than AlreadyExists, use `create_new` on the final path. Don't use rename, which could replace a key that another process has already signed with.

Put the path into every `Error::Key` of `Signer::read`. For the test key add that it may be deleted and that apps signed with it then have to be removed from devices first.

For the .app: the swap of folders from the second finding, and when the rename says that the target exists, begin again with moving it aside, a few times.

Tests: (a) eight threads call `Signer::test` on the same new path: all succeed with the same certificate, one file is left, its mode is 0600; (b) an empty and a cut file give an error with the path; (c) four threads make the same .app twenty times: all succeed, the .app is complete, and `out` has nothing else in it.

### Names that differ only in accents or in the case of letters outside ASCII break .dmg and .msi

Serious. crates/mosaic_bundle/src/app.rs:341

Seen: `é.txt` in both spellings, as files and as folders: Ok, and fsck.hfsplus says `Incorrect number of thread records`, `was found corrupt and needs to be repaired`. `ä.txt` and `Ä.txt`: the .msi has one ComponentId `{07F4E2FF-517C-…}` twice and installs in Wine with exit 0, but only one of the two files is there. The .dmg with these two is clean, because its volume tells upper from lower case, so the title is true for .dmg only with accents.

What macOS does with the corrupt volume can't be seen here. The same rule is in findings/bundle.md already, as a part of the paths that clash.

**Correction.** Right. Do it together with the clash of paths, with one key: `decompose(name).chars().flat_map(char::to_lowercase)`, for each folder and the whole path. I built and tried it: both spellings of `é.txt`, `ä.txt` + `Ä.txt` and `Data/x` + `data/y` are refused.

Two details:
- Use `char::to_lowercase` for each sign and not `str::to_lowercase`, which writes a Greek sigma at the end of a word differently, so that the same letters could get two keys.
- `decompose` doesn't sort several accents yet (another finding). Correct that first, or two orders of the same accents slip through here.

Tests: `\u{e9}.txt` with `e\u{301}.txt`, `\u{e9}/a` with `e\u{301}/b`, `ä.txt` with `Ä.txt`, `Data/x` with `data/y`: `Error::Invalid` for `files`, and the text names both spellings. `é/a` with `é/b` in one spelling passes, and fsck.hfsplus finds the .dmg clean where it is installed.

### Reserved names of Windows are accepted for files, commands and apps

Serious. crates/mosaic_bundle/src/app.rs:328-339 (files), and the checks of `command` and `name` in the same function

Seen: all kinds are made with Ok. In Wine 9, the .msi for `con.txt`, `a/nul/b.txt`, `lpt9.log`, `CONIN$`, `CONOUT$`, the command `con` and the app name `CON` ends with 67; the same app with `data/a.txt` installs and is removed with 0. `com0.txt`, `clock$.txt` and `con x.txt` install.

`COM¹` installs in Wine when the locale is UTF-8. In the C locale it failed, but there every name outside ASCII failed, `ä.txt` too. For it only the document counts, Microsoft, `Naming Files, Paths, and Namespaces`: it lists COM¹, COM², COM³ and the same for LPT, and says that `NUL.txt and NUL.tar.gz are both equivalent to NUL`. CONIN$ and CONOUT$ aren't in that list, but they fail.

The installer is broken for everybody without a message, but such names are rare.

**Correction.** As proposed, and the rule is written already: `check_name` in crates/mosaic_package/src/tree.rs, with exactly these names, any ending and spaces before the dot. It also refuses COM0 and LPT0, which does no harm. Move it to a place that both crates can use, or copy it with its test, so that packages and programs have the same rule.

Use it for each part of a path in `files`, for `command`, and for `file_name()`. For the app's name, say what the name is used for: the folder in which Windows installs it.

`App::new` makes the command from the name, and an app called `Aux` gets `aux`. The error then has to speak of `command` and `name`, or people look for a field that they never wrote.

Tests: `CON`, `con.txt`, `a/nul/b.txt`, `COM1`, `lpt9.log`, `COM¹`, `CONIN$`, `con .txt`, the command `aux`, the name `nul`: refused, with the field. `con x.txt`, `console.txt`, `com10`, `nullable/a` pass.

### The .msi takes over schemes such as mailto for everybody, and removing the app deletes them

Serious. crates/mosaic_bundle/src/windows/msi.rs:529

Seen in Wine 9. `mailto`: `winebrowser.exe "%1"` before, `hello.exe "%1"` after installing, `Unable to find the specified registry key` after removing. `exefile`: its open command is `hello.exe "%1"` after installing and gone after removing; only `runas` is left.

The same happens through `file_types`, which the report doesn't mention: with `is_own` and the endings `exe` and `txt`, the defaults of `.exe` and `.txt` point to the app, and after removing both keys are gone.

Limits: on real Windows the choice of each person for mailto and http lies elsewhere and should win over these keys. I can't try that. The damage by removing and by `exefile` doesn't depend on it. Microsoft, `Default Programs`: `An application should never reclaim a default without asking the user.`

**Correction.** Right in substance. Exactly:
1. Schemes of the app's own stay as they are. The same page says that apps with their own protocols `do not typically use the Default Programs functionality`.
2. For http, https, ftp, mailto, tel, sms, callto, file and names that begin with `ms-`: write nothing under `Classes\<scheme>`. Write a class with (Default) `URL:<name>`, an empty `URL Protocol`, DefaultIcon and the command; `Software\<id>\Capabilities` with ApplicationName, ApplicationDescription and `UrlAssociations\<scheme>` = that class; and `Software\RegisteredApplications` with the value `<id>` = that path. ApplicationDescription is required: without it the app isn't in the list. Take the name when the summary is empty.
3. Use the id in these paths and not the publisher, whose name may be empty or have a `\`.
4. Don't call the class `<id>.url`: a type with the ending `url` gets the same name. `<id>.open.url` can't clash, because endings have no dot.
5. Refuse schemes that are classes: every name that ends with `file`, and directory, folder, drive, device, applications, appid, clsid, interface, typelib, installer, mime, protocols, package, unknown, network, wow6432node, internetshortcut.
6. Refuse `is_own` for endings that Windows starts itself: exe, com, bat, cmd, scr, msi, lnk, reg, pif, dll. For others `is_own` is a promise of the developer, and its comment should say what happens to `.txt` when it is wrong.
7. Refuse a scheme that is given twice, which now gives every row twice.

Tests: in the Registry table, `mailto` has no row under `Classes\mailto` and has the three new places; `todo` has the rows of today; `exefile`, `clsid` and an own type `exe` are refused; `todo` twice is refused. In Wine: the value of `mailto` is the same before, during and after.

### The .msi depends on the folder in which the project lies, although the README promises the same bytes

Minor. crates/mosaic_bundle/src/windows/msi.rs:433-437

Seen: the same content from re/a/x and re/b/x gives the ProductCodes {B9717320-…} and {2207A69B-…} and other package codes. All other kinds are identical.

Minor: whoever installs the app notices nothing. The loss is that nobody can check a release by building it again. It is in findings/bundle.md already, as minor.

**Correction.** The small correction is enough, and another reader has tried it: `files: Vec::new()` in `rest`, next to `icon: None`. Names and contents are in the hash already.

Writing the fields one by one has one more advantage, that a new field in `App` or another form of Rust's Debug text doesn't change the codes. But a new version of Mosaic changes the program and with it the hash anyway, so this isn't needed. If you do it, put the length in front of every text and list the fields by destructuring `App` without `..`, so that a new field can't be forgotten.

Test: the same content in two folders gives the same bytes. Another content, another name in the package and another publisher each give another ProductCode.

### Kind::Exe leaves out the app's files without saying so

Minor. crates/mosaic_bundle/src/windows/mod.rs:15

Seen: with data.txt the folder holds only hello.exe, and the result is Ok. The comment of `Kind::Exe` says `The program itself with its icon, version and manifest`, but the README says without exception that files are next to the program on Windows.

It is in findings/bundle.md already, as minor, with a point that the proposal here misses: `tests/packages.rs` and `examples/pack.rs` make every kind of an app that has a file, so an error would break both. The same would hit everybody who makes all kinds at once.

**Correction.** Best: write the files into the result folder next to the .exe, once for all processors, and count them in `parts` and `size`. But `out` is shared with the other packages and may hold a file with the same name, so use a folder `{command}-{version}-x64/` with the program and the files when there are files, and the single .exe when there are none.

Cheaper: an error that names `Kind::Msi`, and an app without files for this kind in the test and in the example. At the least: the README's table and the comment of `Kind::Exe` say it.

Test: with a file, either the program and the file with its content are in the result and `size` is the sum of both, or `Error::Invalid` for `files` comes. Never Ok without the file.

### Many files: AppImage refuses about 1,820 in one folder, the .msi panics, the .apk is broken above 65,535

Minor. crates/mosaic_bundle/src/linux/squashfs.rs:114, src/windows/msi.rs:200-206, src/zip.rs:40 and :96, src/app.rs:341

Seen, with one correction: the limit of the AppImage is the size of a folder's list, 65,532 bytes, so it depends on the length of the names. With names of 10 letters, 3,600 files work and 3,700 don't. The .msi works with 16,300 files and panics with 17,000, in both ways of compiling. The .apk with 66,000 files says Ok, its end record says 470, and apksigner says `Missing META-INF/MANIFEST.MF`. The check of names took 0.1, 0.4 and 1.3 s of processor time for 4,000, 8,000 and 16,000 files. .dmg and .deb are right with 17,000 files.

Minor: only the .apk above 65,535 gives a broken package. The AppImage has an error, and folders help. The .msi and the .apk are in findings/bundle.md already; the AppImage is new.

**Correction.** Tried: with the extended folder in squashfs.rs an AppImage with 5,000 files in one folder is right. unsquashfs, the kernel's own mount and the AppImage itself through FUSE all list 5,000 files and read the last one. Exactly, when `size + 3` doesn't fit into 16 bits: kind 8 instead of 1, then links u32, size u32, start of the piece u32, parent u32, 0 as u16 (no index), place in the piece u16, 0xffffffff as u32 (no attributes).

MSI: `number` returns `Option`. References of 3 bytes aren't worth it, because `i16::try_from(files.len())` stops at 32,767 anyway.

ZIP: the most is 65,534 and not 65,535, because 0xffff in this field points to ZIP64 (APPNOTE, 4.4.1.4), and the signature adds three files. The error has to speak of the number of files, not of their size.

Names: a map of keys instead of comparing all pairs. Tried: 16,000 files in 0.02 s.

Tests: (a) squashfs with 5,000 names in one folder, read back by unsquashfs where it is installed, and without it: the inode of the folder has kind 8 and the right size; a folder of 65,532 bytes still has kind 1 and one more byte gives kind 8; (b) `Texts` alone: 65,535 texts get numbers, the next gives `None`, also without overflow checks; (c) `Zip` alone: 65,534 entries finish, 65,535 don't, for `finish` and for the signature.

### The program that starts an AppImage is taken as it is: a cut download gives an AppImage that crashes, and without HOME it comes from /tmp/mosaic (not so, see below)

Minor. crates/mosaic_bundle/src/linux/mod.rs:324-348, src/lib.rs:123-135

Not so any more. The reader saw the crate before commit 7a4d455, which has added src/linux/runtime.rs. Tried with today's state: the first third of runtime-x86_64 gives `isn't the start of an AppImage that Mosaic knows. Without that file, Mosaic gets the right one`, and nothing is made. A changed file in $TMPDIR/mosaic, without HOME, is refused in the same way. The hashes there are the two of the report, and the file that `curl` got today has the one for x86_64. I couldn't compare them with a list of the project.

What is left is the test key: without HOME a key that somebody has put into $TMPDIR/mosaic still signs the .apk, seen with a key of mine. That is a finding of its own in findings/bundle.md, under Android.

**Correction.** Nothing to do for the AppImage. A cheap addition: a test that a cut and a changed runtime are refused, if there is none, and one that the file is complete: the hash is the check, so a file that is cut by one byte has to give the error.

For the key: as in findings/bundle.md, `cache()` without `temp_dir()`, and an error that asks for HOME or XDG_CACHE_HOME. The test runs in a process without both, with a key in $TMPDIR/mosaic: the .apk is an error.

### SVG icons with parts that aren't supported become empty icons without a word

Serious. crates/mosaic_bundle/src/icon.rs:19

Seen: an SVG with only `<text>`, `<image>` (outside or as data), an outside `<use>`, `<foreignObject>`, or nothing: Ok for .deb and .apk, and every pixel of the 256-pixel icon is transparent. A blue square with white text gives a plain blue square: the likelier case, and it looks as if all were well. PNGs of 1 x 1 and 16 x 16 are enlarged. mosaic_image says itself that text, filters, patterns, markers and pictures inside are left out, but nobody tells the developer.

The last part of the correction isn't a mistake that I can prove: that the .deb ships the SVG as it is. It is the developer's own file, and programs that draw icons don't run scripts in it.

**Correction.** 1. At once, and small: in `Icon::new`, draw it with 48 pixels and refuse it when no pixel has alpha above 0: `icon can't be used: nothing in it can be seen`. This covers every case in the report, for PNG too.
2. A function in mosaic_image, such as `svg::left_out(bytes) -> Vec<String>`, with the names of elements that were met while drawing and not drawn. Only drawn places count, so nothing in `<defs>` that isn't used, and not `<title>`, `<desc>`, `<metadata>` or the elements of editors.
3. Error for `text`, `image`, `foreignObject`, and for `use` that finds nothing: `icon has <text>, which isn't drawn. Turn it into paths, or use a PNG with 1024 x 1024`. For `filter`, `pattern` and `marker` better a warning, because many exports have a soft shadow, and the icon is good without it.
4. A PNG below 512 x 512 is a warning too. There is no way for warnings yet: see the finding about the interface.
5. Leave out the cleaning of the SVG.

Tests: each of the six drawings and an SVG with nothing give `Error::Invalid` for `icon`; a square with `<text>` gives the error that names `<text>`; a drawing with `<title>`, `<metadata>` and an unused `<text>` in `<defs>` passes; branding/logo.svg passes; a fully transparent PNG is refused.

### Long names and texts aren't limited: packages that can't be unpacked, and a broken version resource

Minor. crates/mosaic_bundle/src/app.rs:328, src/linux/squashfs.rs:101, src/windows/pe.rs:401 and :412

Seen: a file name of 256 bytes and 50 folders of 100 letters: .deb and AppImage say Ok, dpkg-deb and unsquashfs fail. Wine doesn't install either .msi. With the long name, the .dmg blames `files`. A copyright of 40,000 signs: the version resource has LegalCopyright and garbage, no ProductName. It begins earlier than reported: at 32,600 signs only CompanyName and FileDescription are left, at 30,000 all is well.

The .dmg accepts the path of 5,050 bytes, although macOS takes at most 1,024 for a whole path.

**Correction.** As proposed, with other numbers for paths and names:
- Each part: at most 255 bytes in UTF-8. Then it also has at most 255 UTF-16 units. HFS+ counts the units of the taken-apart form, which can be more: `hfs.rs` checks that already, but should name the file instead of only `files`.
- `name` and `command`: at most 200 bytes. The longest additions are `-65535.65535.65535.dmg` with 22 bytes and `-65535.65535.65535-aarch64.AppImage` with 35.
- A whole path: at most 800 bytes. 1,000 is too much, because macOS counts `/Applications/<name>.app/Contents/Resources/` too.
- Windows allows 260 signs for a whole path by default, with `C:\Program Files\<name>\` in it. mosaic_package has a limit of 160 bytes for this reason. An error for .msi only, when all of it is above 259, would be right. Wine installs a path of 300 signs, so I couldn't see this fail.
- 1,000 signs each for name, publisher, summary and copyright are fine: the resource then has about 10 kB of 64.
- `block` returns `Option` through `u16::try_from`.

Tests: a part of 255 bytes passes in every kind and can be unpacked by dpkg-deb, one of 256 is refused; a path of 800 and 801 bytes; a copyright of 1,000 signs with ProductVersion still in the .exe, one of 1,001 is refused; `version` with a text of 40,000 signs, called directly, gives `None`.

### debian_depends and MIME types are checked too loosely

Minor. crates/mosaic_bundle/src/app.rs:346 and :302-310

Seen: `!!! ???`, `bar; rm`, `foo (>= x y)` and `foo [amd64]` go into the .deb, and dpkg refuses it with `'Depends' field, invalid package name` or a syntax error. `foo (>= 1.0)`, `foo | bar` and `foo:any` are taken. The MIME type `../..`: update-mime-database wrote `usr/share/...xml`, outside of `usr/share/mime`. `/a//b/` stops it with `Invalid MIME-type '/a//b/'` for that entry.

The MIME type is written by the developer, so this isn't an attack, only a file that no package removes.

**Correction.** Right. Exactly:
- Depends: split at `|`, and each one is `name[:arch] [(op version)]`. Name: `[a-z0-9][a-z0-9+.-]+`; arch: `any`, `native` or a word of `[a-z0-9-]`; op one of `<<`, `<=`, `=`, `>=`, `>>`; version: begins with a letter or digit, and then `[A-Za-z0-9.+~:-]*`. Refuse `[amd64]` and `<…>`, which only source packages may have. Name the entry in the error.
- Another finding in bundle.md gives entries the form `library.so.1=package`. Cut that part off before this check.
- MIME: exactly one `/`, each part 1 to 127 signs, the first a letter or digit, the others as now or `!#$&^` (RFC 6838, 4.2). Write `split_once('/')` and refuse a second `/` instead of filtering empty parts.

Tests: the eight entries above, each with its result; `../..`, `/a//b/`, `a/b/c`, `a/`, `.a/b` refused; `application/vnd.example.todo+json` and `image/svg+xml` pass. Where dpkg is installed, `dpkg --no-act` with a folder of its own takes the .deb with every entry that passes.

### Permissions and file types given twice, and empty reasons, go into the packages

Minor. crates/mosaic_bundle/src/macos/mod.rs:146-169, src/windows/msi.rs:516, src/app.rs:235

Seen: `NSCameraUsageDescription` stands twice, and Python's reader takes the second. An empty reason gives an empty text. A line break in a reason goes into the file as it is, which is harmless. Two types with the ending `hello`: UTTypeIdentifier `org.example.hello.hello` twice, and the Registry table has 12 rows where 6 have the same place. In Wine it installs, and the second one wins without a word.

**Correction.** The check is right, but as proposed it would break working apps: `Permission::Internet` and `Permission::Notifications` have no text on any system, and examples/pack.rs gives an empty one for Internet. So ask for a reason only for the seven that have a key in Info.plist: camera, microphone, location, photos, contacts, calendars, Bluetooth.

- Refuse a permission that is given twice.
- A reason has to have something besides white space, and no control characters but a line break.
- An ending may stand only once in all types, without regard to case, also inside of one type.
- The same for schemes.
- Leave `Dict::set` as it is. The lists of files in the signature also use it, and looking for each key there would take the square of the number of files. The check in `App::check` is enough.

Tests: camera twice, camera with an empty reason and with a blank, `hello` in two types, `hello` and `HELLO` in one: refused, each with its field. Internet and Notifications with an empty reason pass, and examples/pack.rs still works.

### A file type whose name begins with # becomes a number in the registry

Minor. crates/mosaic_bundle/src/windows/msi.rs:416 and :518

Seen in Wine 9: `#1 List` gives `REG_DWORD 0x1`. Microsoft, `Registry Table`: `#` is an integer, `#x` hexadecimal, `#%` can be expanded, and with two or more `the first # is ignored and value is interpreted and stored as a string`.

The same finding, tried by another reader with the same result, is in findings/bundle.md already.

**Correction.** Right as proposed, and tried by the other reader. `kind.name` is the only text from outside that can stand at the beginning of a value today. If the capabilities for schemes come (see the finding about mailto), ApplicationName and ApplicationDescription are two more, so make a function `registry_text` that calls `formatted` and puts the `#` in front, and use it for all three.

Test: in the Registry table, `#1 List` stands as `##1 List`, `#%PATH%` as `##%PATH%`, and `No. #1` is unchanged. In Wine, `reg query` says REG_SZ and `#1 List`.

### Helper programs among the files lose the right to be run, and folders of the .app depend on umask

Minor. crates/mosaic_bundle/src/tree.rs:18-20 and :59-63

Seen: a script with mode 755 is `-rw-r--r--` in the .deb, in the AppImage and in the .app. With umask 077, Hello.app and all folders in it have 700, while the files have 755 and 644; the iOS project too. The .deb, the .dmg and the AppImage don't depend on umask inside.

The first half is in findings/bundle.md already. The second one is new.

**Correction.** By the content is the best way, because Windows has no such right, and the package has to be the same everywhere. But not simply `begins with ELF`: libraries that an app brings along are ELF too, and Debian's Policy 8.1 wants them without the right to be run. lintian has `shared-library-is-executable` for it, as an error. So:
- ELF: a program is what has a starter (segment of the kind 3) or the type 2, as `program::elf` decides already;
- Mach-O: type 2, for one processor and for several at once (`cafebabe`);
- `#!` at the beginning.
Use `Tree::program` for those in macos/mod.rs and linux/mod.rs. Say in the README that a helper on macOS has to be signed by itself before the app can be notarized.

Folders: after `create_dir` set 755 on Unix, also for the first one. Then the files that `crate::write` makes should have 644 too; with umask 077 the .deb itself is 600 now.

Tests: a script, a small ELF program, an ELF library and a text give 755, 755, 644 and 644 in the .app and in `dpkg-deb -c`, whatever mode the source has. A folder made by `Tree::write` has 755. The umask can't be changed in a test without unsafe code, so run that one as another process through `sh -c 'umask 077; …'`.

### What `mosaic build` lacks in the interface

Minor. crates/mosaic_bundle/src/app.rs:235, src/lib.rs:123-190

The messages are seen: `out` is a file: `afile: File exists (os error 17)`. `.a`: `isn't a path that every system allows`. A PNG with only its header: `neither SVG nor PNG`. The name U+00A0: the .deb is made, the .desktop file has no Name (desktop-file-validate: `required key "Name"` is not present), and the app is called ` .app`. That one is a real mistake.

The rest is what the interface lacks, true by the code: `check` is `pub(crate)` and stops at the first mistake, and nothing reports progress. 100 MB of random data took 58 s here on a very busy machine, 4.4 s of them processor time, so on a free computer that is seconds.

That the test key was used can be seen from outside already: `matches!(options.signing, Signing::Test(_))`, as findings/bundle.md says.

**Correction.** In this order:
1. Name: refuse one in which every sign is white space or invisible: `char::is_whitespace`, control characters, U+00AD, U+115F, U+1160, U+200B to U+200F, U+2060 to U+2064, U+2800, U+3164, U+FEFF, U+FFA0. The same for the publisher and the names of types when they aren't empty, and `file_name()` should trim white space of every kind.
2. `pub fn check(&self, kinds: &[Kind]) -> Vec<Error>`. Move the rules that single kinds have now into it, so that they come before minutes of compiling: the version above 255 for .msi, the empty address and the short command for .deb. It can't know about files that are missing, unless it looks at `File::path`; do that too, without reading the content.
3. `Package::warnings: Vec<String>` for what isn't an error: a small PNG, a filter in the icon.
4. Messages: why a path is refused (begins with a dot, has `:`, ends with a space), `out` is a file and not a folder, and a PNG that is damaged.
5. Progress last, if at all: `Options` derives Clone and Debug, which a function in it breaks. A line before each package in the command does the same for nearly all apps.

Tests: the names U+00A0, U+200B and U+3164 are refused, `予定` passes; an app with three mistakes gives three errors; version 256.0 is an error for [Msi] and none for [Deb]; each of the four messages names its reason.
