//! Commands that install something, for the package managers of each system.

use super::system::{Os, System};

/// Something that can be installed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Package {
    /// `clang` with `lld`, which also make WebAssembly.
    Clang,
    /// A C compiler for all systems in one program.
    Zig,
    /// `gcc` for Windows.
    Mingw,
    /// The libraries that show windows on Linux.
    WindowLibraries,
    Git,
    Rust,
    Jdk,
    Android,
}

/// The first package manager that a system has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Packages {
    os: Os,
    manager: Option<Manager>,
    has_sudo: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Manager {
    Apt,
    Dnf,
    Pacman,
    Zypper,
    Apk,
    Brew,
    Winget,
}

const MANAGERS: &[(Manager, &str)] = &[
    (Manager::Apt, "apt"),
    (Manager::Dnf, "dnf"),
    (Manager::Pacman, "pacman"),
    (Manager::Zypper, "zypper"),
    (Manager::Apk, "apk"),
    (Manager::Brew, "brew"),
    (Manager::Winget, "winget"),
];

impl Packages {
    pub fn of(system: &System) -> Self {
        let found = MANAGERS.iter().find(|(manager, name)| {
            let fits = match system.os {
                Os::Windows => *manager == Manager::Winget,
                Os::MacOs => *manager == Manager::Brew,
                Os::Linux => *manager != Manager::Winget,
            };
            fits && system.program(name).is_some()
        });
        Self {
            os: system.os,
            manager: found.map(|(manager, _)| *manager),
            has_sudo: system.program("sudo").is_some(),
        }
    }

    /// The command that installs something, or where to get it if there is none.
    pub fn install(&self, package: Package) -> String {
        if package == Package::Rust && self.manager != Some(Manager::Winget) {
            // Those of the systems are often too old.
            return "curl --proto '=https' -sSf https://sh.rustup.rs | sh".into();
        }
        let sudo = if self.has_sudo { "sudo " } else { "" };
        let command = self.manager.and_then(|manager| {
            let names = self.names(manager, package)?;
            Some(match manager {
                Manager::Apt => format!("{sudo}apt install {names}"),
                Manager::Dnf => format!("{sudo}dnf install {names}"),
                Manager::Pacman => format!("{sudo}pacman -S {names}"),
                Manager::Zypper => format!("{sudo}zypper install {names}"),
                Manager::Apk => format!("{sudo}apk add {names}"),
                Manager::Brew => format!("brew install {names}"),
                Manager::Winget => format!("winget install {names}"),
            })
        });
        command.unwrap_or_else(|| {
            let place = match package {
                Package::Clang if self.os == Os::MacOs => {
                    "https://brew.sh, then: brew install llvm lld"
                }
                Package::Clang => "https://releases.llvm.org",
                Package::Zig => "https://ziglang.org/download",
                Package::Mingw => "https://www.mingw-w64.org/downloads",
                Package::WindowLibraries => "the packages of libX11 or libwayland-client",
                Package::Git => "https://git-scm.com/downloads",
                Package::Rust => "https://rustup.rs",
                Package::Jdk => "https://adoptium.net",
                Package::Android => "https://developer.android.com/studio",
            };
            format!("from {place}")
        })
    }

    /// What a package is called.
    fn names(&self, manager: Manager, package: Package) -> Option<&'static str> {
        use Manager::{Apk, Apt, Brew, Dnf, Pacman, Winget, Zypper};
        Some(match (package, manager) {
            (Package::Clang, Apk) => "clang lld musl-dev",
            (Package::Clang, Brew) => "llvm lld",
            (Package::Clang, Winget) => "LLVM.LLVM",
            (Package::Clang, _) => "clang lld",
            (Package::Zig, Winget) => "zig.zig",
            // Debian and openSUSE have none, or an old one.
            (Package::Zig, Apt | Zypper) => return None,
            (Package::Zig, _) => "zig",
            (Package::Mingw, Apt) => "gcc-mingw-w64-x86-64",
            (Package::Mingw, Dnf) => "mingw64-gcc",
            (Package::Mingw, Pacman | Apk) => "mingw-w64-gcc",
            (Package::Mingw, Zypper) => "mingw64-cross-gcc",
            (Package::Mingw, Brew) => "mingw-w64",
            (Package::Mingw, Winget) => "zig.zig",
            (Package::WindowLibraries, Apt) => "libx11-6 libwayland-client0 libxkbcommon0",
            (Package::WindowLibraries, Dnf) => "libX11 libwayland-client libxkbcommon",
            (Package::WindowLibraries, Pacman) => "libx11 wayland libxkbcommon",
            (Package::WindowLibraries, Zypper) => "libX11-6 libwayland-client0 libxkbcommon0",
            (Package::WindowLibraries, Apk) => "libx11 wayland-libs-client libxkbcommon",
            (Package::WindowLibraries, Brew | Winget) => return None,
            (Package::Git, Winget) => "Git.Git",
            (Package::Git, _) => "git",
            (Package::Rust, _) => "Rustlang.Rustup",
            (Package::Jdk, Apt) => "default-jdk-headless",
            (Package::Jdk, Dnf | Zypper) => "java-21-openjdk-devel",
            (Package::Jdk, Pacman) => "jdk-openjdk",
            (Package::Jdk, Apk) => "openjdk21",
            (Package::Jdk, Brew) => "openjdk",
            (Package::Jdk, Winget) => "EclipseAdoptium.Temurin.21.JDK",
            (Package::Android, Brew) if self.os == Os::MacOs => "--cask android-studio",
            (Package::Android, Winget) => "Google.AndroidStudio",
            (Package::Android, _) => return None,
        })
    }
}
