//! The library that every program with windows is linked with: `libmosaic_rt.a`, from the crate `mosaic_rt`.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, PoisonError};

use mosaic_base::progress::{self, What};
use mosaic_ir::Optimize;

use super::Error;
use crate::context::Options;
use crate::driver;
use crate::target::{System, Target};

/// Tests build many programs at once, and all of them need the library. The first one makes it, and the others wait for that.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// Where a program can be seen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Front {
    /// In windows, or in the canvas of a page.
    Window,
    /// In a terminal.
    Terminal,
    /// On the command line: it reads and writes there, and shows nothing.
    Line,
    /// The same, and it shows something below the prompt now and then: `cli.show`.
    Asks,
    /// Nowhere: it paints pictures and does what a script says. For tests.
    Hidden,
}

/// Where the library comes from.
#[derive(Clone, Copy, Debug)]
pub enum Library<'a> {
    /// This file. It was made for the same target, with everything that the program needs.
    File(&'a Path),
    /// The same, without and with the renderer for graphics cards. An installed `mosaic` may not have the second.
    Ready(&'a Path, Option<&'a Path>),
    /// Cargo builds it from the source of Mosaic, which is in this folder.
    Source(&'a Path),
}

/// The crates that the library is made of.
const CRATES: &[&str] = &[
    "3d", "abi", "base", "compute", "gpu", "image", "ir", "layout", "locale", "media", "paint",
    "rt", "scene", "shell", "space", "text", "tui", "vulkan",
];

/// The large parts of the library that only some programs need.
#[derive(Clone, Copy, Default)]
pub(super) struct Has<'a> {
    /// The renderer for graphics cards.
    pub card: bool,
    /// What computes kernels on them.
    pub kernels: bool,
    /// Scenes in space.
    pub space: bool,
    /// What sounds, the decoders for its files, videos and the camera.
    pub sound: &'a [&'static str],
}

/// What the library is made with. Everything else that it can do isn't in it.
fn features(
    system: System,
    fronts: &[Front],
    has: Has<'_>,
    tests: bool,
    is_library: bool,
) -> String {
    if tests {
        return ["test,shaping,images", ",space"][..1 + usize::from(has.space)].concat();
    }
    if system == System::Wasm {
        return "runtime,bundled-fonts".to_owned();
    }
    if fronts == [Front::Line] && !is_library {
        let kernels = has.kernels.then_some("kernels");
        let parts = kernels.iter().chain(has.sound).copied();
        return ["command-line"]
            .into_iter()
            .chain(parts)
            .collect::<Vec<_>>()
            .join(",");
    }
    let mut all = vec!["images"];
    // A terminal has fonts and shapes text itself, and nothing else has any use for them.
    let is_plain = |front: &Front| matches!(front, Front::Terminal | Front::Line | Front::Asks);
    let has_fonts = is_library || !fronts.iter().all(is_plain);
    if has_fonts {
        all.push("shaping");
    }
    if is_library {
        all.push("embed");
    }
    if has_fonts && matches!(system, System::Linux { .. } | System::Android) {
        all.push("picture-emoji");
    }
    for front in fronts {
        match front {
            Front::Window => {
                all.extend(["desktop", "accessibility"]);
                if matches!(system, System::Linux { .. }) {
                    all.extend(["x11", "wayland"]);
                }
            }
            Front::Terminal | Front::Line | Front::Asks if is_library => {}
            Front::Terminal => all.push("terminal"),
            Front::Line => all.push("command-line"),
            Front::Asks => all.extend(["terminal", "command-line"]),
            Front::Hidden if is_library => all.push("bundled-fonts"),
            // The same letters on every machine.
            Front::Hidden => all.extend(["headless", "bundled-fonts"]),
        }
    }
    if has.card {
        all.push("gpu");
    }
    if has.kernels {
        all.push("kernels");
    }
    if has.space {
        all.push("space");
    }
    all.extend(has.sound);
    all.join(",")
}

/// All that a program can have of sound.
#[cfg(test)]
const EVERY_SOUND: [&str; 9] = [
    "camera",
    "microphone",
    "picture",
    "sound",
    "flac",
    "mp3",
    "system-sound",
    "vorbis",
    "wav",
];

