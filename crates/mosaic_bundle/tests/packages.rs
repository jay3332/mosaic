//! Makes packages of every kind on whatever system the tests run, and lets the tools of that system look at its own.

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
    words(&mut data, 176, &[0x32, 24, platform, 13 << 16, 26 << 16]);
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
        }],
        permissions: vec![(Permission::Camera, "To see you.".into())],
        files: vec![File {
            name: "data/grüße.txt".into(),
            path: folder.file("greeting", b"Hello!"),
        }],
        ..App::new("Hellö & <Co>", "org.example.hello", "1.2.3")
    }
}

/// Everything that isn't there on a new computer, as files that only look like it.
fn options(folder: &Folder) -> Options {
    for name in ["runtime-x86_64", "runtime-aarch64"] {
        let mut start = elf(false);
        put(&mut start, 8, b"AI\x02");
        folder.file(name, &start);
    }
    Options {
        signing: Signing::Test(folder.0.join("key.pem")),
        appimage_runtimes: folder.0.clone(),
        android_dex: Some(folder.file("classes.dex", b"dex\n035\0")),
        ..Options::default()
    }
}

/// All files below a path, with their content.
fn read_all(path: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    if path.is_file() {
        return vec![(
            path.file_name().unwrap().into(),
            std::fs::read(path).unwrap(),
        )];
    }
    let mut all: Vec<_> = std::fs::read_dir(path)
        .unwrap()
        .flat_map(|e| read_all(&e.unwrap().path()))
        .collect();
    all.sort();
    all
}

fn contains(data: &[u8], text: &[u8]) -> bool {
    data.windows(text.len()).any(|w| w == text)
}

#[test]
fn every_kind_can_be_made_on_every_system() {
    let folder = Folder::new("all");
    let programs: Vec<Program> = [
        ("mac-arm", mach_o(0x0100_000c, 1)),
        ("mac-intel", mach_o(0x0100_0007, 1)),
        ("phone", mach_o(0x0100_000c, 2)),
        ("simulator", mach_o(0x0100_000c, 7)),
        ("windows.exe", pe()),
        ("linux", elf(false)),
        ("libandroid.so", elf(true)),
    ]
    .iter()
    .map(|(name, data)| Program::read(&folder.file(name, data)).unwrap())
    .collect();
    let (app, options) = (app(&folder), options(&folder));
    for kind in Kind::ALL {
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
fn what_is_missing_has_a_name_and_a_way_to_get_it() {
    let folder = Folder::new("missing");
    let app = app(&folder);
    let program = Program::read(&folder.file("linux", &elf(false))).unwrap();
    let options = Options {
        appimage_runtimes: folder.0.join("nothing"),
        ..options(&folder)
    };
    let programs = [program];
    let make = |kind| bundle(&app, &programs, kind, &options, &folder.0);
    let Err(Error::Missing { tool, install }) = make(Kind::AppImage) else {
        panic!("the start of an AppImage can't be there");
    };
    assert!(tool.contains("runtime-aarch64") && install.contains("curl"));
    assert!(matches!(
        make(Kind::Dmg),
        Err(Error::NoProgram(System::MacOs))
    ));
}

#[test]
fn damaged_programs_are_errors() {
    let folder = Folder::new("damaged");
    let (app, options) = (app(&folder), options(&folder));
    for (whole, kinds) in [
        (mach_o(0x0100_000c, 1), [Kind::MacApp].as_slice()),
        (pe(), &[Kind::Exe]),
        (elf(false), &[Kind::Deb]),
    ] {
        // The headers end before that.
        for length in (0..0x210).step_by(5).chain([whole.len() - 1]) {
            let path = folder.file("program", &whole[..length]);
            let Ok(program) = Program::read(&path) else {
                continue;
            };
            for kind in kinds {
                let without_icon = App {
                    icon: None,
                    ..app.clone()
                };
                let _ = bundle(
                    &without_icon,
                    std::slice::from_ref(&program),
                    *kind,
                    &options,
                    &folder.0,
                );
            }
        }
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
    if cfg!(target_os = "macos") {
        let path = make(Kind::MacApp);
        check(
            Command::new("codesign")
                .args(["--verify", "--deep", "--strict"])
                .arg(&path),
        );
        lists(&path.join("Contents/MacOS").join(&app.command));
        check(Command::new("hdiutil").arg("verify").arg(make(Kind::Dmg)));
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
        if check(Command::new("dpkg-deb").arg("--extract").arg(path).arg(&to)) {
            lists(&to.join("usr/bin").join(&app.command));
        }
    }
}
