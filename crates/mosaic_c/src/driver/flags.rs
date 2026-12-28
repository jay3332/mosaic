//! What is asked of compilers and linkers. See the table in `docs/design/native.md`.

use std::path::Path;

use mosaic_ir::Optimize;

use super::compiler::{Compiler, Kind};
use crate::context::{Linked, Options};
use crate::target::System;

fn texts(all: &[&str]) -> Vec<String> {
    all.iter().map(|text| (*text).to_owned()).collect()
}

impl Compiler {
    /// Whether the linker can see all of the program at once.
    fn can_link_whole(&self) -> bool {
        match self.kind {
            Kind::Gcc | Kind::Msvc => true,
            Kind::Clang => {
                self.has_lld || matches!(self.target.system, System::MacOs | System::Ios { .. })
            }
            // Its linker for Windows and macOS can't.
            Kind::Zig => matches!(self.target.system, System::Linux { .. } | System::Wasm),
        }
    }

    fn is_whole(&self, options: &Options) -> bool {
        !options.develop
            && !options.sanitize
            && matches!(options.optimize, Optimize::Speed | Optimize::Size)
            // Its objects are for the linkers of other people.
            && options.library != Some(Linked::Static)
            && self.can_link_whole()
    }

    /// For every file. `core` is the folder with the headers.
    pub(super) fn flags(&self, options: &Options, core: &Path) -> Vec<String> {
        let include = core.join("include").to_string_lossy().into_owned();
        let mut flags;
        if self.is_msvc() {
            flags = texts(&[
                "/nologo",
                "/std:c11",
                "/utf-8",
                "/fp:precise",
                "/Gy",
                "/Gw",
                "/W3",
            ]);
            flags.push(format!("/I{include}"));
            flags.push(match (options.develop, options.optimize) {
                (true, _) => "/Od".into(),
                (_, Optimize::Size | Optimize::Memory) => "/O1".into(),
                _ => "/O2".to_owned(),
            });
            if self.is_whole(options) {
                flags.push("/GL".into());
            }
        } else {
            flags = texts(&[
                "-std=c11",
                "-ffp-contract=off",
                "-fno-math-errno",
                "-fno-trapping-math",
                "-Wall",
                "-Wextra",
            ]);
            flags.push(format!("-I{include}"));
            let level = match options.optimize {
                _ if options.sanitize || options.develop => "-O0",
                Optimize::Balanced => "-O2",
                Optimize::Speed => "-O3",
                Optimize::Size if self.kind == Kind::Gcc && self.gcc_version() < 12 => "-Os",
                Optimize::Size => "-Oz",
                Optimize::Memory => "-Os",
            };
            flags.push(level.into());
            if options.sanitize {
                flags.push("-g1".into());
            } else if options.develop {
                flags.push("-g".into());
            }
            if !options.develop {
                flags.extend(texts(&["-ffunction-sections", "-fdata-sections"]));
            }
            if options.sanitize {
                flags.extend(texts(&[
                    "-fsanitize=address,undefined",
                    "-fno-sanitize-recover=all",
                    "-fno-omit-frame-pointer",
                ]));
                if self.kind != Kind::Gcc {
                    // A library calls functions that say `const char *` for its `const unsigned char *`, and `long` for its `long long`.
                    flags.push("-fno-sanitize=function".into());
                }
            } else if self.kind == Kind::Zig {
                // It turns some of them on by itself.
                flags.push("-fno-sanitize=all".into());
            }
            if self.is_whole(options) {
                flags.push("-flto".into());
            }
            if matches!(self.target.system, System::Linux { .. } | System::Android) {
                // Android loads programs as libraries.
                let code = if options.library.is_some() || self.target.system == System::Android {
                    "-fPIC"
                } else {
                    "-fPIE"
                };
                flags.push(code.into());
            }
        }
        let define = if self.is_msvc() { "/D" } else { "-D" };
        if options.develop {
            flags.push(format!("{define}MOS_DEVELOP"));
        }
        if options.check_core {
            flags.push(format!("{define}MOS_COUNT_BLOCKS"));
        }
        if options.tests {
            flags.push(format!("{define}MOS_TESTS"));
        }
        if options.library.is_some() {
            flags.push(format!("{define}MOS_LIBRARY"));
        }
        flags
    }

    /// For programs that have other threads. The core of the Visual C++ compiler has no atomics, so its programs do everything in place.
    pub(super) fn thread_flags(&self, output: &crate::Output) -> Vec<String> {
        if output.threads && !self.is_msvc() {
            texts(&["-DMOS_THREADS", "-pthread"])
        } else {
            Vec::new()
        }
    }

    /// For the files of the core alone.
    pub(super) fn core_flags(&self, options: &Options) -> Vec<String> {
        if options.sanitize {
            return texts(&["-O1"]);
        }
        // Nobody looks into it while writing a program, so it is always fast.
        if options.develop {
            texts(if self.is_msvc() {
                &["/O2"]
            } else {
                &["-O2", "-g0"]
            })
        } else {
            Vec::new()
        }
    }

