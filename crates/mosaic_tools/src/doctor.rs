//! What is installed that Mosaic can use, and what is missing for which target.

mod install;
mod system;
#[cfg(test)]
mod tests;

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::answer::Answer;
use crate::style::{Style, prose, width};

use install::{Package, Packages};
pub use system::{Os, System};

/// What works on a computer.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Doctor {
    /// `Linux x86_64`
    pub system: String,
    /// What programs can be made for.
    pub targets: Vec<Need>,
    /// What isn't about a target.
    pub others: Vec<Need>,
}

/// Something that needs other programs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Need {
    /// `web`, `android`, …
    pub name: &'static str,
    /// What is there: `clang 18.1.3`.
    pub found: Vec<String>,
    /// What isn't. If nothing is missing, all is ready.
    pub missing: Vec<Missing>,
}

/// Something that isn't there.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Missing {
    /// What it is.
    pub what: String,
    /// A command that installs it, or where to get it. Nothing if that isn't possible on this system.
    pub install: Option<String>,
}

impl Need {
    fn new(name: &'static str) -> Self {
        Self {
            name,
            found: Vec::new(),
            missing: Vec::new(),
        }
    }

    fn lacks(&mut self, what: impl Into<String>, install: impl Into<Option<String>>) {
        self.missing.push(Missing {
            what: what.into(),
            install: install.into(),
        });
    }

    /// Whether nothing is missing.
    pub fn is_ready(&self) -> bool {
        self.missing.is_empty()
    }
}

/// Looks at a computer.
pub fn doctor(system: &System) -> Doctor {
    let packages = Packages::of(system);
    let examine = Examine { system, packages };
    let mut targets = vec![examine.web(), examine.exact_web()];
    targets.extend(examine.desktop());
    targets.push(examine.android());
    targets.push(examine.ios());
    if !system.has_source {
        // An installed command brings along what programs for its own system are linked with.
        let own = system.os.target();
        let others = targets.iter_mut().filter(|need| {
            let is_possible = need.missing.iter().all(|missing| missing.install.is_some());
            need.name != "web" && need.name != own && is_possible
        });
        for need in others {
            need.lacks(SOURCE, crate::build::FROM_SOURCE.to_owned());
        }
    }
    Doctor {
        system: system.describe(),
        targets,
        others: vec![examine.repositories(), examine.rust()],
    }
}

/// What an installed command doesn't have.
const SOURCE: &str = "Mosaic from its source, with Rust";

struct Examine<'a> {
    system: &'a System,
    packages: Packages,
}

