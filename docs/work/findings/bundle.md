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

## Still being read

What an app gives, and the interface.
