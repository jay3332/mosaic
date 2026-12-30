//! What a program for a chip is made of, and playing one on this computer.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::cache::{self, Cache};
use super::compiler::{Compiler, Kind};
use super::error::Error;
use super::hash::Hash;
use super::{core, in_parallel, output};
use crate::Output;
use crate::target::{System, Target};

macro_rules! files {
    ($($name:literal)*) => {
        &[$(($name, include_str!(concat!("../../device/", $name)))),*]
    };
}

/// The runtime for chips.
const FILES: &[(&str, &str)] = files! {
    "assets.h"
    "board.h"
    "computer/board.c"
    "heap.c"
    "layout.c"
    "paint.c"
    "scene.c"
    "scene.h"
    "system.c"
    "texts.c"
};

/// How the C is compiled. `board.h` says the same to people.
const FLAGS: &[&str] = &[
    "-std=gnu11",
    "-O1",
    "-w",
    "-ffp-contract=off",
    "-DMOS_CHUNK=1024",
    "-ffunction-sections",
    "-fdata-sections",
    "-Idevice",
    "-Icore/include",
];

/// What is only for a program that is played: the heap is the one that `device/computer/board.c` counts.
const COUNTED: &[&str] = &[
    "-Dmalloc=board_malloc",
    "-Dcalloc=board_calloc",
    "-Drealloc=board_realloc",
    "-Dfree=board_free",
];

/// How many pixels a device paints at a time, unless its project says otherwise: `MCU_WIDTH` and `MCU_LINES` in `board.h`.
pub const PAINTED_AT_ONCE: (u32, u32) = (320, 16);

/// Every file of the project for a board, by its path with `/`: the program, the runtime and the core. `assets` has the letters and icons, as
/// `device/assets.h` says.
pub fn project(program: &Output, assets: &str) -> Vec<(String, String)> {
    let own = (program.files.iter()).map(|file| (format!("program/{}", file.name), &*file.text));
    let own = own.chain([("program/assets.c".to_owned(), assets)]);
    let device = (FILES.iter()).map(|(name, text)| (format!("device/{name}"), *text));
    let core = core::files().map(|(name, text)| (format!("core/{name}"), text));
    own.chain(device)
        .chain(core)
        .map(|(name, text)| (name, text.to_owned()))
        .collect()
}

/// Compiles such a project for this computer, together with the board that `device/computer/board.c` plays, and gives the program. It is in the
/// cache if nothing has changed.
///
/// # Errors
///
/// When there is no compiler, or it doesn't accept something.
pub fn play(files: &[(String, String)], cache: &Path) -> Result<PathBuf, Error> {
    let compiler = Compiler::find(Target::host())?;
    if compiler.kind == Kind::Msvc {
        return Err(Error::Compile {
            file: "device".to_owned(),
            message:
                "The runtime for devices needs clang or gcc, and not the compiler of Visual Studio."
                    .to_owned(),
        });
    }
    let cache = Cache::open(cache)?;
    let base = Hash::new()
        .and(compiler.identity().as_bytes())
        .all((FLAGS.iter().chain(COUNTED)).map(|flag| flag.as_bytes()));
    let of = |(name, text): &(String, String)| [name.clone(), text.clone()];
    let whole = files.iter().flat_map(of).collect::<Vec<_>>();
    let program = cache.path(
        base.all(whole.iter().map(String::as_bytes)),
        &format!("device{}", Target::host().program_suffix()),
    );
    if program.exists() {
        cache::touch(&program);
        return Ok(program);
    }
    let folder = cache.temporary("device");
    let made = made(files, &compiler, &cache, base, &folder, &program);
    _ = std::fs::remove_dir_all(&folder);
    made?;
    cache.clean();
    Ok(program)
}

fn made(
    files: &[(String, String)],
    compiler: &Compiler,
    cache: &Cache,
    base: Hash,
    folder: &Path,
    program: &Path,
) -> Result<(), Error> {
    for (name, text) in files {
        let path = folder.join(name);
        let parent = path.parent().unwrap_or(folder);
        std::fs::create_dir_all(parent).map_err(|e| Error::file(parent, &e))?;
        std::fs::write(&path, text).map_err(|e| Error::file(&path, &e))?;
    }
    let (sources, headers): (Vec<_>, Vec<_>) = files
        .iter()
        .partition(|(name, _)| Path::new(name).extension().is_some_and(|e| e == "c"));
    let base =
        base.all((headers.iter()).flat_map(|(name, text)| [name.as_bytes(), text.as_bytes()]));
    let objects = in_parallel(&sources, |(name, text)| {
        let object = cache.path(base.and(name.as_bytes()).and(text.as_bytes()), "device.o");
        if object.exists() {
            cache::touch(&object);
            return Ok(object);
        }
        let new = cache.temporary("o");
        let mut command = compiler.command();
        command.current_dir(folder).args(FLAGS).args(COUNTED);
        command.arg("-c").arg(name).arg("-o").arg(&new);
        let done = output(&mut command)?;
        if !done.is_fine {
            _ = std::fs::remove_file(&new);
            return Err(Error::Compile {
                file: name.clone(),
                message: done.text,
            });
        }
        cache::take(&new, &object)?;
        Ok(object)
    })?;
    let new = cache.temporary("program");
    let mut command = compiler.command();
    command.args(&objects).arg("-o").arg(&new);
    command.args(linking(compiler));
    let done = output(&mut command)?;
    if !done.is_fine {
        _ = std::fs::remove_file(&new);
        return Err(Error::Link { message: done.text });
    }
    cache::take(&new, program)
}

