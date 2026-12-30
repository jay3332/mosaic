//! Makes packages of every kind on whatever system the tests run, and lets the tools of that system look at its own.

#[path = "../../../ci/left_out.rs"]
mod left_out;

use mosaic_bundle::*;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A folder that is gone after the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let path =
            std::env::temp_dir().join(format!("mosaic-bundle-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    fn file(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::write(&path, data).unwrap();
        path
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn put(data: &mut [u8], at: usize, bytes: &[u8]) {
    data[at..at + bytes.len()].copy_from_slice(bytes);
}

fn words(data: &mut [u8], at: usize, words: &[u32]) {
    for (i, word) in words.iter().enumerate() {
        put(data, at + i * 4, &word.to_le_bytes());
    }
}

/// The header of a program for Apple's systems with two segments and the version of the system that it wants.
fn mach_o(processor: u32, platform: u32) -> Vec<u8> {
    mach_o_since(processor, platform, (13, 0))
}

fn mach_o_since(processor: u32, platform: u32, (major, minor): (u32, u32)) -> Vec<u8> {
    let mut data = vec![7; 0x1100];
    data[..0x400].fill(0);
    words(
        &mut data,
        0,
        &[0xfeed_facf, processor, 0, 2, 3, 72 * 2 + 24],
    );
    for (at, name, start, size) in [
        (32, &b"__TEXT"[..], 0, 0x1000),
        (104, b"__LINKEDIT", 0x1000, 0x100),
    ] {
        words(&mut data, at, &[0x19, 72]);
        put(&mut data, at + 8, name);
        words(&mut data, at + 24, &[start, 1, 0x1000, 0, start, 0, size]);
    }
    words(
        &mut data,
        176,
        &[0x32, 24, platform, major << 16 | minor << 8, 26 << 16],
    );
    data
}

/// The header of a program for Windows with one section.
fn pe() -> Vec<u8> {
    let mut data = vec![0; 0x400];
    put(&mut data, 0, b"MZ");
    words(&mut data, 0x3c, &[0x40]);
    put(&mut data, 0x40, b"PE\0\0\x64\x86\x01\0");
    data[0x54] = 240;
    let optional = 0x58;
    put(&mut data, optional, &[0x0b, 2]);
    for (at, word) in [
        (32, 0x1000),
        (36, 0x200),
        (56, 0x2000),
        (60, 0x200),
        (108, 16),
    ] {
        words(&mut data, optional + at, &[word]);
    }
    put(&mut data, optional + 240, b".text");
    words(&mut data, optional + 248, &[0x100, 0x1000, 0x200, 0x200]);
    data
}

/// The header of a program for Linux, or of a library for Android.
fn elf(is_android: bool) -> Vec<u8> {
    let mut data = vec![0; 0x400];
    put(&mut data, 0, b"\x7fELF\x02\x01\x01");
    put(&mut data, 16, &[if is_android { 3 } else { 2 }, 0, 183, 0]);
    words(&mut data, 32, &[64]);
    words(&mut data, 40, &[0x400]);
    put(&mut data, 54, &[56, 0, if is_android { 2 } else { 1 }, 0]);
    words(
        &mut data,
        64,
        &[1, 5, 0, 0, 0, 0, 0, 0, 0x400, 0, 0x400, 0, 0x4000],
    );
    if is_android {
        words(&mut data, 120, &[4, 4, 0x200, 0, 0x200, 0, 0, 0, 20]);
        words(&mut data, 0x200, &[8, 4, 1]);
        put(&mut data, 0x20c, b"Android\0");
    }
    data
}

const ICON: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 8 8"><circle cx="4" cy="4" r="4" fill="#26f"/></svg>"##;

fn camera() -> Permission {
    Permission::Ask(mosaic_base::Ask::of_service("camera").unwrap())
}

fn app(folder: &Folder) -> App {
    App {
        summary: "Says hello".into(),
        publisher: "Example".into(),
        email: "hello@example.com".into(),
        icon: Some(ICON.into()),
        license: "Everyone may use this.".into(),
        notices: "Parts are by others.".into(),
        file_types: vec![FileType {
            name: "Greeting".into(),
            extensions: vec!["hello".into()],
            mime: "application/x-hello".into(),
            is_own: true,
            identifier: String::new(),
        }],
        permissions: vec![(camera(), "To see you.".into())],
        languages: vec!["en".into(), "de".into()],
        reasons: vec![("de".into(), camera(), "Um dich zu sehen.".into())],
        files: vec![
            File {
                name: "data/grüße für Vie\u{ea}\u{323}t.txt".into(),
                path: folder.file("greeting", b"Hello!"),
            },
            File {
                name: "tools/helper".into(),
                path: folder.file("helper", b"#!/bin/sh\necho Hello!\n"),
            },
        ],
        ..App::new("Hellö & <Co>", "org.example.hello", "1.2.3")
    }
}

/// An app that goes into this kind of package: an `.exe` is only the program.
fn fitting(app: App, kind: Kind) -> App {
    match kind {
        Kind::Exe => App {
            files: Vec::new(),
            ..app
        },
        _ => app,
    }
}

/// Signs with nothing that the environment names, and doesn't need Java.
fn options(folder: &Folder) -> Options {
    Options {
        signing: Signing::Test(folder.0.join("key.pem")),
        mac_identity: None,
        notary_profile: None,
        windows_certificate: None,
        windows_dlib: None,
        windows_metadata: None,
        windows_timestamp: None,
        appimage_runtimes: folder.0.clone(),
        offline: false,
        android_dex: Some(folder.file("classes.dex", b"dex\n035\0")),
        ..Options::default()
    }
}

/// A program for every system.
fn programs(folder: &Folder) -> Vec<Program> {
    let all = [
        ("mac-arm", mach_o(0x0100_000c, 1)),
        ("mac-intel", mach_o(0x0100_0007, 1)),
        ("phone", mach_o(0x0100_000c, 2)),
        ("simulator", mach_o(0x0100_000c, 7)),
        ("windows.exe", pe()),
        ("linux", elf(false)),
        ("libandroid.so", elf(true)),
    ];
    let read = |(name, data): (&str, Vec<u8>)| Program::read(&folder.file(name, &data)).unwrap();
    all.into_iter().map(read).collect()
}

/// All files below a path, or the path itself.
fn paths(path: &Path) -> Vec<PathBuf> {
    if path.is_file() {
        return vec![path.to_owned()];
    }
    let entries = std::fs::read_dir(path).unwrap();
    let mut all: Vec<_> = entries.flat_map(|e| paths(&e.unwrap().path())).collect();
    all.sort();
    all
}

/// Their names and what is in them.
fn read_all(path: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let read = |path: PathBuf| {
        (
            path.file_name().unwrap().into(),
            std::fs::read(path).unwrap(),
        )
    };
    paths(path).into_iter().map(read).collect()
}

fn contains(data: &[u8], text: &[u8]) -> bool {
    data.windows(text.len()).any(|w| w == text)
}

#[test]
fn every_kind_can_be_made_on_every_system() {
    let folder = Folder::new("all");
    let programs = programs(&folder);
    let (app, options) = (app(&folder), options(&folder));
    for kind in Kind::ALL {
        // It begins with a program that has to be downloaded.
        if kind == Kind::AppImage {
            continue;
        }
        let app = fitting(app.clone(), kind);
        let make = |to: &str| bundle(&app, &programs, kind, &options, &folder.0.join(to)).unwrap();
        let (one, two) = (make("one"), make("two"));
        assert_eq!(one.len(), 1, "{kind:?}");
        let (one, two) = (&one[0], &two[0]);
        let files = read_all(&one.path);
        let size: usize = files.iter().map(|(_, data)| data.len()).sum();
        assert_eq!(one.size, size as u64, "{kind:?}");
        assert!(!one.parts.is_empty(), "{kind:?}");
        // The same input gives the same package.
        assert!(files == read_all(&two.path), "{kind:?}");
        // Where nothing is compressed, the licenses can be seen.
        if matches!(kind, Kind::MacApp | Kind::Exe | Kind::IosProject) {
            let has = |text: &[u8]| files.iter().any(|(_, data)| contains(data, text));
            assert!(has(b"Everyone may use this."), "{kind:?}");
            assert!(has(b"Parts are by others."), "{kind:?}");
        }
    }
}

#[test]
fn packages_for_apple_say_the_oldest_system() {
    let folder = Folder::new("oldest");
    let app = App {
        icon: None,
        ..app(&folder)
    };
    let options = options(&folder);
    let says = |kind, programs: &[(u32, u32, (u32, u32))], text: &str| {
        let read = |(i, (processor, platform, version)): (usize, &(u32, u32, _))| {
            let data = mach_o_since(0x0100_0000 | processor, *platform, *version);
            Program::read(&folder.file(&format!("program-{i}"), &data)).unwrap()
        };
        let programs: Vec<Program> = programs.iter().enumerate().map(read).collect();
        let made = bundle(&app, &programs, kind, &options, &folder.0).unwrap();
        let files = read_all(&made[0].path);
        let has = files
            .iter()
            .any(|(_, data)| contains(data, text.as_bytes()));
        assert!(has, "{text}");
    };
    let (intel, apple) = (7, 12);
    let mac = |programs: &[_], version| {
        let text = format!("<key>LSMinimumSystemVersion</key>\n\t<string>{version}<");
        says(Kind::MacApp, programs, &text);
    };
    mac(&[(intel, 1, (10, 12))], "11.0");
    mac(&[(intel, 1, (10, 12)), (apple, 1, (11, 0))], "11.0");
    mac(&[(intel, 1, (12, 3)), (apple, 1, (11, 0))], "12.3");
    let phone = |programs: &[_], version| {
        let text = format!("IPHONEOS_DEPLOYMENT_TARGET = {version};");
        says(Kind::IosProject, programs, &text);
    };
    phone(&[(apple, 2, (10, 0))], "14.0");
    phone(&[(apple, 2, (15, 0)), (apple, 7, (16, 0))], "15.0");
    phone(&[(apple, 7, (16, 0))], "16.0");
}

#[test]
fn only_the_same_app_is_replaced() {
    let folder = Folder::new("replaced");
    let (one, options) = (app(&folder), options(&folder));
    let programs = programs(&folder);
    let out = folder.0.join("out");
    let make = |app: &App| bundle(app, &programs, Kind::MacApp, &options, &out);
    let made = make(&one).unwrap();
    let before = read_all(&out);
    let other = App {
        id: "org.example.hello2".into(),
        ..one.clone()
    };
    let why = make(&other).unwrap_err().to_string();
    assert!(why.contains("org.example.hello2"), "{why}");
    assert!(read_all(&out) == before);
    let newer = App {
        version: "2".into(),
        ..one
    };
    make(&newer).unwrap();
    let info = std::fs::read(made[0].path.join("Contents/Info.plist")).unwrap();
    assert!(contains(&info, b"<string>2</string>"));
    assert!(contains(&info, b"<string>To see you.</string>"));
    let german = made[0]
        .path
        .join("Contents/Resources/de.lproj/InfoPlist.strings");
    let german = std::fs::read(german).unwrap();
    assert!(contains(&german, b"<key>NSCameraUsageDescription</key>"));
    assert!(contains(&german, b"<string>Um dich zu sehen.</string>"));
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 1);
}

#[test]
fn an_exe_does_not_leave_out_files_silently() {
    let folder = Folder::new("files");
    let (app, options, programs) = (app(&folder), options(&folder), programs(&folder));
    let made = bundle(&app, &programs, Kind::Exe, &options, &folder.0);
    assert!(matches!(made, Err(Error::Invalid { field: "files", .. })));
}

#[test]
fn where_files_come_from_does_not_matter() {
    let folder = Folder::new("places");
    let options = options(&folder);
    let program = Program::read(&folder.file("program", &pe())).unwrap();
    let make = |place: &str, name: &str, data: &[u8]| {
        std::fs::create_dir_all(folder.0.join(place)).unwrap();
        let app = App {
            files: vec![File {
                name: name.into(),
                path: folder.file(&format!("{place}/x"), data),
            }],
            ..App::new("A", "org.example.a", "1")
        };
        let programs = std::slice::from_ref(&program);
        let made = bundle(&app, programs, Kind::Msi, &options, &folder.0).unwrap();
        std::fs::read(&made[0].path).unwrap()
    };
    let one = make("one", "a.txt", b"a");
    assert!(one == make("two", "a.txt", b"a"));
    let code = |data: &[u8]| {
        let at = data.windows(12).position(|w| w == b"ProductCode{").unwrap();
        data[at + 11..at + 49].to_vec()
    };
    assert_ne!(code(&one), code(&make("one", "a.txt", b"b")));
    assert_ne!(code(&one), code(&make("one", "b.txt", b"a")));
}

#[test]
fn nothing_unknown_begins_an_appimage() {
    let folder = Folder::new("unknown");
    let (app, options, programs) = (app(&folder), options(&folder), programs(&folder));
    let mut like_one = elf(false);
    put(&mut like_one, 8, b"AI\x02");
    for start in [elf(false), like_one] {
        let there = folder.file("runtime-aarch64", &start);
        let made = bundle(&app, &programs, Kind::AppImage, &options, &folder.0);
        assert!(matches!(made, Err(Error::Program { path, .. }) if path == there));
        let is_image = |p: &PathBuf| p.extension().is_some_and(|e| e == "AppImage");
        assert!(!paths(&folder.0).iter().any(is_image));
    }
}

#[test]
#[ignore = "goes online"]
fn an_appimage_gets_its_start() {
    let folder = Folder::new("online");
    let (app, options, programs) = (app(&folder), options(&folder), programs(&folder));
    let make = || bundle(&app, &programs, Kind::AppImage, &options, &folder.0).unwrap();
    let (one, start) = (make(), folder.0.join("runtime-aarch64"));
    let data = std::fs::read(&one[0].path).unwrap();
    assert!(data.starts_with(&std::fs::read(&start).unwrap()));
    let time = || std::fs::metadata(&start).unwrap().modified().unwrap();
    let before = time();
    assert_eq!(make(), one);
    assert_eq!(time(), before);
}

#[test]
fn a_missing_program_is_an_error() {
    let folder = Folder::new("missing");
    let made = bundle(&app(&folder), &[], Kind::Dmg, &options(&folder), &folder.0);
    assert!(matches!(made, Err(Error::NoProgram(System::MacOs))));
}

#[test]
fn damaged_programs_are_errors() {
    let folder = Folder::new("damaged");
    let (app, options) = (app(&folder), options(&folder));
    let app = App {
        icon: None,
        files: Vec::new(),
        ..app
    };
    let make = |data: &[u8], kind| {
        let program = Program::read(&folder.file("program", data))?;
        bundle(&app, &[program], kind, &options, &folder.0)
    };
    let mut random = 1u32;
    let mut next = |below: usize| {
        random ^= random << 13;
        random ^= random >> 17;
        random ^= random << 5;
        random as usize % below
    };
    for (whole, kind) in [
        (mach_o(0x0100_000c, 1), Kind::MacApp),
        (pe(), Kind::Exe),
        (elf(false), Kind::Deb),
        (elf(true), Kind::Apk),
    ] {
        make(&whole, kind).unwrap();
        for length in (0..whole.len()).filter(|l| *l < 600 || l % 97 == 0) {
            let read = Program::read(&folder.file("program", &whole[..length]));
            assert!(
                matches!(read, Err(Error::Program { .. })),
                "{kind:?} {length}"
            );
        }
        // Whatever comes out, it comes soon.
        let count = if kind == Kind::Apk { 100 } else { 1500 };
        for _ in 0..count {
            let mut data = whole.clone();
            for _ in 0..1 + next(3) {
                let value = [0, 1, 0x7f, 0x80, 0xff, next(256) as u8][next(6)];
                let (at, length) = (next(0x260), 1 + next(8));
                data[at..at + length].fill(value);
            }
            let _ = make(&data, kind);
        }
    }
    let changed = |mut data: Vec<u8>, changes: &[(usize, u32)]| {
        changes.iter().for_each(|c| words(&mut data, c.0, &[c.1]));
        data
    };
    let mac = || mach_o(0x0100_000c, 1);
    for (data, kind) in [
        (changed(mac(), &[(16, u32::MAX), (36, 0)]), Kind::MacApp),
        (changed(mac(), &[(16, u32::MAX)]), Kind::MacApp),
        (changed(pe(), &[(0x58 + 240 + 8, 0xffff_fff0)]), Kind::Exe),
        (changed(pe(), &[(0x58 + 36, 1 << 31)]), Kind::Exe),
    ] {
        assert!(matches!(make(&data, kind), Err(Error::Program { .. })));
    }
}

#[test]
fn processors_with_two_kinds_of_programs() {
    let folder = Folder::new("processors");
    let read = |data: &[u8]| Program::read(&folder.file("program", data));
    let arm = |is_android: bool, flags: u32| {
        let mut data = vec![0; 0x200];
        put(&mut data, 0, b"\x7fELF\x01\x01\x01");
        put(&mut data, 16, &[if is_android { 3 } else { 2 }, 0, 40, 0]);
        words(&mut data, 28, &[52, 0, flags]);
        put(&mut data, 42, &[32, 0, is_android.into(), 0]);
        words(&mut data, 52, &[4, 0x100, 0x100, 0, 20, 0, 0, 4]);
        put(&mut data, 0x100, b"\x08\0\0\0\x04\0\0\0\x01\0\0\0Android\0");
        data
    };
    for flags in [0x0500_0400, 0x0500_0002] {
        let program = read(&arm(false, flags)).unwrap();
        assert_eq!((program.system, program.arch), (System::Linux, Arch::Arm));
    }
    let soft = 0x0500_0200;
    let error = read(&arm(false, soft)).unwrap_err().to_string();
    assert!(error.contains("armhf"), "{error}");
    let program = read(&arm(true, soft)).unwrap();
    assert_eq!((program.system, program.arch), (System::Android, Arch::Arm));
    // x86-64 with short addresses.
    let mut data = arm(false, 0);
    data[18] = 62;
    assert!(matches!(read(&data), Err(Error::Program { .. })));
}

#[test]
fn signatures_of_others_are_not_lost_silently() {
    let folder = Folder::new("signed-before");
    let app = App {
        icon: None,
        ..app(&folder)
    };
    let options = options(&folder);
    let make = |data: &[u8], kind| {
        let program = Program::read(&folder.file("program", data)).unwrap();
        let app = fitting(app.clone(), kind);
        bundle(&app, &[program], kind, &options, &folder.0)
    };
    let made = make(&mach_o(0x0100_000c, 1), Kind::MacApp).unwrap();
    let program = made[0].path.join("Contents/MacOS").join(&app.command);
    let mut data = std::fs::read(program).unwrap();
    make(&data, Kind::Dmg).unwrap();
    let is_refused = |data: &[u8], kind, name: &str| match make(data, kind) {
        Err(Error::Program { why, .. }) => assert!(why.contains(name), "{why}"),
        other => panic!("{other:?}"),
    };
    let more = [&data[..], &[1; 100]].concat();
    for kind in [Kind::MacApp, Kind::Dmg] {
        is_refused(&more, kind, "behind its signature");
    }
    // The flag that there is no identity.
    let start = [0xfa, 0xde, 0x0c, 0x02];
    let at = data.windows(4).position(|w| w == start).unwrap();
    assert_eq!(data[at + 12..at + 16], [0, 0, 0, 2]);
    data[at + 15] = 0;
    for kind in [Kind::MacApp, Kind::Dmg] {
        is_refused(&data, kind, "MOSAIC_MACOS_IDENTITY");
    }

    let mut data = pe();
    words(&mut data, 0x58 + 112 + 32, &[0x400, 8]);
    data.extend([8, 0, 0, 0, 0, 2, 2, 0]);
    for kind in [Kind::Exe, Kind::Msi] {
        is_refused(&data, kind, "MOSAIC_WINDOWS_CERTIFICATE");
    }
}

/// Runs a tool that belongs to the system. `false` when it isn't there.
#[allow(dead_code)]
fn check(command: &mut Command) -> bool {
    match command.output() {
        Ok(output) => {
            let text = [output.stdout, output.stderr].concat();
            let text = String::from_utf8_lossy(&text);
            assert!(output.status.success(), "{command:?}: {text}");
            true
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(error) => panic!("{command:?}: {error}"),
    }
}

/// This test itself is a real program for the system on which it runs.
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
#[test]
fn the_system_accepts_its_own_packages() {
    let folder = Folder::new("own");
    let (app, options) = (app(&folder), options(&folder));
    let programs = [Program::read(&std::env::current_exe().unwrap()).unwrap()];
    let make = |kind| {
        let app = fitting(app.clone(), kind);
        let made = bundle(&app, &programs, kind, &options, &folder.0).unwrap();
        made[0].path.clone()
    };
    let lists = |program: &Path| {
        let output = Command::new(program).arg("--list").output().unwrap();
        assert!(output.status.success(), "{}", program.display());
        assert!(contains(
            &output.stdout,
            b"the_system_accepts_its_own_packages"
        ));
    };
    // The programs among all files below a folder, by their rights.
    #[cfg(unix)]
    let can_run = |folder: &Path| {
        use std::os::unix::fs::PermissionsExt;
        let is_program = |path: &PathBuf| path.metadata().unwrap().permissions().mode() & 0o111;
        let mut names = Vec::new();
        for path in paths(folder) {
            if is_program(&path) == 0o111 {
                names.push(path.file_name().unwrap().to_owned());
            }
        }
        assert_eq!(names, [app.command.as_str(), "helper"]);
    };
    if cfg!(target_os = "macos") {
        let hardened = Options {
            mac_identity: Some("-".into()),
            ..options.clone()
        };
        let verify = ["--verify", "--deep", "--strict"];
        for options in [&options, &hardened] {
            let make = |kind| bundle(&app, &programs, kind, options, &folder.0).unwrap();
            let path = &make(Kind::MacApp)[0].path;
            check(Command::new("codesign").args(verify).arg(path));
            lists(&path.join("Contents/MacOS").join(&app.command));
            let image = &make(Kind::Dmg)[0].path;
            check(Command::new("hdiutil").arg("verify").arg(image));
            let mount = folder.0.join("mount");
            std::fs::create_dir_all(&mount).unwrap();
            let mut attach = Command::new("hdiutil");
            attach.args([
                "attach",
                "-readonly",
                "-nobrowse",
                "-noautoopen",
                "-mountpoint",
            ]);
            check(attach.arg(&mount).arg(image));
            let inside = mount.join(path.file_name().unwrap());
            let signed = Command::new("codesign").args(verify).arg(&inside).output();
            let files = read_all(&inside);
            #[cfg(unix)]
            {
                can_run(path);
                can_run(&inside);
            }
            check(Command::new("hdiutil").arg("detach").arg(&mount));
            let signed = signed.unwrap();
            assert!(signed.status.success(), "{signed:?}");
            assert!(files == read_all(path));
        }
        let path = make(Kind::Dmg);
        let image = Command::new("codesign").arg("-v").arg(path).output();
        assert!(!image.unwrap().status.success());
    } else if cfg!(windows) {
        lists(&make(Kind::Exe));
        // Unpacks the files without installing them, so it needs no rights.
        let to = folder.0.join("unpacked");
        let mut target = std::ffi::OsString::from("TARGETDIR=");
        target.push(&to);
        check(
            Command::new("msiexec")
                .arg("/a")
                .arg(make(Kind::Msi))
                .arg("/qn")
                .arg(target),
        );
        let files = read_all(&to);
        assert!(files.iter().any(|(_, data)| data == b"Hello!"));
        assert!(
            files
                .iter()
                .any(|(name, _)| name.ends_with(format!("{}.exe", app.command)))
        );
    } else {
        let path = make(Kind::Deb);
        let to = folder.0.join("unpacked");
        if check(
            Command::new("dpkg-deb")
                .arg("--extract")
                .arg(&path)
                .arg(&to),
        ) {
            let files = to.join("usr/lib/org.example.hello");
            lists(&files.join(&app.command));
            #[cfg(unix)]
            can_run(&to.join("usr/lib"));
            let field = ["--field", path.to_str().unwrap(), "Depends"];
            let output = Command::new("dpkg-deb").args(field).output().unwrap();
            let depends = String::from_utf8(output.stdout).unwrap();
            assert!(depends.starts_with("libc6 (>= 2."), "{depends}");
        }
    }
}

/// Other programs that stand for those of the systems, and write down how they are called.
#[cfg(unix)]
mod stand_ins {
    use super::*;

    /// Makes a package in a process of its own, because the environment decides here. The tests below start it.
    #[test]
    #[ignore = "is started by other tests"]
    fn make_one() {
        let Ok(kind) = std::env::var("TEST_KIND") else {
            return;
        };
        let folder = Folder::new("inner");
        let kind = Kind::ALL.into_iter().find(|k| format!("{k:?}") == kind);
        let kind = kind.unwrap();
        let options = Options {
            android_dex: options(&folder).android_dex,
            ..Options::default()
        };
        let out = std::env::var_os("TEST_OUT").unwrap();
        match bundle(
            &fitting(app(&folder), kind),
            &programs(&folder),
            kind,
            &options,
            out.as_ref(),
        ) {
            Ok(_) => println!("it is made"),
            Err(error) => println!("{error}"),
        }
    }

    struct Tools(Folder);

    impl Tools {
        fn new(name: &str, tools: &[(&str, &str)]) -> Tools {
            use std::os::unix::fs::PermissionsExt;
            let folder = Folder::new(name);
            std::fs::create_dir(folder.0.join("bin")).unwrap();
            for (tool, script) in tools {
                let script = format!(
                    "#!/bin/sh\nPATH=/usr/bin:/bin\n\
                     printf '%s' '{tool}' >> \"$TEST_LOG\"; printf ' [%s]' \"$@\" >> \"$TEST_LOG\"; echo >> \"$TEST_LOG\"\n\
                     for last; do :; done\n{script}\n"
                );
                let path = folder.file(&format!("bin/{tool}"), script.as_bytes());
                std::fs::set_permissions(path, PermissionsExt::from_mode(0o755)).unwrap();
            }
            Tools(folder)
        }

        /// What the process says, and how the tools were called, without the names of temporary folders.
        fn make(&self, kind: Kind, environment: &[(&str, &str)]) -> (String, Vec<String>) {
            let folder = &self.0.0;
            let log = folder.join("log");
            let _ = std::fs::remove_file(&log);
            // With new files that only the user can read, which some have set for themselves. Packages have to be the same.
            let output = Command::new("/bin/sh")
                .args(["-c", r#"umask 077; exec "$0" "$@""#])
                .arg(std::env::current_exe().unwrap())
                .args(["--ignored", "--exact", "stand_ins::make_one", "--nocapture"])
                .env_clear()
                .env("PATH", folder.join("bin"))
                .env("HOME", folder)
                .env("TMPDIR", folder)
                .env("TEST_LOG", &log)
                .env("TEST_OUT", folder.join("out"))
                .env("TEST_KIND", format!("{kind:?}"))
                .envs(environment.iter().copied())
                .output()
                .unwrap();
            let said = String::from_utf8([output.stdout, output.stderr].concat()).unwrap();
            let calls = std::fs::read_to_string(&log).unwrap_or_default();
            let shorter = |call: &str| {
                let words =
                    call.split(" [")
                        .map(|word| match word.rsplit_once("/mosaic-bundle-") {
                            Some((_, rest)) => rest.split_once('/').unwrap().1,
                            None => word,
                        });
                words.collect::<Vec<_>>().join(" [")
            };
            (said, calls.lines().map(shorter).collect())
        }

        fn out(&self, name: &str) -> Vec<u8> {
            std::fs::read(self.0.0.join("out").join(name)).unwrap()
        }
    }

    #[test]
    fn others_can_open_what_is_made() {
        use std::os::unix::fs::PermissionsExt;
        fn modes(path: &Path) -> Vec<(PathBuf, u32)> {
            let mode = path.metadata().unwrap().permissions().mode() & 0o777;
            let mut all = vec![(path.to_owned(), mode)];
            if path.is_dir() {
                let inside = std::fs::read_dir(path).unwrap();
                all.extend(inside.flat_map(|e| modes(&e.unwrap().path())));
            }
            all
        }
        for kind in [Kind::MacApp, Kind::Deb, Kind::IosProject] {
            let tools = Tools::new("others", &[]);
            let (said, _) = tools.make(kind, &[]);
            assert!(said.contains("it is made"), "{said}");
            let out = tools.0.0.join("out");
            for entry in std::fs::read_dir(&out).unwrap() {
                for (path, mode) in modes(&entry.unwrap().path()) {
                    let is_program = path.ends_with("tools/helper") && kind == Kind::MacApp
                        || path.parent().unwrap().ends_with("Contents/MacOS")
                        || path.to_str().unwrap().contains("/Programs/");
                    let wanted = if path.is_dir() || is_program {
                        0o755
                    } else {
                        0o644
                    };
                    assert_eq!(mode, wanted, "{}", path.display());
                }
            }
        }
    }

    #[test]
    fn nothing_is_taken_from_a_folder_for_everybody() {
        let tools = Tools::new("nobody", &[]);
        let shared = tools.0.0.join("mosaic");
        std::fs::create_dir(&shared).unwrap();
        let (said, _) = tools.make(Kind::Apk, &[]);
        assert!(said.contains("it is made"), "{said}");
        // Somebody has put a key there.
        let home = ["Library/Application Support", ".local/share"].map(|f| tools.0.0.join(f));
        let name = "mosaic/android-test-key.pem";
        let key = home.iter().map(|h| h.join(name)).find(|k| k.exists());
        std::fs::copy(key.unwrap(), shared.join("android-test-key.pem")).unwrap();
        for kind in [Kind::Apk, Kind::Aab, Kind::AppImage] {
            let (said, _) = tools.make(kind, &[("HOME", "")]);
            assert!(said.contains("is missing. Set HOME"), "{said}");
        }
    }

    const APPLE: [(&str, &str); 3] = [
        (
            "codesign",
            r#"if [ -d "$last" ]; then echo sealed > "$last/Contents/_CodeSignature/CodeResources"; else echo sealed >> "$last"; fi"#,
        ),
        (
            "ditto",
            r#"[ -d "$5" ] || [ -d "$4" ] && echo zip > "$last""#,
        ),
        (
            "xcrun",
            r#"case "$1 $2" in
            "notarytool submit") echo "{\"id\":\"the-id\",\"message\":\"Processing complete\",\"status\":\"$TEST_STATUS\"}"; exit ${TEST_EXIT:-0};;
            "notarytool log") echo "{\"issues\": [{\"message\": \"It has no time.\"}]}";;
            "stapler staple") if [ -d "$last" ]; then echo ticket > "$last/Contents/CodeResources"; else echo ticket >> "$last"; fi;;
            esac"#,
        ),
    ];
    const IDENTITY: (&str, &str) = (
        "MOSAIC_MACOS_IDENTITY",
        "Developer ID Application: Example (0)",
    );
    const PROFILE: (&str, &str) = ("MOSAIC_MACOS_NOTARY_PROFILE", "example");
    const SIGN: &str =
        "codesign [--force] [--sign] [Developer ID Application: Example (0)] [--timestamp]";
    const SUBMIT: &str = "xcrun [notarytool] [submit] [--wait] [--output-format] [json] [--keychain-profile] [example]";

    #[test]
    fn apps_for_macos_are_signed_and_notarized() {
        let tools = Tools::new("apple", &APPLE);
        let name = "Hellö & -Co-.app";
        let app = format!("{SIGN} [--options] [runtime] [--entitlements] [rights.plist] [{name}]");
        let accepted = ("TEST_STATUS", "Accepted");

        let (said, calls) = tools.make(Kind::MacApp, &[IDENTITY]);
        assert!(
            said.contains("it is made") && said.contains("timestamp.apple.com"),
            "{said}"
        );
        assert_eq!(calls, std::slice::from_ref(&app));

        let (said, calls) = tools.make(Kind::MacApp, &[IDENTITY, PROFILE, accepted]);
        assert!(
            said.contains("it is made") && said.contains("to Apple"),
            "{said}"
        );
        let ditto = format!("ditto [-c] [-k] [--keepParent] [{name}] [app.zip]");
        let staple = |name: &str| format!("xcrun [stapler] [staple] [{name}]");
        assert_eq!(
            calls,
            [
                app.clone(),
                ditto,
                format!("{SUBMIT} [app.zip]"),
                staple(name)
            ]
        );
        assert_eq!(
            tools.out(&format!("{name}/Contents/CodeResources")),
            b"ticket\n"
        );
        let seal = tools.out(&format!("{name}/Contents/_CodeSignature/CodeResources"));
        assert_eq!(seal, b"sealed\n");

        // The image is sent as a whole.
        let (said, calls) = tools.make(Kind::Dmg, &[IDENTITY, PROFILE, accepted]);
        assert!(said.contains("it is made"), "{said}");
        let name = "Hellö & -Co--1.2.3.dmg";
        let image = format!("{SIGN} [{name}]");
        assert_eq!(
            calls,
            [app, image, format!("{SUBMIT} [{name}]"), staple(name)]
        );
        assert!(tools.out(name).ends_with(b"sealed\nticket\n"));
    }

    #[test]
    fn what_apple_refuses_is_not_a_package() {
        let tools = Tools::new("refused", &APPLE);
        for exit in ["0", "1"] {
            let invalid = ("TEST_STATUS", "Invalid");
            let environment = [IDENTITY, PROFILE, invalid, ("TEST_EXIT", exit)];
            let (said, calls) = tools.make(Kind::Dmg, &environment);
            assert!(said.contains("is `Invalid`\nIt has no time."), "{said}");
            let log = "xcrun [notarytool] [log] [the-id] [--keychain-profile] [example]";
            assert_eq!(calls.last().unwrap(), log);
        }
        let made = std::fs::read_dir(tools.0.0.join("out")).unwrap();
        assert_eq!(made.count(), 0);

        let (said, calls) = tools.make(Kind::MacApp, &[PROFILE]);
        assert!(
            said.contains("MOSAIC_MACOS_IDENTITY") && calls.is_empty(),
            "{said}"
        );
        let nothing = Tools::new("no-apple", &[]);
        let (said, _) = nothing.make(Kind::MacApp, &[IDENTITY]);
        assert!(said.contains("`codesign` is missing"), "{said}");
    }

    /// The files of an installer one after another.
    fn unpack(installer: &[u8]) -> Vec<u8> {
        let start = installer.windows(8).position(|w| w == b"MSCF\0\0\0\0");
        let cabinet = &installer[start.unwrap()..];
        let half = |at: usize| usize::from(cabinet[at]) + usize::from(cabinet[at + 1]) * 256;
        let mut at = half(36) + half(38) * 65536;
        let mut all = Vec::new();
        for _ in 0..half(40) {
            let end = at + 8 + half(at + 4);
            // After the letters `CK`.
            let piece = &cabinet[at + 10..end];
            all.extend(miniz_oxide::inflate::decompress_to_vec(piece).unwrap());
            at = end;
        }
        all
    }

    #[test]
    fn programs_for_windows_are_signed() {
        let tools = Tools::new("microsoft", &[("signtool", r#"echo sealed >> "$last""#)]);
        let name = ("MOSAIC_WINDOWS_CERTIFICATE", "Example");
        let start = "signtool [sign] [/fd] [SHA256] [/d] [Hellö & <Co>]";
        let time = |server| format!("[/tr] [{server}] [/td] [SHA256]");
        let usual = time("http://timestamp.digicert.com");
        let (said, calls) = tools.make(Kind::Msi, &[name]);
        assert!(
            said.contains("it is made") && said.contains("timestamp.digicert.com"),
            "{said}"
        );
        let call = |file| format!("{start} [/n] [Example] {usual} [{file}]");
        assert_eq!(
            calls,
            [call("hello-co.exe"), call("hello-co-1.2.3-x64.msi")]
        );
        // A certificate in a cloud.
        let library = ("MOSAIC_WINDOWS_DLIB", "sign er.dll");
        let metadata = ("MOSAIC_WINDOWS_METADATA", "data.json");
        let cloud = "[/dlib] [sign er.dll] [/dmdf] [data.json]";
        let (said, calls) = tools.make(Kind::Exe, &[library, metadata]);
        assert!(said.contains("through sign er.dll"), "{said}");
        assert_eq!(calls, [format!("{start} {cloud} {usual} [hello-co.exe]")]);
        let (_, calls) = tools.make(Kind::Exe, &[library, metadata, name]);
        let both = format!("{start} [/n] [Example] {cloud} {usual} [hello-co.exe]");
        assert_eq!(calls, [both]);
        for one in [library, metadata] {
            let (said, calls) = tools.make(Kind::Msi, &[one, name]);
            assert!(said.contains("needs both") && calls.is_empty(), "{said}");
        }

        let installer = tools.out("hello-co-1.2.3-x64.msi");
        assert!(installer.ends_with(b"sealed\n"));

        let hash = "00 11 22 33 44 55 66 77 88 99 aa bb cc dd ee ff 00 11 22 33";
        let server = ("MOSAIC_WINDOWS_TIMESTAMP", "http://time.example");
        let (_, calls) = tools.make(Kind::Exe, &[("MOSAIC_WINDOWS_CERTIFICATE", hash), server]);
        let (hash, time) = (hash.replace(' ', ""), time(server.1));
        assert_eq!(
            calls,
            [format!("{start} [/sha1] [{hash}] {time} [hello-co.exe]")]
        );
        let program = tools.out("hello-co.exe");
        assert!(program.ends_with(b"sealed\n"));
        assert!(unpack(&installer).starts_with(&program));
    }

    #[test]
    fn only_the_known_start_of_an_appimage_is_kept() {
        let tools = Tools::new("curl", &[("curl", r#"echo nonsense > "$7""#)]);
        let cache = if cfg!(target_os = "macos") {
            "Library/Caches"
        } else {
            ".cache"
        };
        let cache = tools.0.0.join(cache).join("mosaic");
        let (said, calls) = tools.make(Kind::AppImage, &[]);
        let from =
            "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-aarch64";
        assert!(
            said.contains(&format!("Gets the start of an AppImage from {from}")),
            "{said}"
        );
        assert!(said.contains("isn't the file that Mosaic knows"), "{said}");
        assert!(
            calls.len() == 1 && calls[0].ends_with(&format!("[{from}]")),
            "{calls:?}"
        );
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), 0);

        let nothing = Tools::new("no-curl", &[]);
        let (said, _) = nothing.make(Kind::AppImage, &[]);
        assert!(
            said.contains("`curl` is missing") && said.contains(from),
            "{said}"
        );
    }

    #[test]
    fn android_needs_no_tools_when_the_java_part_is_there() {
        let tools = Tools::new("android", &[]);
        for kind in [Kind::Apk, Kind::Aab] {
            let (said, _) = tools.make(kind, &[]);
            assert!(said.contains("it is made"), "{said}");
            assert!(said.contains("Signs with a test key"), "{said}");
            // Nothing cleans this folder up by itself.
            let folder = if cfg!(target_os = "macos") {
                "Library/Application Support"
            } else {
                ".local/share"
            };
            let key = tools.0.0.join(folder).join("mosaic/android-test-key.pem");
            let own = ("MOSAIC_ANDROID_KEY", key.to_str().unwrap());
            let (said, _) = tools.make(kind, &[own]);
            assert!(
                said.contains("it is made") && !said.contains("test key"),
                "{said}"
            );
        }
    }
}

/// With a certificate that is made for this and removed again, and only where nobody else uses the computer.
#[cfg(windows)]
#[test]
fn windows_reads_the_signatures() {
    if std::env::var_os("CI").is_none() {
        return left_out::left_out("others may use this computer: `CI` isn't set");
    }
    let shell = |script: &str| {
        let mut shell = Command::new("powershell");
        let output = shell.args(["-NoProfile", "-Command", script]).output();
        let output = output.unwrap();
        let text = String::from_utf8_lossy(&[output.stdout, output.stderr].concat()).into_owned();
        assert!(output.status.success(), "{text}");
        text.trim().to_owned()
    };
    let store = "Cert:\\CurrentUser\\My";
    let hash = shell(&format!(
        "(New-SelfSignedCertificate -Type CodeSigningCert -Subject 'CN=Mosaic Test' -CertStoreLocation {store} \
         -NotAfter (Get-Date).AddDays(1)).Thumbprint"
    ));
    let folder = Folder::new("signed");
    let options = Options {
        windows_certificate: Some(hash.clone()),
        ..options(&folder)
    };
    let programs = [Program::read(&std::env::current_exe().unwrap()).unwrap()];
    let made = [Kind::Exe, Kind::Msi].map(|kind| {
        bundle(
            &fitting(app(&folder), kind),
            &programs,
            kind,
            &options,
            &folder.0,
        )
    });
    shell(&format!("Remove-Item {store}\\{hash} -DeleteKey"));
    for made in made {
        let path = made.unwrap()[0].path.clone();
        let answer = shell(&format!(
            "$s = Get-AuthenticodeSignature '{}'; \"$($s.Status) $($s.SignerCertificate.Thumbprint)\"",
            path.display()
        ));
        println!("{}: {answer}", path.display());
        // Nobody trusts this certificate, but it is the right one, and the content fits.
        assert_eq!(answer, format!("UnknownError {hash}"));
    }
}

/// Installs, updates and removes two apps with the same name, only where nobody else uses the computer.
#[cfg(windows)]
#[test]
fn windows_installs_updates_and_removes() {
    if std::env::var_os("CI").is_none() {
        return left_out::left_out("others may use this computer: `CI` isn't set");
    }
    let folder = Folder::new("installed");
    let options = options(&folder);
    let programs = [Program::read(&std::env::current_exe().unwrap()).unwrap()];
    // This program again, with a version of its own.
    let library = |version: &str| {
        let app = App::new("Library", "org.example.library", version);
        let to = folder.0.join(version);
        bundle(&app, &programs, Kind::Exe, &options, &to).unwrap()[0]
            .path
            .clone()
    };
    let (new, old) = (library("3.0.0"), library("2.0.0"));
    let make = |id: &str, version: &str, library: &Path| {
        let app = App {
            files: vec![File {
                name: "lib.dll".into(),
                path: library.to_owned(),
            }],
            url_schemes: vec!["mailto".into(), "mosaic-test".into()],
            ..App::new("Mosaic Test", id, version)
        };
        let to = folder.0.join(id);
        bundle(&app, &programs, Kind::Msi, &options, &to).unwrap()[0]
            .path
            .clone()
    };
    let mut problems = Vec::new();
    let mut run = |what: &str, package: &Path| {
        let log = folder.0.join("log.txt");
        let output = Command::new("msiexec")
            .args([what.as_ref(), package.as_os_str()])
            .args(["/qn", "/norestart", "/l*v"])
            .arg(&log)
            .output()
            .unwrap();
        // UTF-16.
        let text = std::fs::read(&log).unwrap_or_default();
        let units = text.as_chunks().0.iter().map(|u| u16::from_le_bytes(*u));
        let text = String::from_utf16_lossy(&units.collect::<Vec<_>>());
        let name = package.file_name().unwrap().display();
        if !output.status.success() {
            println!("{text}");
            problems.push(format!("{what} {name}: {}", output.status));
        }
        for line in text
            .lines()
            .filter(|l| l.contains("Disallowing installation"))
        {
            problems.push(format!("{what} {name}: {line}"));
        }
    };

    let programs = PathBuf::from(std::env::var_os("ProgramFiles").unwrap());
    let place = |id: &str| programs.join(id);
    let is_there = |id: &str, name: &str| place(id).join(name).is_file();
    let read = |id: &str| std::fs::read(place(id).join("lib.dll")).unwrap_or_default();
    let (one, two) = ("org.example.one", "org.example.two");
    let mut states = Vec::new();
    let opens = |scheme: &str| {
        let key = format!("HKLM\\Software\\Classes\\{scheme}");
        let output = Command::new("reg").args(["query", &key, "/s"]).output();
        output.unwrap().stdout
    };
    let mail = opens("mailto");

    run("/i", &make(one, "1.0.0", &new));
    states.push(("installed", is_there(one, "mosaic-test.exe")));
    states.push(("mail stays as it is", opens("mailto") == mail));
    states.push(("own addresses", !opens("mosaic-test").is_empty()));
    run("/i", &make(one, "2.0.0", &new));
    states.push(("kept by an update", is_there(one, "lib.dll")));
    let last = make(one, "2.1.0", &old);
    run("/i", &last);
    let is_old = read(one) == std::fs::read(&old).unwrap();
    states.push(("replaced by an older one", is_old));

    let other = make(two, "1.0.0", &new);
    run("/i", &other);
    run("/x", &last);
    states.push(("other program", is_there(two, "mosaic-test.exe")));
    states.push(("other library", is_there(two, "lib.dll")));
    run("/x", &other);
    let is_gone = !place(one).exists() && !place(two).exists();
    states.push(("removed without a rest", is_gone));
    states.push(("mail is as before", opens("mailto") == mail));
    states.push(("own addresses are gone", opens("mosaic-test").is_empty()));

    let wrong: Vec<_> = states.iter().filter(|s| !s.1).map(|s| s.0).collect();
    assert!(
        problems.is_empty() && wrong.is_empty(),
        "{problems:#?}\nnot so: {wrong:?}"
    );
}

/// Goes online for the start of an AppImage, and only where nobody else uses the computer.
#[cfg(target_os = "linux")]
#[test]
fn linux_installs_starts_and_removes() {
    if std::env::var_os("CI").is_none() {
        return left_out::left_out("others may use this computer: `CI` isn't set");
    }
    let folder = Folder::new("installed");
    let options = options(&folder);
    let run = |command: &mut Command| {
        assert!(check(command), "{command:?} is missing");
    };
    let says = |command: &mut Command| {
        let output = command.output().unwrap();
        let text = [output.stdout, output.stderr].concat();
        (
            output.status.success(),
            String::from_utf8_lossy(&text).into_owned(),
        )
    };

    // A program with a library of its own.
    let library = folder.file("mine.c", b"int mine(void) { return 42; }");
    let source =
        b"#include <stdio.h>\nint mine(void);\nint main(void) { printf(\"works %d\\n\", mine()); }";
    let source = folder.file("main.c", source);
    let shared = folder.0.join("libmine.so");
    run(Command::new("cc")
        .args(["-shared", "-fPIC", "-Wl,-soname,libmine.so", "-o"])
        .args([&shared, &library]));
    let link = |name: &str, more: &[&str]| {
        let path = folder.0.join(name);
        run(Command::new("cc")
            .arg("-o")
            .args([&path, &source, &shared])
            .args(more));
        [Program::read(&path).unwrap()]
    };
    let program = link("found", &["-Wl,-rpath,$ORIGIN/lib"]);
    let lost = link("lost", &[]);

    let id = "org.example.mosaic-time";
    let one = folder.file("one", b"1");
    let long = format!(
        "{0}/{0}/{0}/{1}",
        "d".repeat(246),
        "e".repeat(750 - 3 * 247)
    );
    let mut names: Vec<String> = (0..9000).map(|i| format!("many/{i}")).collect();
    names.push(long.clone());
    let mut files: Vec<File> = names
        .into_iter()
        .map(|name| File {
            name,
            path: one.clone(),
        })
        .collect();
    files.push(File {
        name: "lib/libmine.so".into(),
        path: shared.clone(),
    });
    let mut app = App {
        files,
        ..App {
            command: "time".into(),
            ..App::new("Time", id, "1.0")
        }
    };
    app.email = "hello@example.com".into();
    app.icon = Some(ICON.into());
    app.file_types = vec![FileType {
        name: "Time".into(),
        extensions: vec!["mosaictime".into()],
        mime: "application/x-mosaic-time".into(),
        is_own: true,
        identifier: String::new(),
    }];
    for kind in [Kind::Deb, Kind::AppImage] {
        let why = bundle(&app, &lost, kind, &options, &folder.0).unwrap_err();
        assert!(why.to_string().contains("-rpath"), "{why}");
    }

    let there = |folder: &Path| {
        assert_eq!(
            std::fs::read_dir(folder.join("many")).unwrap().count(),
            9000
        );
        for name in ["many/0", "many/8999", &long] {
            assert_eq!(std::fs::read(folder.join(name)).unwrap(), b"1", "{name}");
        }
    };
    let place = Path::new("/usr/lib").join(id);
    let before = std::fs::read_link("/usr/bin/time").ok();
    let before = (before, std::fs::read("/usr/bin/time").ok());
    for has_console in [false, true] {
        let app = App {
            has_console,
            command: if has_console { "mosaic-time" } else { "time" }.into(),
            ..app.clone()
        };
        let deb = &bundle(&app, &program, Kind::Deb, &options, &folder.0).unwrap()[0].path;
        let apt = ["apt-get", "-y", "--no-install-recommends"];
        run(Command::new("sudo").args(apt).arg("install").arg(deb));
        there(&place);
        let command = match has_console {
            true => PathBuf::from("mosaic-time"),
            false => place.join("time"),
        };
        assert_eq!(
            says(&mut Command::new(command)),
            (true, "works 42\n".into())
        );
        let now = std::fs::read_link("/usr/bin/time").ok();
        assert!(before == (now, std::fs::read("/usr/bin/time").ok()));
        run(Command::new("sudo").args(apt).args(["remove", id]));
        assert!(!place.exists());
    }

    let made = bundle(&app, &program, Kind::AppImage, &options, &folder.0).unwrap();
    let image = &made[0];
    assert!(
        image.glibc.is_some() && image.libraries.is_empty(),
        "{image:?}"
    );
    let mut start = Command::new(&image.path);
    let (is_good, text) = says(start.arg("--appimage-extract-and-run"));
    assert!(is_good && text.ends_with("works 42\n"), "{text}");
    let mut extract = Command::new(&image.path);
    run(extract.arg("--appimage-extract").current_dir(&folder.0));
    let root = folder.0.join("squashfs-root/usr");
    there(&root.join("lib").join(id));
    let mime = root.join("share/mime");
    if check(Command::new("update-mime-database").arg(&mime)) {
        let icons = std::fs::read_to_string(mime.join("icons")).unwrap();
        assert!(
            icons.contains(&format!("application/x-mosaic-time:{id}")),
            "{icons}"
        );
    }
}
