use super::*;
use crate::testing::TestFolder;

fn system(folder: &TestFolder, os: Os) -> System {
    System {
        os,
        arch: "x86_64".into(),
        programs: vec![folder.join("bin")],
        libraries: vec![folder.join("lib")],
        home: Some(folder.join("home")),
        has_source: true,
        variables: Default::default(),
    }
}

fn find<'a>(doctor: &'a Doctor, name: &str) -> &'a Need {
    let mut all = doctor.targets.iter().chain(&doctor.others);
    all.find(|need| need.name == name).unwrap()
}

/// Adds programs that print something.
#[cfg(unix)]
fn programs(folder: &TestFolder, programs: &[(&str, &str)]) {
    use std::os::unix::fs::PermissionsExt;
    for (name, output) in programs {
        let path = format!("bin/{name}");
        folder.write(&path, format!("#!/bin/sh\ncat <<'END'\n{output}\nEND\n"));
        let all = std::fs::Permissions::from_mode(0o755);
        std::fs::set_permissions(folder.join(&path), all).unwrap();
    }
}

#[test]
fn an_empty_computer() {
    let folder = TestFolder::new(&[]);
    for os in [Os::Linux, Os::MacOs, Os::Windows] {
        let doctor = doctor(&system(&folder, os));
        assert!(find(&doctor, "web").is_ready());
        for need in doctor
            .targets
            .iter()
            .chain(&doctor.others)
            .filter(|need| need.name != "web")
        {
            assert!(!need.is_ready(), "{need:?}");
            // Everything can be installed, except for a Mac.
            let is_for_a_mac = matches!(need.name, "macos" | "ios") && os != Os::MacOs;
            for missing in &need.missing {
                assert_eq!(missing.install.is_none(), is_for_a_mac, "{missing:?}");
            }
        }
        // The system of the computer is the first one after the web.
        assert_eq!(doctor.targets[2].name, os.target());
        assert_eq!(doctor.targets.len(), 7);
    }
}

#[test]
fn without_the_source_only_its_own_programs_are_ready() {
    let folder = TestFolder::new(&[]);
    let mut system = system(&folder, Os::Linux);
    system.has_source = false;
    let doctor = doctor(&system);
    let lacks = |need: &&Need| need.missing.iter().any(|m| m.what == SOURCE);
    let names: Vec<_> = doctor
        .targets
        .iter()
        .filter(lacks)
        .map(|n| n.name)
        .collect();
    // Without a Mac there is nothing to do for the others.
    assert_eq!(names, ["web, exact", "windows", "android"]);
}

#[cfg(unix)]
#[test]
fn a_computer_with_everything() {
    let folder = TestFolder::new(&[
        ("lib/libX11.so.6", ""),
        ("home/Android/Sdk/ndk/9.1/x", ""),
        ("home/Android/Sdk/ndk/27.0.1/x", ""),
        ("home/Android/Sdk/build-tools/35.0.0/x", ""),
        ("home/Android/Sdk/platforms/android-35/x", ""),
        ("home/Android/Sdk/platform-tools/adb", ""),
    ]);
    programs(
        &folder,
        &[
            ("clang", "clang version 18.1.3 (1ubuntu1)\nwasm32"),
            ("wasm-ld", "LLD 18.1.3"),
            ("git", "git version 2.43.0"),
            ("cargo", "cargo 1.90.0 (840b83a10 2025-07-30)"),
            ("javac", "javac 21.0.4"),
            (
                "x86_64-w64-mingw32-gcc",
                "x86_64-w64-mingw32-gcc (GCC) 13-win32",
            ),
        ],
    );
    let doctor = doctor(&system(&folder, Os::Linux));
    assert_eq!(
        find(&doctor, "web, exact").found,
        ["clang 18.1.3", "wasm-ld 18.1.3"]
    );
    assert_eq!(find(&doctor, "linux").found, ["clang 18.1.3", "X11"]);
    assert_eq!(find(&doctor, "windows").found, ["x86_64-w64-mingw32-gcc"]);
    let android = find(&doctor, "android");
    assert!(android.is_ready(), "{android:?}");
    assert!(
        android.found.contains(&"NDK 27.0.1".to_owned()),
        "{android:?}"
    );
    assert_eq!(find(&doctor, "extern rust").found, ["cargo 1.90.0"]);
    let not_ready: Vec<_> = doctor
        .targets
        .iter()
        .filter(|need| !need.is_ready())
        .collect();
    assert_eq!(not_ready.len(), 2, "{not_ready:?}");
}

#[cfg(unix)]
#[test]
fn commands_for_what_is_missing() {
    let folder = TestFolder::new(&[("home/Android/Sdk/ndk/27.0.1/x", "")]);
    programs(&folder, &[("apt", ""), ("sudo", ""), ("javac", "javac 21")]);
    let system = system(&folder, Os::Linux);
    let doctor = doctor(&system);
    let command = |name: &str| find(&doctor, name).missing[0].install.clone().unwrap();
    assert_eq!(command("linux"), "sudo apt install clang lld");
    assert_eq!(command("windows"), "sudo apt install gcc-mingw-w64-x86-64");
    assert_eq!(
        command("android"),
        "sdkmanager \"build-tools;35.0.0\" \"platforms;android-35\" \"platform-tools\""
    );
    let text = doctor.text(Style::default());
    assert!(
        text.contains("\n  missing   linux       a C compiler\n"),
        "{text}"
    );
    assert!(
        text.contains("\n                          sudo apt install clang lld\n"),
        "{text}"
    );
    assert!(
        text.contains("\n  not here  macos       needs a Mac with Xcode\n"),
        "{text}"
    );
}

#[cfg(unix)]
#[test]
fn programs_that_hang_or_fail() {
    let folder = TestFolder::new(&[]);
    programs(&folder, &[("git", "no numbers here"), ("x", "")]);
    let system = system(&folder, Os::Linux);
    assert_eq!(system.version_of("git").as_deref(), Some("git"));
    assert_eq!(system.version_of("nothing"), None);
    // It isn't allowed to run.
    folder.write("bin/file", "");
    assert_eq!(system.program("file"), None);
}

#[test]
fn versions() {
    let version = |text| system::version_in(text);
    assert_eq!(version("git version 2.43.0").as_deref(), Some("2.43.0"));
    assert_eq!(
        version("Apple clang version 16.0.0 (clang-1600)").as_deref(),
        Some("16.0.0")
    );
    assert_eq!(
        version("Compiler Version 19.40.33812 for x64").as_deref(),
        Some("19.40.33812")
    );
    assert_eq!(version("version 3."), None);
    assert_eq!(version(""), None);
}

#[test]
fn this_computer() {
    let doctor = doctor(&System::here());
    assert!(doctor.text(Style::default()).lines().count() > 10);
    assert!(doctor.json().get("targets").is_some());
}
