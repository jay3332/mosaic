//! Whole programs without a C compiler: an object file with the functions of a program for the command line, and the call of a linker.
//!
//! The core in C and what is around `main` were compiled together with this crate, for the system that it was built for. So programs can only be
//! made for that one.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, error, fmt, fs, io};

use cranelift_codegen::isa;
use cranelift_module::{DataDescription, DataId, Linkage, Module as Output, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};
use mosaic_low::form::{FnId, Module, Stmt, StmtKind};
use mosaic_low::with_stack;

use crate::func::Found;
use crate::write::{Error, flags, write, write_address};

/// The core in C and the `main` of the process, compiled as for a released program.
const CORE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/libmosaic_command.a"));

/// The name of the description of the program in `command.c`.
const HERE: &str = "mosc_command_here";

/// What a program for the command line says about itself.
#[derive(Clone, Debug, Default)]
pub struct About {
    /// Its identifier, as in `com.example.count`.
    pub id: String,
    /// The name of the app.
    pub name: String,
    /// The title of the app.
    pub title: String,
    /// The version, or an empty text.
    pub version: String,
    /// The paths of the source files, by their numbers in [`Stmt::at`].
    pub files: Vec<String>,
}

/// Whether programs can be made here.
pub const IS_POSSIBLE: bool = cfg!(all(
    target_os = "linux",
    target_env = "gnu",
    any(target_arch = "x86_64", target_arch = "aarch64")
));

/// The object file of a program whose `main` takes the arguments and gives the exit code.
pub fn object(module: &Module, main: FnId, about: &About) -> Result<Vec<u8>, Error> {
    // The code generator calls itself as deep as the code is nested.
    with_stack(|| write_object(module, main, about))
}

fn write_object(module: &Module, main: FnId, about: &About) -> Result<Vec<u8>, Error> {
    // Not only for this computer, as the C isn't either.
    let target = isa::lookup(target_lexicon::Triple::host()).map_err(|e| Error(e.to_string()))?;
    let target = target.finish(flags()?).map_err(|e| Error(e.to_string()))?;
    let mut builder = ObjectBuilder::new(target, "program", default_libcall_names())?;
    // So that the linker can leave out what nobody uses.
    builder.per_function_section(true);
    builder.per_data_object_section(true);
    let mut out = ObjectModule::new(builder);
    let (ids, _) = write(module, &mut out)?;

    let mut here = DataDescription::new();
    here.define(vec![0; 56].into_boxed_slice());
    here.set_align(8);
    let texts = [&about.id, &about.name, &about.title, &about.version];
    for (i, text) in texts.into_iter().enumerate() {
        let id = write_text(&mut out, text)?;
        write_address(&mut out, &mut here, 8 * i as u32, Found::Data(id));
    }
    let used = files(module);
    if let Some(last) = used.last() {
        let mut table = DataDescription::new();
        table.define(vec![0; 8 * (*last as usize + 1)].into_boxed_slice());
        table.set_align(8);
        for file in used {
            let path = about.files.get(file as usize).map_or("", String::as_str);
            let id = write_text(&mut out, path)?;
            write_address(&mut out, &mut table, 8 * file, Found::Data(id));
        }
        let id = out.declare_anonymous_data(false, false)?;
        out.define_data(id, &table)?;
        write_address(&mut out, &mut here, 32, Found::Data(id));
    }
    write_address(&mut out, &mut here, 40, Found::Func(ids.funcs[main]));
    // `takes` in `command.c`.
    if module.funcs[main]
        .sign
        .params
        .first()
        .is_some_and(|p| p.owner)
    {
        let mut bytes = vec![0; 56];
        bytes[48] = 1;
        here.init = cranelift_module::Init::Bytes {
            contents: bytes.into_boxed_slice(),
        };
    }
    let id = out.declare_data(HERE, Linkage::Export, false, false)?;
    out.define_data(id, &here)?;
    out.finish().emit().map_err(|e| Error(e.to_string()))
}

/// A text as C has it.
fn write_text(out: &mut ObjectModule, text: &str) -> Result<DataId, Error> {
    let mut data = DataDescription::new();
    data.define([text.as_bytes(), b"\0"].concat().into_boxed_slice());
    let id = out.declare_anonymous_data(false, false)?;
    out.define_data(id, &data)?;
    Ok(id)
}

/// The numbers of the source files that a stop can name.
fn files(module: &Module) -> BTreeSet<u32> {
    fn add(stmts: &[Stmt], found: &mut BTreeSet<u32>) {
        for stmt in stmts {
            if stmt.at != 0 {
                found.insert(stmt.at >> 20);
            }
            match &stmt.kind {
                StmtKind::If(_, a, b) => {
                    add(a, found);
                    add(b, found);
                }
                StmtKind::Switch(_, _, cases, other) => {
                    cases.iter().for_each(|(_, body)| add(body, found));
                    add(other, found);
                }
                StmtKind::Loop { body, next } => {
                    add(body, found);
                    add(next, found);
                }
                StmtKind::Block(body) => add(body, found),
                _ => {}
            }
        }
    }
    let mut found = BTreeSet::new();
    module.funcs.iter().for_each(|f| add(&f.body, &mut found));
    found
}

