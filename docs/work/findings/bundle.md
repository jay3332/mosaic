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

## Still being read

Android, and names and keys of apps, Linux, What an app gives, and the interface.
