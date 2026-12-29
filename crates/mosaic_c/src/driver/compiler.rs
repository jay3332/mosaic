//! Finding a C compiler for a target.

use std::path::{Path, PathBuf};
use std::process::Command;

use super::error::Error;
use crate::target::{Arch, System, Target};

/// How a compiler wants its arguments.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// clang
    Clang,
    /// GCC
    Gcc,
    /// zig, which has clang, a linker and the C libraries of many targets in it.
    Zig,
    /// The compiler of Visual Studio.
    Msvc,
}

/// A C compiler.
#[derive(Clone, Debug)]
pub struct Compiler {
    /// How it wants its arguments.
    pub kind: Kind,
    /// The program, and the arguments that always come first.
    pub path: Vec<String>,
    /// What it says about itself. A new version makes everything again.
    pub version: String,
    /// Where its programs run.
    pub target: Target,
    /// Whether LLD is there, for clang.
    pub has_lld: bool,
}

impl Compiler {
    /// Looks for a compiler. What the variable `MOSAIC_CC` names is taken first, for programs that run on this system `CC` too.
    pub fn find(target: Target) -> Result<Self, Error> {
        let mut tried = Vec::new();
        let named = std::env::var("MOSAIC_CC")
            .ok()
            .or_else(|| std::env::var("CC").ok().filter(|_| target.is_host()));
        let named = named.map(|cc| cc.split_whitespace().map(str::to_owned).collect::<Vec<_>>());
        for path in named.into_iter().chain(candidates(target)) {
            if let Some(compiler) = Self::at(path.clone(), target) {
                return Ok(compiler);
            }
            tried.push(format!("`{}`", path.join(" ")));
        }
        Err(Error::NoCompiler {
            target,
            tried,
            help: help(target),
        })
    }

    /// Asks a command what it is. `None` when it can't be run, or can't build for the target.
    pub fn at(mut path: Vec<String>, target: Target) -> Option<Self> {
        let program = path.first()?.clone();
        let mut command = Command::new(&program);
        command.args(&path[1..]);
        let done = if program_name(&program) == "cl" {
            command.output().ok()?
        } else {
            command.arg("--version").output().ok()?
        };
        let version = String::from_utf8_lossy(&done.stdout).into_owned()
            + &String::from_utf8_lossy(&done.stderr);
        let is_msvc = version.contains("Microsoft");
        if !done.status.success() && !is_msvc {
            return None;
        }
        let is_zig = path.last().is_some_and(|last| last == "cc") && path.len() > 1;
        let kind = match () {
            () if is_msvc => Kind::Msvc,
            () if is_zig => Kind::Zig,
            () if version.contains("clang") => Kind::Clang,
            () => Kind::Gcc,
        };
        let own_target = path
            .iter()
            .any(|arg| arg.starts_with("--target=") || arg == "-target");
        match kind {
            Kind::Zig if !own_target => path.extend(["-target".to_owned(), zig_target(target)]),
            Kind::Clang if !target.is_host() && !own_target => {
                path.push(format!("--target={}", target.triple()))
            }
            _ => {}
        }
        let mut compiler = Self {
            kind,
            path,
            version,
            target,
            has_lld: kind == Kind::Zig,
        };
        if kind == Kind::Clang {
            compiler.has_lld = is_there("ld.lld") || is_there("ld64.lld");
            if target.system == System::Wasm {
                let known = compiler.command().arg("--print-targets").output().ok()?;
                if !String::from_utf8_lossy(&known.stdout).contains("wasm32") {
                    return None;
                }
            }
        }
        Some(compiler)
    }

    /// Starts a command.
    pub(super) fn command(&self) -> Command {
        let mut command = Command::new(&self.path[0]);
        command.args(&self.path[1..]);
        // Messages are read by this crate.
        command.env("LC_ALL", "C");
        command
    }

    /// What the names in the cache depend on.
    pub fn identity(&self) -> String {
        format!("{}\n{}", self.path.join(" "), self.version)
    }

    /// Whether arguments look like `/O2`.
    pub(super) fn is_msvc(&self) -> bool {
        self.kind == Kind::Msvc
    }
}

/// `cl` for `C:\…\cl.exe`.
fn program_name(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.strip_suffix(".exe").unwrap_or(name)
}

fn words(text: &str) -> Vec<String> {
    text.split(' ').map(str::to_owned).collect()
}