/// What the linker is told. The core has more in it than a device can do. What the program doesn't use must not ask for it.
fn linking(compiler: &Compiler) -> &'static [&'static str] {
    match compiler.target.system {
        System::MacOs => &["-Wl,-dead_strip"],
        System::Linux { .. } => &["-Wl,--gc-sections", "-lm", "-lpthread"],
        // Clang calls the linker of Visual Studio, unless it came with the libraries of MinGW, as gcc and zig do. It looks for everything first,
        // and only then leaves out what nobody uses.
        System::Windows { .. }
            if compiler.kind == Kind::Clang && !compiler.version.contains("windows-gnu") =>
        {
            &["-Wl,/OPT:REF,/FORCE:UNRESOLVED"]
        }
        // Without `-static`, the program would need libraries that only the folder of the compiler has.
        System::Windows { .. } => &["-Wl,--gc-sections", "-static", "-lm"],
        _ => &["-Wl,--gc-sections", "-lm"],
    }
}

/// The names `mos_…` that stand before a bracket in a line of C, in order.
fn called(line: &str) -> impl Iterator<Item = &str> {
    line.split('(').filter_map(|part| {
        let start = part.rfind(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        let name = &part[start.map_or(0, |at| at + 1)..];
        name.starts_with("mos_").then_some(name)
    })
}

/// Functions that programs can call and that neither the core nor the runtime for chips has, of those in this C.
pub(crate) fn missing(program: &Output) -> BTreeSet<String> {
    let begins = |line: &&str| line.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
    let (mut declared, mut there) = (BTreeSet::new(), BTreeSet::new());
    for (name, text) in core::files().chain(FILES.iter().copied()) {
        for line in text.lines().filter(begins) {
            let line = line.split("//").next().unwrap_or(line).trim_end();
            // A definition begins at the start of a line, and a declaration ends with one.
            if line.ends_with(';') && !line.contains('{') {
                if name.ends_with(".h") {
                    declared.extend(called(line));
                }
            } else {
                there.extend(called(line).next());
            }
        }
    }
    let lines = program.files.iter().flat_map(|file| file.text.lines());
    let mut used: BTreeSet<&str> = BTreeSet::new();
    for line in lines {
        // Also functions whose address is taken.
        let names = line.split(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        used.extend(names.filter(|name| name.starts_with("mos_")));
    }
    used.into_iter()
        .filter(|name| declared.contains(name) && !there.contains(name))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_of_the_runtime_is_listed() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("device");
        let mut there = Vec::new();
        for folder in ["", "computer/"] {
            for file in std::fs::read_dir(root.join(folder)).unwrap().flatten() {
                let name = file.file_name().into_string().unwrap();
                if name.ends_with(".c") || name.ends_with(".h") {
                    there.push(format!("{folder}{name}"));
                }
            }
        }
        there.sort();
        let listed: Vec<_> = FILES.iter().map(|(name, _)| (*name).to_owned()).collect();
        assert_eq!(there, listed);
    }

    #[test]
    fn each_linker_gets_its_own_words() {
        let linked = |kind, target: &str, version: &str| {
            let compiler = Compiler {
                kind,
                path: Vec::new(),
                version: version.into(),
                target: Target::parse(target).expect("a target"),
                has_lld: false,
            };
            linking(&compiler).join(" ")
        };
        let windows = "x86_64-pc-windows-msvc";
        let of_microsoft = linked(Kind::Clang, windows, "Target: x86_64-pc-windows-msvc");
        assert_eq!(of_microsoft, "-Wl,/OPT:REF,/FORCE:UNRESOLVED");
        for (kind, version) in [
            (Kind::Clang, "Target: x86_64-w64-windows-gnu"),
            (Kind::Gcc, "gcc.exe (Rev2, Built by MSYS2 project) 14.2.0"),
            (Kind::Zig, "clang version 19.1.0"),
        ] {
            let linked = linked(kind, windows, version);
            assert_eq!(linked, "-Wl,--gc-sections -static -lm", "{version}");
        }
        let linux = linked(Kind::Gcc, "x86_64-unknown-linux-gnu", "");
        assert_eq!(linux, "-Wl,--gc-sections -lm -lpthread");
        let mac = linked(Kind::Clang, "aarch64-apple-darwin", "");
        assert_eq!(mac, "-Wl,-dead_strip");
    }

    #[test]
    fn as_much_is_painted_as_the_header_says() {
        let (_, header) = FILES.iter().find(|(name, _)| *name == "board.h").unwrap();
        let (width, lines) = PAINTED_AT_ONCE;
        assert!(header.contains(&format!("#define MCU_WIDTH {width}\n")));
        assert!(header.contains(&format!("#define MCU_LINES {lines}\n")));
    }

    #[test]
    fn what_nobody_has_is_found() {
        let text = "static void f(void) {\n  mos_time();\n  mos_http_send(1);\n  mos_str_keep(s);\n  mos_node_new(0, 0, 1, x);\n}\n";
        let output = Output {
            files: vec![crate::File {
                name: "a.c".into(),
                text: text.into(),
            }],
            ..Output::default()
        };
        let found: Vec<_> = missing(&output).into_iter().collect();
        assert_eq!(found, ["mos_http_send"]);
    }
}