    fn gcc_version(&self) -> u32 {
        // `gcc (Ubuntu 13.3.0-6ubuntu2) 13.3.0`
        let first = self.version.lines().next().unwrap_or("");
        first
            .rsplit(' ')
            .next()
            .and_then(|v| v.split('.').next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    }

    pub(super) fn compile_to(&self, object: &Path) -> Vec<String> {
        let object = object.to_string_lossy();
        if self.is_msvc() {
            vec!["/c".into(), format!("/Fo{object}")]
        } else {
            vec!["-c".into(), "-o".into(), object.into_owned()]
        }
    }

    /// Asks which headers a file includes.
    pub(super) fn dependencies(&self, to: &Path) -> Vec<String> {
        if self.is_msvc() {
            Vec::new()
        } else {
            vec![
                "-MD".into(),
                "-MF".into(),
                to.to_string_lossy().into_owned(),
            ]
        }
    }

    /// Without it, GCC gives the parts of each object random names. If somebody else makes the same object and puts it into the cache while this program is
    /// linked, the linker finds other names when it reads the object again, and ends with an internal error.
    pub(super) fn always_the_same(&self, object: &Path) -> Option<String> {
        let name = object.file_stem()?.to_string_lossy();
        (self.kind == Kind::Gcc).then(|| format!("-frandom-seed={name}"))
    }

    pub(super) fn object_suffix(&self) -> &'static str {
        if self.is_msvc() { "obj" } else { "o" }
    }

    pub(super) fn include(&self, folder: &Path) -> String {
        format!(
            "{}{}",
            if self.is_msvc() { "/I" } else { "-I" },
            folder.display()
        )
    }

    pub(super) fn link_folder(&self, folder: &Path) -> String {
        format!(
            "{}{}",
            if self.is_msvc() { "/LIBPATH:" } else { "-L" },
            folder.display()
        )
    }

    pub(super) fn link_library(&self, name: &str) -> String {
        if self.is_msvc() {
            format!("{name}.lib")
        } else {
            format!("-l{name}")
        }
    }

    /// What Rust and [`crate::whole`] name for Microsoft's linker, as this compiler takes it: Clang looks for `kernel32.lib` in this folder.
    pub(super) fn as_link_argument(&self, arg: &str) -> String {
        let is_name = !arg.contains(['/', '\\', ' ']);
        match arg.strip_suffix(".lib") {
            Some(name) if is_name && !self.is_msvc() => format!("-l{name}"),
            _ if arg.starts_with("/defaultlib:") && !self.is_msvc() => format!("-Wl,{arg}"),
            _ => arg.to_owned(),
        }
    }

    /// The file of a library that becomes a part of programs.
    pub(super) fn archive(&self, name: &str) -> String {
        if self.is_msvc() {
            format!("{name}.lib")
        } else {
            format!("lib{name}.a")
        }
    }

    pub(super) fn no_warnings(&self) -> &'static str {
        if self.is_msvc() { "/w" } else { "-w" }
    }

    pub(super) fn link_to(&self, program: &Path) -> Vec<String> {
        let program = program.to_string_lossy();
        if self.is_msvc() {
            vec![format!("/Fe{program}")]
        } else {
            vec!["-o".into(), program.into_owned()]
        }
    }

    /// For the linker, when a page runs the program. `list` says what the page calls.
    pub(super) fn page_flags(&self, options: &Options, list: &Path) -> Vec<String> {
        let mut flags = texts(&["-nostdlib"]);
        if self.is_whole(options) {
            flags.extend(texts(&["-flto", "-Oz"]));
        }
        if self.kind == Kind::Zig {
            // It takes no file with options. The stack is first there already.
            let list = std::fs::read_to_string(list)
                .unwrap_or_default()
                .replace("-z\n", "-z,");
            let options = list.lines().filter(|option| *option != "--stack-first");
            flags.extend(options.map(|option| format!("-Wl,{option}")));
        } else {
            flags.push(format!("-Wl,@{}", list.display()));
        }
        if !options.develop {
            flags.push("-Wl,-s".into());
        }
        flags
    }

    /// For the linker, which is called through the compiler.
    pub(super) fn link_flags(&self, options: &Options) -> Vec<String> {
        if self.is_msvc() {
            return texts(if options.develop {
                &["/nologo", "/link"]
            } else {
                &["/nologo", "/link", "/OPT:REF", "/OPT:ICF"]
            });
        }
        let mut flags = Vec::new();
        if options.sanitize {
            flags.push("-fsanitize=address,undefined".into());
        }
        if self.kind == Kind::Zig && !options.sanitize {
            flags.push("-fno-sanitize=all".into());
        }
        let is_whole = self.is_whole(options);
        if is_whole {
            let level = match options.optimize {
                Optimize::Speed => "-O3",
                _ if self.kind == Kind::Gcc && self.gcc_version() < 12 => "-Os",
                _ => "-Oz",
            };
            flags.extend(["-flto".to_owned(), level.to_owned()]);
            if self.kind == Kind::Clang && self.has_lld {
                flags.push("-fuse-ld=lld".into());
            }
        }
        if options.develop {
            return flags;
        }
        match self.target.system {
            System::MacOs | System::Ios { .. } => flags.push("-Wl,-dead_strip,-S,-x".into()),
            System::Wasm => flags.extend(texts(&["-Wl,--stack-first", "-Wl,--gc-sections", "-s"])),
            _ => {
                flags.push("-Wl,--gc-sections".into());
                if !options.sanitize {
                    flags.push("-s".into());
                }
                if is_whole
                    && options.optimize == Optimize::Size
                    && self.kind == Kind::Clang
                    && self.has_lld
                {
                    flags.push("-Wl,--icf=all".into());
                }
                let is_program = options.library.is_none();
                if is_program
                    && matches!(self.target.system, System::Linux { .. } | System::Android)
                {
                    flags.push("-pie".into());
                }
                if self.target.system == (System::Windows { gnu: true }) {
                    flags.push("-static".into());
                }
            }
        }
        if self.target.system == System::Android {
            // Newer phones have larger pages.
            flags.push("-Wl,-z,max-page-size=16384".into());
        }
        flags
    }
}