/// The commands that could be a compiler for a target, best first.
fn candidates(target: Target) -> Vec<Vec<String>> {
    let mut all: Vec<Vec<String>> = Vec::new();
    let has_mac = cfg!(target_os = "macos");
    if target.is_host() {
        all.extend(["clang", "gcc", "cc"].map(words));
        if cfg!(windows) {
            all.push(words("cl"));
        }
    } else {
        match target.system {
            System::Ios { simulator } if has_mac => {
                let sdk = if simulator {
                    "iphonesimulator"
                } else {
                    "iphoneos"
                };
                all.push(words(&format!(
                    "xcrun --sdk {sdk} clang --target={}",
                    target.triple()
                )));
            }
            System::MacOs if has_mac => {
                all.push(words(&format!("clang --target={}", target.triple())))
            }
            System::Android => all.extend(ndk(target)),
            System::Linux { musl } => {
                let arch = target.triple();
                all.push(words(&format!("{arch}-gcc")));
                if musl && target.arch == Target::host().arch {
                    all.push(words("musl-gcc"));
                }
            }
            System::Windows { gnu: true } => {
                let arch = if target.arch == Arch::Arm64 {
                    "aarch64"
                } else {
                    "x86_64"
                };
                all.push(words(&format!("{arch}-w64-mingw32-gcc")));
                all.push(words(&format!("{arch}-w64-mingw32-clang")));
            }
            // The clang of a system often comes without the linker for this, or can't write it at all.
            System::Wasm if is_there("wasm-ld") => all.push(words("clang")),
            _ => {}
        }
    }
    let can_zig = !matches!(
        target.system,
        System::Ios { .. } | System::Android | System::Windows { gnu: false }
    );
    if can_zig {
        all.push(words("zig cc"));
        all.push(words("python3 -m ziglang cc"));
    }
    all
}