#[test]
fn installed_libraries_have_what_programs_need() {
    let script = include_str!("../../../../tools/libraries.py");
    for (name, system, front) in [
        ("WINDOW", System::MacOs, Front::Window),
        ("WINDOW", System::Windows { gnu: false }, Front::Window),
        ("WINDOW_LINUX", System::Linux { musl: false }, Front::Window),
        ("TERMINAL", System::MacOs, Front::Terminal),
        ("TERMINAL", System::Linux { musl: false }, Front::Terminal),
        ("LINE", System::Linux { musl: false }, Front::Line),
        ("ASKS", System::Linux { musl: false }, Front::Asks),
    ] {
        // They are there for every program, and only in those that use them.
        let kernels = matches!(
            system,
            System::MacOs | System::Windows { .. } | System::Linux { .. }
        );
        let has = Has {
            kernels,
            space: front == Front::Window,
            card: false,
            sound: &EVERY_SOUND,
        };
        let plain = features(system, &[front], has, false, false);
        if front == Front::Window {
            let has = Has {
                kernels: false,
                card: true,
                ..has
            };
            let with_card = features(system, &[front], has, false, false);
            let without = plain.replace(",kernels,space", ",gpu,space");
            assert_eq!(with_card, without, "as the script writes it");
        }
        let line = format!("\n{name} = \"{plain}\"\n");
        assert!(script.contains(&line), "tools/libraries.py has no{line}");
    }
}

/// Tests build it for few of these, and what is only there with some features is easily missing with others.
#[test]
fn it_compiles_for_every_front() {
    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let target = std::env::var_os("CARGO_TARGET_DIR").map_or(root.join("target"), PathBuf::from);
    let all = Has {
        card: true,
        kernels: true,
        space: true,
        sound: &EVERY_SOUND,
    };
    let plain = Has::default();
    let only = |sound| Has { sound, ..plain };
    let sets: [(&[Front], Has<'_>, bool); 10] = [
        (&[Front::Line], plain, false),
        (&[Front::Line], only(&EVERY_SOUND), false),
        (&[Front::Window], only(&["sound", "wav"]), false),
        (&[Front::Window], only(&["microphone"]), false),
        (&[Front::Asks], plain, false),
        (&[Front::Terminal], plain, false),
        (&[Front::Window], plain, false),
        (&[Front::Window], all, false),
        // As the apps of phones are built, and libraries for programs in other languages.
        (&[], plain, true),
        (&[Front::Window], plain, true),
    ];
    let mut wrong = String::new();
    for (fronts, has, is_library) in sets {
        let features = features(Target::host().system, fronts, has, false, is_library);
        let done = Command::new(env!("CARGO"))
            .current_dir(root)
            .args(["check", "-p", "mosaic_rt", "--lib", "--color", "never"])
            .args(["--no-default-features", "--features", &features])
            .arg("--target-dir")
            .arg(target.join("fronts"))
            .output()
            .expect("cargo runs");
        if !done.status.success() {
            let said = String::from_utf8_lossy(&done.stderr);
            let from = said.find("\nerror").unwrap_or(0);
            wrong += &format!("{features}:{}\n", &said[from..]);
        }
    }
    assert!(wrong.is_empty(), "{wrong}");
}

/// What the linker needs besides the library.
pub(super) fn needs(system: System, has: Has<'_>) -> impl Iterator<Item = &'static str> {
    let is_apple = matches!(system, System::MacOs | System::Ios { .. });
    let metal = ((has.card || has.kernels) && is_apple).then_some("-Wl,-framework,Metal");
    let sound: &[&str] = match system {
        _ if has.sound.is_empty() => &[],
        System::MacOs => &[
            "-Wl,-framework,AudioToolbox",
            "-Wl,-framework,CoreAudio",
            "-Wl,-framework,MediaPlayer",
        ],
        System::Ios { .. } => &[
            "-Wl,-framework,AudioToolbox",
            "-Wl,-framework,AVFoundation",
            "-Wl,-framework,MediaPlayer",
        ],
        _ => &[],
    };
    let is_seen = is_apple
        && ["picture", "camera"]
            .iter()
            .any(|part| has.sound.contains(part));
    let pictures: &[&str] = if is_seen {
        &["-Wl,-framework,CoreMedia", "-Wl,-framework,CoreVideo"]
    } else {
        &[]
    };
    // On a Mac, only this has the question whether a program may record, and what reads videos.
    let asks = (system == System::MacOs && (is_seen || has.sound.contains(&"microphone")))
        .then_some("-Wl,-framework,AVFoundation");
    (of_all(system).iter())
        .chain(sound)
        .chain(pictures)
        .copied()
        .chain(asks)
        .chain(metal)
}

fn of_all(system: System) -> &'static [&'static str] {
    match system {
        System::Linux { .. } => &["-lm", "-lpthread", "-ldl"],
        System::Android => &["-shared", "-landroid", "-llog", "-ldl", "-lm"],
        System::Windows { gnu: true } => &[
            "-lkernel32",
            "-lntdll",
            "-luserenv",
            "-lws2_32",
            "-ldbghelp",
        ],
        System::Windows { gnu: false } => &[
            "kernel32.lib",
            "ntdll.lib",
            "userenv.lib",
            "ws2_32.lib",
            "dbghelp.lib",
        ],
        System::MacOs => &[
            "-Wl,-framework,AppKit",
            "-Wl,-framework,CoreFoundation",
            "-Wl,-framework,CoreGraphics",
            "-Wl,-framework,Foundation",
            "-Wl,-framework,IOSurface",
            "-Wl,-framework,QuartzCore",
            "-lobjc",
            "-liconv",
        ],
        System::Ios { .. } => &[
            "-Wl,-framework,UIKit",
            "-Wl,-framework,CoreFoundation",
            "-Wl,-framework,CoreGraphics",
            "-Wl,-framework,Foundation",
            "-Wl,-framework,IOSurface",
            "-Wl,-framework,QuartzCore",
            "-lobjc",
            "-liconv",
        ],
        System::Wasm | System::Device => &[],
    }
}

impl Library<'_> {
    /// The library for a target. What was built before is in the cache.
    pub(super) fn get(
        self,
        target: Target,
        level: Optimize,
        fronts: &[Front],
        has: Has<'_>,
        options: &Options,
        cache: &Path,
    ) -> Result<PathBuf, Error> {
        let root = match self {
            Self::File(path) => return Ok(path.to_owned()),
            Self::Ready(_, None) if has.card => return Err(Error::NoRenderer),
            Self::Ready(plain, card) => {
                let path = card.filter(|_| has.card).unwrap_or(plain);
                return Ok(path.to_owned());
            }
            Self::Source(root) => root,
        };
        let is_page = target.system == System::Wasm;
        let level = match level {
            _ if options.develop && !options.tests && !is_page => "develop",
            Optimize::Balanced => "balanced",
            Optimize::Speed => "speed",
            Optimize::Size => "size",
            Optimize::Memory => "memory",
        };
        let tests = options.tests;
        let is_library = options.library.is_some();
        let features = features(target.system, fronts, has, tests, is_library);
        let mut parts = vec![
            target.rust_name().to_owned(),
            level.to_owned(),
            features.clone(),
            driver::stamp(&root.join("crates/mosaic_rt/tools/build.py")),
        ];
        stamps(root, CRATES, &mut parts);
        if tests {
            // It has the hands of a person from there.
            stamps_in(root.join("crates/mosaic_interp/src/testing"), &mut parts);
        }
        let script = root.join("crates/mosaic_rt/tools/build.py");
        let args = ["--optimize", level, "--features", &features];
        let args = args.into_iter().chain(["--target", target.rust_name()]);
        made(&script, args, &parts, "a", cache)
    }
}

