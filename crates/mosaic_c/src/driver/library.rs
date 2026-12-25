//! Libraries for other programs: one file with everything in it, from which they see only what the header has.

use std::fmt::Write;
use std::path::Path;
use std::process::Command;

use super::cache::Cache;
use super::compiler::{Compiler, Kind};
use super::error::Error;
use super::{Build, Done, Object, output, rust};
use crate::target::System;

/// What puts files together to a static library.
enum Archiver {
    /// `ar` of GNU or LLVM, which reads a script.
    Ar(Vec<String>),
    /// `libtool` of Apple.
    Libtool(Vec<String>),
    /// `lib` of Visual Studio.
    Lib,
}

impl Archiver {
    /// The one that belongs to a compiler.
    fn of(compiler: &Compiler) -> Self {
        let mut path = compiler.path.clone();
        if compiler.is_msvc() {
            return Self::Lib;
        }
        if matches!(compiler.target.system, System::MacOs | System::Ios { .. })
            && cfg!(target_os = "macos")
        {
            // `xcrun --sdk iphoneos clang …`
            path.truncate(path.iter().position(|part| part == "clang").unwrap_or(0));
            path.push("libtool".into());
            return Self::Libtool(path);
        }
        if compiler.kind == Kind::Zig {
            path.truncate(path.iter().position(|part| part == "cc").unwrap_or(1));
            path.push("ar".into());
            return Self::Ar(path);
        }
        // That of GNU, which may be there for another compiler, spoils what Clang makes for Windows.
        let of_llvm = path[0].strip_suffix("clang");
        let of_gnu = path[0].strip_suffix("gcc");
        let is_there = |name: &str| Command::new(name).arg("--version").output().is_ok();
        let names = of_llvm.map(|start| format!("{start}llvm-ar"));
        let names = names
            .into_iter()
            .chain(of_gnu.map(|start| format!("{start}ar")));
        let mut names = names.chain(["llvm-ar".to_owned(), "ar".to_owned()]);
        Self::Ar(vec![
            names
                .find(|name| is_there(name))
                .unwrap_or_else(|| "ar".into()),
        ])
    }
}

impl Build<'_> {
    /// Makes a static library of the program, the core and the library with the windows.
    pub(super) fn archive(
        &self,
        compiler: &Compiler,
        cache: &Cache,
        objects: &[Object],
        rust: &rust::Crate,
        made: &Path,
    ) -> Result<Done, Error> {
        let given = self
            .link
            .iter()
            .map(Path::new)
            .filter(|path| path.is_file());
        let archives: Vec<&Path> = given.chain(rust.archive.as_deref()).collect();
        let command = |path: &[String]| {
            let mut command = Command::new(&path[0]);
            command.args(&path[1..]);
            command
        };
        let objects = objects.iter().map(|object| object.path.as_path());
        match Archiver::of(compiler) {
            Archiver::Lib => {
                let mut command = Command::new("lib");
                command
                    .arg("/nologo")
                    .arg(format!("/OUT:{}", made.display()));
                output(command.args(archives).args(objects))
            }
            Archiver::Libtool(path) => {
                let mut command = command(&path);
                command
                    .args(["-static", "-no_warning_for_no_symbols", "-o"])
                    .arg(made);
                output(command.args(archives).args(objects))
            }
            Archiver::Ar(path) => {
                // A script can't have every name, so everything gets a short one.
                let folder = cache.temporary("archive");
                std::fs::create_dir_all(&folder).map_err(|e| Error::file(&folder, &e))?;
                let mut script = "CREATE made.a\n".to_owned();
                let files = archives.into_iter().map(|path| (path, "a", "ADDLIB"));
                for (i, (from, end, word)) in files
                    .chain(objects.map(|path| (path, "o", "ADDMOD")))
                    .enumerate()
                {
                    let name = format!("m{i}.{end}");
                    let to = folder.join(&name);
                    std::fs::hard_link(from, &to)
                        .or_else(|_| std::fs::copy(from, &to).map(|_| ()))
                        .map_err(|e| Error::file(from, &e))?;
                    _ = writeln!(script, "{word} {name}");
                }
                script.push_str("SAVE\nEND\n");
                let text = folder.join("script");
                std::fs::write(&text, script).map_err(|e| Error::file(&text, &e))?;
                let input = std::fs::File::open(&text).map_err(|e| Error::file(&text, &e))?;
                let mut command = command(&path);
                let done = output(command.current_dir(&folder).arg("-M").stdin(input));
                let moved = std::fs::rename(folder.join("made.a"), made);
                _ = std::fs::remove_dir_all(&folder);
                let done = done?;
                if done.is_fine {
                    moved.map_err(|e| Error::file(made, &e))?;
                }
                Ok(done)
            }
        }
    }

    /// Changes the arguments for the linker so that they make a library that is loaded, with only the names of the header. `folder` is for files that
    /// the linker reads, and `made` is the library.
    pub(super) fn share(
        &self,
        compiler: &Compiler,
        folder: &Path,
        made: &Path,
        args: &mut Vec<String>,
    ) -> Result<(), Error> {
        // A program for Android is a library, too, and this is what the Java in it calls.
        let of_android = vec!["Java_dev_mosaic_MosaicActivity_main".to_owned()];
        let names = self
            .output
            .header
            .as_ref()
            .map_or(&of_android, |header| &header.symbols);
        let write = |name: &str, text: String| {
            let path = folder.join(name);
            std::fs::write(&path, text).map_err(|e| Error::file(&path, &e))?;
            Ok::<_, Error>(path.to_string_lossy().into_owned())
        };
        let own = self
            .program
            .file_name()
            .map_or(String::new(), |name| name.to_string_lossy().into_owned());
        let lines = |start: &str, end: &str| -> String {
            names
                .iter()
                .map(|name| format!("{start}{name}{end}\n"))
                .collect()
        };
        match compiler.target.system {
            System::MacOs | System::Ios { .. } => {
                let list = write("exports.txt", lines("_", ""))?;
                args.extend([
                    "-dynamiclib".to_owned(),
                    format!("-Wl,-exported_symbols_list,{list}"),
                    format!("-Wl,-install_name,@rpath/{own}"),
                ]);
                args.extend(names.iter().map(|name| format!("-Wl,-u,_{name}")));
            }
            System::Windows { gnu } => {
                let list = write("exports.def", format!("EXPORTS\n{}", lines("  ", "")))?;
                if gnu {
                    // Everything that the library needs comes from the system.
                    args.extend(["-shared".to_owned(), list]);
                } else {
                    let for_linker = made.with_extension("lib");
                    let wishes = [
                        format!("/DEF:{list}"),
                        format!("/IMPLIB:{}", for_linker.display()),
                    ];
                    if compiler.is_msvc() {
                        args.insert(0, "/LD".into());
                        args.extend(wishes);
                    } else {
                        args.push("-shared".into());
                        args.extend(wishes.map(|wish| format!("-Wl,{wish}")));
                    }
                }
            }
            _ => {
                let list = write(
                    "exports.map",
                    format!("{{\nglobal:\n{}local:\n  *;\n}};\n", lines("  ", ";")),
                )?;
                args.retain(|arg| arg != "-shared" && arg != "-pie");
                args.extend([
                    "-shared".to_owned(),
                    format!("-Wl,--version-script={list}"),
                    format!("-Wl,-soname,{own}"),
                ]);
                args.extend(names.iter().map(|name| format!("-Wl,-u,{name}")));
            }
        }
        Ok(())
    }
}