impl Examine<'_> {
    fn web(&self) -> Need {
        let mut need = Need::new("web");
        need.found.push("needs nothing".into());
        need
    }

    /// Programs as WebAssembly, for `.exact` in `targets`.
    fn exact_web(&self) -> Need {
        let mut need = Need::new("web, exact");
        if let Some(zig) = self.system.version_of("zig") {
            need.found.push(zig);
            return need;
        }
        let clang = self.system.program("clang").filter(|clang| {
            // The one from Apple can't do it.
            self.system
                .output(clang, &["--print-targets"])
                .is_some_and(|targets| targets.contains("wasm32"))
        });
        match clang {
            Some(clang) => need.found.push(self.system.version("clang", &clang)),
            None => need.lacks(
                "a `clang` that makes WebAssembly",
                self.packages.install(Package::Clang),
            ),
        }
        match self.system.program("wasm-ld") {
            Some(linker) => need.found.push(self.system.version("wasm-ld", &linker)),
            // It comes with the other one.
            None if !need.missing.is_empty() => {}
            None => need.lacks("`wasm-ld`", self.packages.install(Package::Clang)),
        }
        need
    }

    /// The three systems, the one of this computer first.
    fn desktop(&self) -> Vec<Need> {
        let mut all = vec![Os::Linux, Os::MacOs, Os::Windows];
        all.sort_by_key(|os| *os != self.system.os);
        all.into_iter()
            .map(|os| {
                let mut need = Need::new(os.target());
                if os == self.system.os {
                    self.own_compiler(&mut need);
                } else {
                    self.other_compiler(os, &mut need);
                }
                if os == Os::Linux && self.system.os == Os::Linux {
                    self.window_libraries(&mut need);
                }
                need
            })
            .collect()
    }

    /// A C compiler for this computer.
    fn own_compiler(&self, need: &mut Need) {
        if self.system.os == Os::MacOs {
            // Running `clang` without the tools opens a window that asks to install them.
            let tools = self.system.program("xcode-select");
            let is_there = tools.and_then(|select| self.system.output(&select, &["-p"]));
            if is_there.is_none() {
                need.lacks(
                    "the command line tools of Xcode",
                    "xcode-select --install".to_owned(),
                );
                return;
            }
        }
        let names: &[&str] = match self.system.os {
            Os::Windows => &["cl", "clang", "zig"],
            _ => &["clang", "gcc", "cc", "zig"],
        };
        if let Some(found) = names.iter().find_map(|name| self.system.version_of(name)) {
            need.found.push(found);
        } else if let Some(studio) = self.system.visual_studio() {
            need.found.push(studio);
        } else {
            let package = match self.system.os {
                // It has everything in one piece.
                Os::Windows => Package::Zig,
                _ => Package::Clang,
            };
            need.lacks("a C compiler", self.packages.install(package));
        }
    }

    /// A compiler for another system.
    fn other_compiler(&self, os: Os, need: &mut Need) {
        if os == Os::MacOs {
            need.lacks("a Mac with Xcode", None);
            return;
        }
        let names: &[&str] = match os {
            Os::Windows => &["zig", "x86_64-w64-mingw32-gcc"],
            _ => &["zig"],
        };
        match names.iter().find_map(|name| self.system.version_of(name)) {
            Some(found) => need.found.push(found),
            None => {
                let package = match os {
                    Os::Windows => Package::Mingw,
                    _ => Package::Zig,
                };
                let what = format!("a C compiler for {}", os.name());
                need.lacks(what, self.packages.install(package));
            }
        }
    }

    /// What windows need on Linux when a program runs.
    fn window_libraries(&self, need: &mut Need) {
        let has = |name| self.system.has_library(name);
        let kinds = [
            ("X11", has("libX11.so")),
            ("Wayland", has("libwayland-client.so")),
        ];
        let found: Vec<_> = kinds
            .iter()
            .filter(|(_, has)| *has)
            .map(|(n, _)| *n)
            .collect();
        if found.is_empty() {
            let install = self.packages.install(Package::WindowLibraries);
            need.lacks("the libraries of X11 or Wayland, to show windows", install);
        } else {
            need.found.push(found.join(" and "));
        }
    }

    fn android(&self) -> Need {
        let mut need = Need::new("android");
        let Some(sdk) = self.system.android_sdk() else {
            need.lacks("the Android SDK", self.packages.install(Package::Android));
            return need;
        };
        need.found.push(format!("SDK in {}", sdk.display()));
        let mut parts = Vec::new();
        for (folder, name, part) in [
            ("ndk", "NDK", "ndk;27.2.12479018"),
            ("build-tools", "build tools", "build-tools;35.0.0"),
            ("platforms", "platform", "platforms;android-35"),
        ] {
            match self.system.newest_in(&sdk.join(folder)) {
                Some(version) => need.found.push(format!("{name} {version}")),
                None => parts.push(format!("\"{part}\"")),
            }
        }
        if !sdk.join("platform-tools").is_dir() && self.system.program("adb").is_none() {
            parts.push("\"platform-tools\"".into());
        }
        if !parts.is_empty() {
            let what = if parts.len() == 1 { "a part" } else { "parts" };
            need.lacks(
                format!("{what} of the Android SDK"),
                format!("sdkmanager {}", parts.join(" ")),
            );
        }
        match self.system.program("javac") {
            Some(java) => need.found.push(self.system.version("JDK", &java)),
            None => need.lacks("a JDK", self.packages.install(Package::Jdk)),
        }
        need
    }

    fn ios(&self) -> Need {
        let mut need = Need::new("ios");
        if self.system.os != Os::MacOs {
            need.lacks("a Mac with Xcode", None);
            return need;
        }
        // The command line tools alone have no SDK for phones.
        let xcrun = self.system.program("xcrun");
        let sdk = xcrun.and_then(|xcrun| {
            self.system
                .output(&xcrun, &["--sdk", "iphoneos", "--show-sdk-version"])
        });
        match sdk {
            Some(version) => need.found.push(format!("SDK {}", version.trim())),
            None => need.lacks(
                "Xcode",
                "from the App Store: https://apps.apple.com/app/xcode/id497799835".to_owned(),
            ),
        }
        need
    }

    /// Packages that others publish come from repositories.
    fn repositories(&self) -> Need {
        let mut need = Need::new("dependencies from repositories");
        match self.system.version_of("git") {
            Some(git) => need.found.push(git),
            None => need.lacks("`git`", self.packages.install(Package::Git)),
        }
        need
    }

    fn rust(&self) -> Need {
        let mut need = Need::new("extern rust");
        match self.system.version_of("cargo") {
            Some(cargo) => need.found.push(cargo),
            None => need.lacks("`cargo`", self.packages.install(Package::Rust)),
        }
        need
    }
}