/// What a script makes from the source of Mosaic. `parts` say what it is made of, and with the same ones it is in the cache already. The script gets the path
/// of the file or the folder that it has to write, which ends with `suffix`, and then `args`.
pub fn made<'a>(
    script: &Path,
    args: impl IntoIterator<Item = &'a str>,
    parts: &[String],
    suffix: &str,
    cache: &Path,
) -> Result<PathBuf, Error> {
    let library = driver::kept(cache, parts, &format!("library.{suffix}"))?;
    // Also while another command builds it, because this one waits for that.
    let _step = (!library.exists()).then(|| progress::begin(What::Runtime));
    let _alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    if library.exists() {
        return Ok(library);
    }
    // Whoever wants the same one now waits for it. Where locks don't work, it is built twice, under two names.
    let lock = std::fs::File::create(library.with_extension("lock")).ok();
    let _lock = lock.filter(|file| file.lock().is_ok());
    if library.exists() {
        return Ok(library);
    }
    let own = format!("{} {:?}", std::process::id(), std::thread::current().id());
    let new = driver::kept(cache, &[own], &format!("new.{suffix}"))?;
    let mut command = Command::new("python3");
    command.arg(script).arg(&new).args(args);
    let failed = |message: String| Error::Library {
        command: format!("{command:?}"),
        message,
    };
    let done = Command::new(command.get_program())
        .args(command.get_args())
        .output()
        .map_err(|error| failed(error.to_string()))?;
    if !done.status.success() {
        return Err(failed(
            String::from_utf8_lossy(&done.stderr).trim().to_owned(),
        ));
    }
    std::fs::rename(&new, &library).map_err(|error| failed(error.to_string()))?;
    Ok(library)
}

/// Everything that changes when the source of some crates does.
pub fn stamps(root: &Path, crates: &[&str], out: &mut Vec<String>) {
    for name in crates {
        let folder = root.join(format!("crates/mosaic_{name}"));
        out.push(driver::stamp(&folder.join("Cargo.toml")));
        stamps_in(folder.join("src"), out);
    }
    out.push(driver::stamp(&root.join("Cargo.lock")));
}

/// The same for all files in a folder.
pub fn stamps_in(folder: PathBuf, out: &mut Vec<String>) {
    let mut work = vec![folder];
    while let Some(folder) = work.pop() {
        let Ok(files) = std::fs::read_dir(&folder) else {
            continue;
        };
        let mut paths: Vec<_> = files.flatten().map(|file| file.path()).collect();
        paths.sort();
        for path in paths {
            if path.is_dir() {
                work.push(path);
            } else {
                out.push(format!("{} {}", path.display(), driver::stamp(&path)));
            }
        }
    }
}