/// The compilers of the newest NDK.
fn ndk(target: Target) -> Vec<Vec<String>> {
    let mut roots: Vec<PathBuf> = ["ANDROID_NDK_HOME", "ANDROID_NDK_ROOT", "NDK_HOME"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .collect();
    for sdk in ["ANDROID_HOME", "ANDROID_SDK_ROOT"]
        .iter()
        .filter_map(std::env::var_os)
    {
        let mut versions: Vec<PathBuf> = children(&Path::new(&sdk).join("ndk"));
        versions.sort();
        roots.extend(versions.into_iter().rev());
    }
    roots
        .iter()
        .flat_map(|root| children(&root.join("toolchains/llvm/prebuilt")))
        .map(|host| {
            vec![
                host.join("bin/clang").to_string_lossy().into_owned(),
                format!("--target={}", target.triple()),
            ]
        })
        .collect()
}

fn children(folder: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(folder).map_or(Vec::new(), |all| {
        all.flatten().map(|entry| entry.path()).collect()
    })
}

/// Whether a command is in one of the folders for commands.
fn is_there(name: &str) -> bool {
    let name = if cfg!(windows) {
        format!("{name}.exe")
    } else {
        name.to_owned()
    };
    std::env::var_os("PATH")
        .is_some_and(|path| std::env::split_paths(&path).any(|folder| folder.join(&name).is_file()))
}

/// The name of a target for zig.
fn zig_target(target: Target) -> String {
    let arch = match target.arch {
        Arch::X64 => "x86_64",
        Arch::Arm64 => "aarch64",
        Arch::Arm => "arm",
        Arch::Riscv64 => "riscv64",
        Arch::Wasm32 => "wasm32",
    };
    let system = match target.system {
        System::Linux { musl: true } if target.arch == Arch::Arm => "linux-musleabihf",
        System::Linux { musl: true } => "linux-musl",
        System::Linux { musl: false } if target.arch == Arch::Arm => "linux-gnueabihf",
        System::Linux { musl: false } => "linux-gnu",
        System::Windows { .. } => "windows-gnu",
        System::MacOs => "macos",
        System::Ios { .. } => "ios",
        System::Android => "linux-android",
        System::Wasm => "wasi",
        System::Device => "freestanding",
    };
    format!("{arch}-{system}")
}

/// How to get a compiler, on this system for that target.
fn help(target: Target) -> Vec<String> {
    let install = |packages: &str| -> Option<String> {
        if cfg!(target_os = "macos") {
            return None;
        }
        let known = [
            ("apt-get", "sudo apt-get install"),
            ("dnf", "sudo dnf install"),
            ("pacman", "sudo pacman -S"),
            ("apk", "sudo apk add"),
            ("zypper", "sudo zypper install"),
        ];
        known
            .iter()
            .find(|(tool, _)| is_there(tool))
            .map(|(_, command)| format!("{command} {packages}"))
    };
    let mut help = Vec::new();
    match target.system {
        System::Ios { .. } => {
            help.push(if cfg!(target_os = "macos") {
                "Install Xcode from the App Store, open it once, and run `sudo xcode-select --switch /Applications/Xcode.app`.".to_owned()
            } else {
                "Programs for iOS can only be built on a Mac with Xcode.".to_owned()
            });
            return help;
        }
        System::Android => {
            help.push("Install the NDK: in Android Studio under Tools, SDK Manager, SDK Tools, `NDK (Side by side)`, or with `sdkmanager --install \"ndk;27.2.12479018\"`.".to_owned());
            help.push("Then set the variable ANDROID_HOME to the folder of the SDK, or ANDROID_NDK_HOME to that of the NDK.".to_owned());
            return help;
        }
        System::Windows { gnu: false } => {
            help.push(if cfg!(windows) {
                "Install the \"Desktop development with C++\" part of Visual Studio Build Tools: `winget install Microsoft.VisualStudio.2022.BuildTools`. Then run this in the \"Native Tools Command Prompt\".".to_owned()
            } else {
                "Its tools only run on Windows. Build for `windows-gnu` instead, which makes programs that run on every Windows too.".to_owned()
            });
            return help;
        }
        _ if target.is_host() && cfg!(target_os = "macos") => {
            help.push("Run `xcode-select --install`.".to_owned())
        }
        _ if target.is_host() && cfg!(windows) => {
            help.push("Run `winget install LLVM.LLVM`.".to_owned())
        }
        _ if target.is_host() => help.push(
            install("clang").map_or("Install `clang` or `gcc`.".to_owned(), |command| {
                format!("Run `{command}`.")
            }),
        ),
        System::Windows { gnu: true } => {
            help.extend(install("gcc-mingw-w64").map(|command| format!("Run `{command}`.")))
        }
        _ => {}
    }
    help.push("Or install zig, which can build for this target without anything else: `pip install ziglang`, or https://ziglang.org/download.".to_owned());
    help.push("Or set the variable MOSAIC_CC to the command of a C compiler.".to_owned());
    help
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_missing_is_said_with_a_way_to_get_it() {
        for name in [
            "linux-arm64",
            "windows-x64-gnu",
            "x86_64-pc-windows-msvc",
            "arm64-ios",
            "aarch64-linux-android",
            "arm64-darwin",
            "wasm32",
        ] {
            let target = Target::parse(name).expect(name);
            let error = Error::NoCompiler {
                target,
                tried: vec!["`x`".into()],
                help: help(target),
            }
            .to_string();
            assert!(
                error.contains(&target.triple()) && error.lines().count() >= 2,
                "{error}"
            );
        }
    }

    #[test]
    fn libraries_of_windows_have_the_name_that_a_compiler_takes() {
        let named = |kind| {
            let compiler = Compiler {
                kind,
                path: Vec::new(),
                version: String::new(),
                target: Target::parse("x86_64-pc-windows-msvc").expect("a target"),
                has_lld: false,
            };
            ["ntdll.lib", "/defaultlib:msvcrt", "C:/own/a.lib", "-lm"]
                .map(|arg| compiler.as_link_argument(arg))
        };
        assert_eq!(
            named(Kind::Clang),
            ["-lntdll", "-Wl,/defaultlib:msvcrt", "C:/own/a.lib", "-lm"]
        );
        assert_eq!(named(Kind::Msvc)[..2], ["ntdll.lib", "/defaultlib:msvcrt"]);
    }

    #[test]
    fn commands_are_asked_what_they_are() {
        assert!(Compiler::at(words("no_such_compiler"), Target::host()).is_none());
        if let Some(gcc) =
            Compiler::at(words("gcc"), Target::host()).filter(|_| cfg!(target_os = "linux"))
        {
            assert_eq!(gcc.kind, Kind::Gcc);
        }
        // It needs a `--target=` for every other computer.
        let other =
            ["arm64-darwin", "x64-linux"].map(|name| Target::parse(name).expect("a target"));
        let other = other.into_iter().find(|t| *t != Target::host());
        if let Some(clang) = Compiler::at(words("clang"), other.expect("one of two")) {
            assert_eq!((clang.kind, clang.path.len()), (Kind::Clang, 2));
        }
    }
}
