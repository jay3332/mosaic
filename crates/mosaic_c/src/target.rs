//! Where a program runs.

use std::fmt;

/// An operating system, or what stands in for one.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum System {
    /// Linux with the GNU C library, or with musl.
    Linux {
        /// musl
        musl: bool,
    },
    /// macOS
    MacOs,
    /// iOS
    Ios {
        /// The simulator on a Mac.
        simulator: bool,
    },
    /// Android
    Android,
    /// Windows, with the tools of Microsoft or with MinGW.
    Windows {
        /// MinGW
        gnu: bool,
    },
    /// WebAssembly without an operating system.
    Wasm,
    /// A chip without an operating system: C for the project of a board, see `device/`.
    Device,
}

impl System {
    /// What `target.os` is in a program, and what `mosaic.toml` calls it, as in `[link.sqlite3.windows]`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Linux { .. } => "linux",
            Self::MacOs => "macos",
            Self::Ios { .. } => "ios",
            Self::Android => "android",
            Self::Windows { .. } => "windows",
            Self::Wasm => "web",
            Self::Device => "device",
        }
    }
}

/// A family of processors.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Arch {
    /// 64-bit x86
    X64,
    /// 64-bit ARM
    Arm64,
    /// 32-bit ARM
    Arm,
    /// RISC-V with 64 bits
    Riscv64,
    /// WebAssembly with 32-bit addresses
    Wasm32,
}

/// A system and a processor.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Target {
    /// The system.
    pub system: System,
    /// The processor.
    pub arch: Arch,
}

impl Target {
    /// Where this program runs.
    pub fn host() -> Self {
        let arch = match std::env::consts::ARCH {
            "aarch64" => Arch::Arm64,
            "arm" => Arch::Arm,
            "riscv64" => Arch::Riscv64,
            _ => Arch::X64,
        };
        let system = match std::env::consts::OS {
            "macos" => System::MacOs,
            "windows" => System::Windows {
                gnu: cfg!(target_env = "gnu"),
            },
            _ => System::Linux {
                musl: cfg!(target_env = "musl"),
            },
        };
        Self { system, arch }
    }

    /// Any small chip. What is written for it has no code for one kind of processor, so that it also runs on others.
    pub const DEVICE: Self = Self {
        system: System::Device,
        arch: Arch::Arm,
    };

    /// Reads `x86_64-unknown-linux-gnu` and the like, and short names such as `windows-arm64`.
    pub fn parse(name: &str) -> Option<Self> {
        if name == "device" {
            return Some(Self::DEVICE);
        }
        let parts: Vec<&str> = name.split('-').collect();
        let arch = parts.iter().find_map(|part| {
            Some(match *part {
                "x86_64" | "x64" | "amd64" => Arch::X64,
                "aarch64" | "arm64" => Arch::Arm64,
                "arm" | "armv7" | "armv7a" | "armv7l" => Arch::Arm,
                "riscv64" | "riscv64gc" => Arch::Riscv64,
                "wasm32" | "wasm" => Arch::Wasm32,
                _ => return None,
            })
        });
        let has = |wanted: &str| parts.iter().any(|part| part.starts_with(wanted));
        let system = if arch == Some(Arch::Wasm32) {
            System::Wasm
        } else if has("android") {
            System::Android
        } else if has("linux") {
            System::Linux { musl: has("musl") }
        } else if has("darwin") || has("macos") {
            System::MacOs
        } else if has("ios") {
            System::Ios {
                simulator: has("sim"),
            }
        } else if has("windows") || has("mingw") {
            System::Windows {
                gnu: has("gnu") || has("mingw"),
            }
        } else {
            return None;
        };
        Some(Self {
            system,
            arch: arch.unwrap_or(Self::host().arch),
        })
    }