impl Answer for Doctor {
    fn text(&self, style: Style) -> String {
        let version = env!("CARGO_PKG_VERSION");
        let title = style.bold(&format!("mosaic {version}"));
        let mut out = format!("{title} on {}\n", self.system);
        for (heading, needs) in [("programs for", &self.targets), ("also", &self.others)] {
            out.push_str(&format!("\n{heading}\n"));
            let column = needs.iter().map(|need| width(need.name)).max().unwrap_or(0);
            for need in needs {
                let name = format!("{:column$}", need.name);
                let (mark, name) = if need.is_ready() {
                    (style.good("ready  "), style.bold(&name))
                } else if need.missing.iter().any(|missing| missing.install.is_some()) {
                    (style.warning("missing"), style.bold(&name))
                } else {
                    (style.dim("not here"), style.dim(&name))
                };
                let mark = format!("{mark}{}", " ".repeat(8 - width(&mark)));
                let indent = 2 + 8 + 2 + column + 2;
                let mut lines = Vec::new();
                if need.is_ready() {
                    lines.push(style.dim(&need.found.join(", ")));
                }
                for missing in &need.missing {
                    let what = prose(&missing.what, style);
                    lines.push(match &missing.install {
                        Some(_) => what,
                        None => format!("needs {what}"),
                    });
                    lines.extend(
                        missing
                            .install
                            .as_ref()
                            .map(|install| format!("  {}", style.name(install))),
                    );
                }
                let lines = lines.join(&format!("\n{}", " ".repeat(indent)));
                out.push_str(&format!("  {mark}  {name}  {lines}\n"));
            }
        }
        out
    }

    fn json(&self) -> Json {
        let needs = |needs: &[Need]| {
            let needs = needs.iter().map(|need| {
                let missing = need.missing.iter().map(|missing| {
                    obj! { "what" => missing.what.as_str(), "install" => missing.install.as_deref() }
                });
                obj! {
                    "name" => need.name,
                    "ready" => need.is_ready(),
                    "found" => need.found.iter().map(String::as_str).collect::<Vec<_>>(),
                    "missing" => Json::Arr(missing.collect()),
                }
            });
            Json::Arr(needs.collect())
        };
        obj! {
            "ok" => true,
            "version" => env!("CARGO_PKG_VERSION"),
            "system" => self.system.as_str(),
            "targets" => needs(&self.targets),
            "others" => needs(&self.others),
        }
    }
}