/// Why a program wasn't linked.
#[derive(Debug)]
pub enum LinkError {
    /// No linker is here. These were looked for.
    NoLinker(Vec<String>),
    /// A library of the system isn't here.
    NoLibrary(&'static str),
    /// The linker has found something wrong.
    Failed(String),
    /// A file can't be read or written.
    File(PathBuf, io::Error),
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoLinker(tried) => {
                write!(f, "there is no linker. Looked for {}", tried.join(", "))
            }
            Self::NoLibrary(name) => write!(f, "`{name}` isn't in the folders of the system"),
            Self::Failed(said) => write!(f, "the linker doesn't make a program of it:\n{said}"),
            Self::File(path, error) => write!(f, "`{}`: {error}", path.display()),
        }
    }
}
impl error::Error for LinkError {}

/// Linkers that take the options of GNU's, the fastest one first.
const LINKERS: [&str; 3] = ["mold", "ld.lld", "ld"];

/// Where the libraries of the system are.
const FOLDERS: &[&str] = if cfg!(target_arch = "x86_64") {
    &[
        "/lib/x86_64-linux-gnu",
        "/usr/lib/x86_64-linux-gnu",
        "/lib64",
        "/usr/lib64",
        "/lib",
        "/usr/lib",
    ]
} else {
    &[
        "/lib/aarch64-linux-gnu",
        "/usr/lib/aarch64-linux-gnu",
        "/lib64",
        "/usr/lib64",
        "/lib",
        "/usr/lib",
    ]
};

/// What starts programs on a system, which every program names.
const LOADER: &str = if cfg!(target_arch = "x86_64") {
    "/lib64/ld-linux-x86-64.so.2"
} else {
    "/lib/ld-linux-aarch64.so.1"
};

/// The libraries of the system that the core and `mosaic_rt` call. They are named as programs load them, because the files that a linker usually
/// reads come with a C compiler. In later versions of glibc, the last two are empty.
const LIBRARIES: [(&str, bool); 5] = [
    ("libc.so.6", true),
    ("libm.so.6", true),
    ("libgcc_s.so.1", true),
    ("libpthread.so.0", false),
    ("libdl.so.2", false),
];

/// Makes a program of an object file, the core, and `library`, which is `libmosaic_rt.a` for the command line. What the linker reads goes into
/// `cache` meanwhile.
pub fn link(object: &[u8], library: &Path, program: &Path, cache: &Path) -> Result<(), LinkError> {
    let named = env::var("MOSAIC_LINKER").ok().filter(|l| !l.is_empty());
    let tried = named.map_or_else(|| LINKERS.map(str::to_owned).to_vec(), |name| vec![name]);
    let linker = tried.iter().find(|name| is_there(name));
    let Some(linker) = linker else {
        return Err(LinkError::NoLinker(tried));
    };
    let folder = cache.join(format!("quick-{}", std::process::id()));
    fs::create_dir_all(&folder).map_err(|e| LinkError::File(folder.clone(), e))?;
    let done = link_in(&folder, linker, object, library, program);
    _ = fs::remove_dir_all(&folder);
    done
}

fn link_in(
    folder: &Path,
    linker: &str,
    object: &[u8],
    library: &Path,
    program: &Path,
) -> Result<(), LinkError> {
    let put = |name: &str, bytes: &[u8]| {
        let path = folder.join(name);
        match fs::write(&path, bytes) {
            Ok(()) => Ok(path),
            Err(error) => Err(LinkError::File(path, error)),
        }
    };
    let mut command = Command::new(linker);
    command
        .args(["-pie", "-dynamic-linker", LOADER, "-o"])
        .arg(program)
        .args(["--gc-sections", "--eh-frame-hdr", "--strip-all"])
        .args(["-z", "relro", "-z", "now", "-z", "noexecstack"])
        .arg(put("program.o", object)?)
        .arg(put("core.a", CORE)?)
        .arg(library)
        .arg("--as-needed")
        // `__tls_get_addr`, for what `library` keeps for each thread.
        .arg(LOADER);
    for (name, is_needed) in LIBRARIES {
        let mut paths = FOLDERS.iter().map(|folder| Path::new(folder).join(name));
        match paths.find(|path| path.is_file()) {
            Some(path) => _ = command.arg(path),
            None if is_needed => return Err(LinkError::NoLibrary(name)),
            None => {}
        }
    }
    let done = command
        .output()
        .map_err(|error| LinkError::File(linker.into(), error))?;
    if done.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&done.stderr).trim().to_owned();
    Err(LinkError::Failed(said))
}

/// Whether a command is here: a path, or a name in one of the folders of `PATH`.
fn is_there(name: &str) -> bool {
    if name.contains('/') {
        return Path::new(name).is_file();
    }
    let paths = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&paths).any(|folder| folder.join(name).is_file())
}
