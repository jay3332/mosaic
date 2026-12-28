//! Finding programs and libraries.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

/// A computer, as far as [`doctor`](super::doctor) looks at it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct System {
    /// Its system.
    pub os: Os,
    /// Its processor: `x86_64`, `aarch64`.
    pub arch: String,
    /// Where programs are, as in `PATH`.
    pub programs: Vec<PathBuf>,
    /// Where libraries are.
    pub libraries: Vec<PathBuf>,
    /// The folder of the user.
    pub home: Option<PathBuf>,
    /// Whether the source of Mosaic is there, which programs for other systems are linked with a part of.
    pub has_source: bool,
    /// Environment variables that lead to something.
    pub variables: BTreeMap<String, String>,
}

/// An operating system that people develop on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Os {
    /// Linux and its relatives.
    Linux,
    /// macOS
    MacOs,
    /// Windows
    Windows,
}

impl Os {
    /// How people write it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Linux => "Linux",
            Self::MacOs => "macOS",
            Self::Windows => "Windows",
        }
    }

    /// The word in `targets { … }`.
    pub const fn target(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::MacOs => "macos",
            Self::Windows => "windows",
        }
    }
}

/// Variables that lead to an SDK or other programs.
const VARIABLES: &[&str] = &[
    "ANDROID_HOME",
    "ANDROID_SDK_ROOT",
    "LOCALAPPDATA",
    "ProgramFiles(x86)",
];

/// Nothing that prints its version takes longer, unless it waits for somebody.
const PATIENCE: Duration = Duration::from_secs(5);

impl System {
    /// The computer that this runs on.
    pub fn here() -> Self {
        let os = if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::MacOs
        } else {
            Os::Linux
        };
        let arch = env::consts::ARCH;
        let split = |name: &str| -> Vec<PathBuf> {
            env::var_os(name).map_or(Vec::new(), |value| env::split_paths(&value).collect())
        };
        let mut libraries = split("LD_LIBRARY_PATH");
        for folder in ["/lib", "/usr/lib", "/usr/local/lib"] {
            libraries.push(folder.into());
            libraries.push(format!("{folder}64").into());
            libraries.push(format!("{folder}/{arch}-linux-gnu").into());
        }
        // NixOS has none of those.
        libraries.push("/run/current-system/sw/lib".into());
        let variables = VARIABLES
            .iter()
            .filter_map(|name| Some(((*name).to_owned(), env::var(name).ok()?)));
        Self {
            os,
            arch: arch.into(),
            programs: split("PATH"),
            libraries,
            home: env::home_dir(),
            has_source: crate::build::has_source(),
            variables: variables.collect(),
        }
    }

    pub(super) fn describe(&self) -> String {
        format!("{} {}", self.os.name(), self.arch)
    }

    /// Finds a program by its name.
    pub(super) fn program(&self, name: &str) -> Option<PathBuf> {
        let endings: &[&str] = match self.os {
            Os::Windows => &[".exe", ".cmd", ".bat"],
            _ => &[""],
        };
        let places = self
            .programs
            .iter()
            .filter(|folder| !folder.as_os_str().is_empty());
        let mut places = places.flat_map(|folder| {
            endings
                .iter()
                .map(move |ending| folder.join(format!("{name}{ending}")))
        });
        places.find(|place| is_program(place))
    }

    /// `clang 18.1.3`, if there is a program with this name.
    pub(super) fn version_of(&self, name: &str) -> Option<String> {
        Some(self.version(name, &self.program(name)?))
    }

    /// The same for a program that was found.
    pub(super) fn version(&self, name: &str, program: &Path) -> String {
        // `cl` prints it without being asked, and `zig` has another way.
        let options: &[&str] = match name {
            "cl" => &[],
            "zig" => &["version"],
            _ => &["--version"],
        };
        match self
            .output(program, options)
            .and_then(|text| version_in(&text))
        {
            Some(version) => format!("{name} {version}"),
            None => name.into(),
        }
    }

    /// What a program prints, if it ends well and soon.
    pub(super) fn output(&self, program: &Path, options: &[&str]) -> Option<String> {
        let mut child = Command::new(program)
            .args(options)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut output = child.stdout.take()?;
        let reader = thread::spawn(move || {
            let mut text = Vec::new();
            let _ = output.read_to_end(&mut text);
            text
        });
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) if start.elapsed() < PATIENCE => thread::sleep(Duration::from_millis(2)),
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return None;
                }
            }
        };
        let text = reader.join().ok()?;
        status
            .success()
            .then(|| String::from_utf8_lossy(&text).into_owned())
    }

    /// Whether there is a library whose name starts so.
    pub(super) fn has_library(&self, name: &str) -> bool {
        self.libraries.iter().any(|folder| {
            let exact = folder.join(name);
            // Without the files for developers, only names with a version are there.
            exact.exists() || (0..=9).any(|n| folder.join(format!("{name}.{n}")).exists())
        })
    }

    /// The compiler of Microsoft, which isn't in `PATH`.
    pub(super) fn visual_studio(&self) -> Option<String> {
        let programs = self
            .variables
            .get("ProgramFiles(x86)")
            .filter(|_| self.os == Os::Windows)?;
        let find = Path::new(programs).join(r"Microsoft Visual Studio\Installer\vswhere.exe");
        let tools = "Microsoft.VisualStudio.Component.VC.Tools.x86.x64";
        let options = [
            "-latest",
            "-products",
            "*",
            "-requires",
            tools,
            "-property",
            "installationVersion",
        ];
        let version = self.output(&find, &options)?;
        let version = version.trim();
        (!version.is_empty()).then(|| format!("Visual Studio {version}"))
    }

    /// The folder of the Android SDK.
    pub(super) fn android_sdk(&self) -> Option<PathBuf> {
        let named = ["ANDROID_HOME", "ANDROID_SDK_ROOT"].iter();
        let named = named.filter_map(|name| self.variables.get(*name).map(PathBuf::from));
        let usual = match self.os {
            Os::Linux => self.home.as_ref().map(|home| home.join("Android/Sdk")),
            Os::MacOs => self
                .home
                .as_ref()
                .map(|home| home.join("Library/Android/sdk")),
            Os::Windows => {
                let data = self.variables.get("LOCALAPPDATA");
                data.map(|data| Path::new(data).join(r"Android\Sdk"))
            }
        };
        named.chain(usual).find(|folder| folder.is_dir())
    }

    /// The folder with the highest version in another one.
    pub(super) fn newest_in(&self, folder: &Path) -> Option<String> {
        let entries = fs::read_dir(folder).ok()?.flatten();
        let folders = entries.filter(|entry| entry.path().is_dir());
        let names = folders.map(|entry| entry.file_name().to_string_lossy().into_owned());
        names.max_by_key(|name| {
            let numbers = name.split(|c: char| !c.is_ascii_digit());
            numbers
                .filter_map(|n| n.parse::<u32>().ok())
                .collect::<Vec<_>>()
        })
    }
}

fn is_program(place: &Path) -> bool {
    let Ok(data) = fs::metadata(place) else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        data.is_file() && data.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        data.is_file()
    }
}

/// The first thing in a text that looks like a version, such as `18.1.3`.
pub(super) fn version_in(text: &str) -> Option<String> {
    let words = text.split(|c: char| !(c.is_ascii_digit() || c == '.'));
    let is_version = |word: &&str| {
        word.contains('.')
            && word.starts_with(|c: char| c.is_ascii_digit())
            && word.ends_with(|c: char| c.is_ascii_digit())
    };
    words
        .map(|word| word.trim_end_matches('.'))
        .find(is_version)
        .map(str::to_owned)
}