    /// The name that clang and zig know it by.
    pub fn triple(self) -> String {
        let arch = match (self.arch, self.system) {
            (Arch::Arm64, System::MacOs | System::Ios { .. }) => "arm64",
            (Arch::X64, _) => "x86_64",
            (Arch::Arm64, _) => "aarch64",
            (Arch::Arm, _) => "armv7a",
            (Arch::Riscv64, _) => "riscv64",
            (Arch::Wasm32, _) => "wasm32",
        };
        let rest = match self.system {
            System::Linux { musl: false } if self.arch == Arch::Arm => "linux-gnueabihf",
            System::Linux { musl: true } if self.arch == Arch::Arm => "linux-musleabihf",
            System::Linux { musl: false } => "linux-gnu",
            System::Linux { musl: true } => "linux-musl",
            System::MacOs => "apple-macos11",
            System::Ios { simulator: false } => "apple-ios14",
            System::Ios { simulator: true } => "apple-ios14-simulator",
            System::Android if self.arch == Arch::Arm => "linux-androideabi24",
            System::Android => "linux-android24",
            System::Windows { gnu: false } => "pc-windows-msvc",
            System::Windows { gnu: true } => "w64-windows-gnu",
            System::Wasm => "unknown-unknown",
            System::Device => "none-eabi",
        };
        format!("{arch}-{rest}")
    }

    /// The name that Rust knows it by.
    pub fn rust_name(self) -> &'static str {
        match (self.system, self.arch) {
            (System::Linux { musl: false }, Arch::X64) => "x86_64-unknown-linux-gnu",
            (System::Linux { musl: false }, Arch::Arm64) => "aarch64-unknown-linux-gnu",
            (System::Linux { musl: false }, Arch::Arm) => "armv7-unknown-linux-gnueabihf",
            (System::Linux { musl: false }, _) => "riscv64gc-unknown-linux-gnu",
            (System::Linux { musl: true }, Arch::X64) => "x86_64-unknown-linux-musl",
            (System::Linux { musl: true }, Arch::Arm64) => "aarch64-unknown-linux-musl",
            (System::Linux { musl: true }, Arch::Arm) => "armv7-unknown-linux-musleabihf",
            (System::Linux { musl: true }, _) => "riscv64gc-unknown-linux-musl",
            (System::MacOs, Arch::X64) => "x86_64-apple-darwin",
            (System::MacOs, _) => "aarch64-apple-darwin",
            (System::Ios { .. }, Arch::X64) => "x86_64-apple-ios",
            (System::Ios { simulator: true }, _) => "aarch64-apple-ios-sim",
            (System::Ios { simulator: false }, _) => "aarch64-apple-ios",
            (System::Android, Arch::X64) => "x86_64-linux-android",
            (System::Android, Arch::Arm) => "armv7-linux-androideabi",
            (System::Android, Arch::Riscv64) => "riscv64-linux-android",
            (System::Android, _) => "aarch64-linux-android",
            (System::Windows { gnu: true }, Arch::Arm64) => "aarch64-pc-windows-gnullvm",
            (System::Windows { gnu: true }, _) => "x86_64-pc-windows-gnu",
            (System::Windows { gnu: false }, Arch::Arm64) => "aarch64-pc-windows-msvc",
            (System::Windows { gnu: false }, _) => "x86_64-pc-windows-msvc",
            (System::Wasm, _) => "wasm32-unknown-unknown",
            (System::Device, _) => "thumbv7em-none-eabihf",
        }
    }

    /// Whether programs for it run here.
    pub fn is_host(self) -> bool {
        self == Self::host()
    }

    /// The end of the name of a program.
    pub fn program_suffix(self) -> &'static str {
        match self.system {
            System::Windows { .. } => ".exe",
            System::Wasm => ".wasm",
            _ => "",
        }
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.triple())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_targets_are_read_and_written() {
        for (name, triple) in [
            ("x86_64-unknown-linux-gnu", "x86_64-linux-gnu"),
            ("linux-arm64", "aarch64-linux-gnu"),
            ("aarch64-apple-darwin", "arm64-apple-macos11"),
            ("arm64-apple-ios-simulator", "arm64-apple-ios14-simulator"),
            ("x86_64-pc-windows-msvc", "x86_64-pc-windows-msvc"),
            ("x86_64-w64-mingw32", "x86_64-w64-windows-gnu"),
            ("wasm32-unknown-unknown", "wasm32-unknown-unknown"),
            ("aarch64-linux-android", "aarch64-linux-android24"),
        ] {
            let target = Target::parse(name).expect(name);
            assert_eq!(target.triple(), triple);
            assert_eq!(Target::parse(triple).map(|t| t.arch), Some(target.arch));
        }
        assert_eq!(Target::parse("plan9"), None);
    }
}
