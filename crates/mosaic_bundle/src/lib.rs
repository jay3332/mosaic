//! Makes packages from finished programs: `.app` and `.dmg`, `.exe` and `.msi`, `.deb` and AppImage, `.apk` and `.aab`, and a project with
//! which Xcode makes an `.ipa`.
//!
//! Nearly everything is written here and not by tools of the systems, so a package for one system can be made on another. The [README](https://github.com/jay3332/mosaic/blob/main/crates/mosaic_bundle/README.md)
//! lists what each kind needs.
//!
//! ```no_run
//! use mosaic_bundle::{App, Kind, Options, Program, bundle};
//!
//! let app = App {
//!     icon: Some(std::fs::read("icon.svg")?),
//!     ..App::new("To-do", "com.example.todo", "1.2.0")
//! };
//! let programs = [Program::read("target/release/todo".as_ref())?];
//! for made in bundle(&app, &programs, Kind::Dmg, &Options::default(), "dist".as_ref())? {
//!     println!("{}: {} bytes", made.path.display(), made.size);
//! }
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#![forbid(unsafe_code)]

mod android;
mod app;
mod error;
mod hash;
mod icon;
mod linux;
mod macos;
mod out;
mod program;
mod tool;
mod tree;
mod windows;
mod xml;
mod zip;

pub use android::{AndroidLibrary, Signing, android_library, classes_dex};
pub use app::{App, Category, File, FileType, JavaPart, Permission};
pub use error::Error;
pub use macos::{IosLibrary, ios_library, simulated_rights};
pub use program::{Arch, Program, System};
pub use zip::zlib;

use std::path::{Path, PathBuf};

/// The kinds of packages.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A folder that macOS shows as one program, for all given processors at once, with an ad-hoc signature.
    MacApp,
    /// A disk image with the `.app` and a link to the folder of applications.
    Dmg,
    /// The program itself with its icon, version and manifest, one for each processor. An app with [`App::files`] needs an installer.
    Exe,
    /// An installer for all users of a computer with Windows, one for each processor.
    Msi,
    /// A package for Debian, Ubuntu and their relatives, one for each processor.
    Deb,
    /// One file that runs on most distributions of Linux, one for each processor. [`Package::glibc`] says what the system has to have at least.
    AppImage,
    /// An app for Android, for all given processors at once.
    Apk,
    /// What Google Play wants instead of an `.apk`, for all given processors at once.
    Aab,
    /// A folder with a project for Xcode that contains the finished program, signs it, and makes an `.ipa`.
    IosProject,
}

impl Kind {
    /// All of them.
    pub const ALL: [Kind; 9] = [
        Kind::MacApp,
        Kind::Dmg,
        Kind::Exe,
        Kind::Msi,
        Kind::Deb,
        Kind::AppImage,
        Kind::Apk,
        Kind::Aab,
        Kind::IosProject,
    ];

    /// What people call it.
    pub fn name(self) -> &'static str {
        match self {
            Kind::MacApp => ".app",
            Kind::Dmg => ".dmg",
            Kind::Exe => ".exe",
            Kind::Msi => ".msi",
            Kind::Deb => ".deb",
            Kind::AppImage => "AppImage",
            Kind::Apk => ".apk",
            Kind::Aab => ".aab",
            Kind::IosProject => "Xcode project",
        }
    }

    /// The system whose programs go into it.
    pub fn system(self) -> System {
        match self {
            Kind::MacApp | Kind::Dmg => System::MacOs,
            Kind::Exe | Kind::Msi => System::Windows,
            Kind::Deb | Kind::AppImage => System::Linux,
            Kind::Apk | Kind::Aab => System::Android,
            Kind::IosProject => System::Ios,
        }
    }
}

/// What isn't about the app but about this computer and this build.
#[derive(Clone, Debug)]
pub struct Options {
    /// With what packages for Android are signed.
    pub signing: Signing,
    /// The name or the hash of a "Developer ID Application" certificate in the keychain, with which `codesign` signs for macOS. It needs a Mac
    /// and asks Apple for the time. `-` is a signature without an identity, but with the hardened runtime that notarizing needs, to try whether
    /// the program works with it. Without one, the signature is made here and is only good for this computer.
    pub mac_identity: Option<String>,
    /// The name that `notarytool store-credentials` has given to an account. With it, packages for macOS are sent to Apple to be notarized.
    pub notary_profile: Option<String>,
    /// The hash (SHA-1) or the name of a certificate in the user's store of Windows, with which `signtool` signs programs and installers.
    pub windows_certificate: Option<String>,
    /// A library through which `signtool` signs with a certificate that is somewhere else, such as Microsoft's for its cloud, instead of or with
    /// the certificate above.
    pub windows_dlib: Option<PathBuf>,
    /// The file that tells this library what to sign with. One needs the other.
    pub windows_metadata: Option<PathBuf>,
    /// The server that says when something was signed for Windows, so that the signature stays good when the certificate ends.
    pub windows_timestamp: Option<String>,
    /// The folder for the programs `runtime-x86_64`, `runtime-aarch64` and others of the AppImage project, which start an AppImage. When the one
    /// that is needed is missing, it is downloaded.
    pub appimage_runtimes: PathBuf,
    /// Downloads nothing. What would have to be is an error.
    pub offline: bool,
    /// What Mosaic has in Java for Android as a finished `classes.dex`. Without it, it is compiled, which needs a JDK and Android's SDK.
    pub android_dex: Option<PathBuf>,
    /// The time that is written into packages, in seconds since 1970. It doesn't come from the clock, so that the same input gives the same
    /// package.
    pub time: u32,
}

impl Default for Options {
    /// Signs with what the environment names: `MOSAIC_MACOS_IDENTITY`, `MOSAIC_MACOS_NOTARY_PROFILE`, `MOSAIC_WINDOWS_CERTIFICATE`,
    /// `MOSAIC_WINDOWS_DLIB`, `MOSAIC_WINDOWS_METADATA`, `MOSAIC_WINDOWS_TIMESTAMP`, and what [`Signing::from_env`] reads. The test key for
    /// Android is in the user's folder for data, and what can be had again in that for caches.
    fn default() -> Options {
        let text = |name| var(name).map(|v| v.to_string_lossy().into_owned());
        let server = || "http://timestamp.digicert.com".to_owned();
        Options {
            signing: Signing::from_env(&folder(
                "Library/Application Support",
                "XDG_DATA_HOME",
                ".local/share",
            )),
            mac_identity: text("MOSAIC_MACOS_IDENTITY"),
            notary_profile: text("MOSAIC_MACOS_NOTARY_PROFILE"),
            windows_certificate: text("MOSAIC_WINDOWS_CERTIFICATE"),
            windows_dlib: var("MOSAIC_WINDOWS_DLIB").map(PathBuf::from),
            windows_metadata: var("MOSAIC_WINDOWS_METADATA").map(PathBuf::from),
            windows_timestamp: text("MOSAIC_WINDOWS_TIMESTAMP").or_else(|| Some(server())),
            appimage_runtimes: folder("Library/Caches", "XDG_CACHE_HOME", ".cache"),
            offline: false,
            android_dex: None,
            // The first day of 2026.
            time: 1_767_225_600,
        }
    }
}

/// Only a folder of the user will do for this, and there is none.
pub(crate) fn no_folder(what: &str) -> Error {
    let name = if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "HOME"
    };
    Error::Missing {
        tool: format!("A folder for {what}"),
        install: format!("Set {name}, or name one in `Options`"),
    }
}

fn var(name: &str) -> Option<std::ffi::OsString> {
    std::env::var_os(name).filter(|v| !v.is_empty())
}

/// A folder of the user for files of Mosaic: on macOS and Linux below the home folder, if no variable names another one. Nothing when the
/// environment doesn't have the home folder: in one for everybody, others could have put files.
fn folder(mac: &str, name: &str, linux: &str) -> PathBuf {
    let home = || var("HOME").map(PathBuf::from);
    let base = if cfg!(windows) {
        var("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home().map(|h| h.join(mac))
    } else {
        var(name)
            .map(PathBuf::from)
            .or_else(|| home().map(|h| h.join(linux)))
    };
    base.map(|b| b.join("mosaic")).unwrap_or_default()
}

/// Something that was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    /// The file, or the folder for [`Kind::MacApp`] and [`Kind::IosProject`].
    pub path: PathBuf,
    /// Its size in bytes, for folders that of all files in it.
    pub size: u64,
    /// What is in it, with sizes before compression, the largest first.
    pub parts: Vec<Part>,
    /// For an AppImage, the oldest version of glibc with which it starts. It is that of the system on which its programs were linked, if they
    /// use something from it, so they are best built on the oldest system that they are for.
    pub glibc: Option<(u32, u32)>,
    /// For an AppImage, the libraries that the system has to have, because it is linked with them and they aren't in [`App::files`].
    pub libraries: Vec<String>,
    /// What isn't an error and may still be wrong, each a sentence for the developer.
    pub warnings: Vec<String>,
}

impl Package {
    fn new(path: PathBuf, size: u64, parts: Vec<Part>) -> Package {
        Package {
            path,
            size,
            parts,
            glibc: None,
            libraries: Vec::new(),
            warnings: Vec::new(),
        }
    }
}

/// A part of a package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    /// Its path inside of the package.
    pub name: String,
    /// Its size in bytes before compression.
    pub size: u64,
}

/// Makes packages of one kind in the folder `out`, which is created when it is missing. Files with the same names are replaced.
///
/// `programs` may contain programs for other systems, which are left out. The kinds that hold one processor give a package for each.
pub fn bundle(
    app: &App,
    programs: &[Program],
    kind: Kind,
    options: &Options,
    out: &Path,
) -> Result<Vec<Package>, Error> {
    if let Some(error) = app.check(&[kind]).into_iter().next() {
        return Err(error);
    }
    let programs = program::choose(programs, kind.system())?;
    if out.exists() && !out.is_dir() {
        let why = "is a file, and the result needs a folder";
        let error = std::io::Error::new(std::io::ErrorKind::NotADirectory, why);
        return Err(Error::file(out, error));
    }
    std::fs::create_dir_all(out).map_err(|e| Error::file(out, e))?;
    let mut made = match kind {
        Kind::MacApp => macos::app(app, &programs, options, out),
        Kind::Dmg => macos::dmg(app, &programs, options, out),
        Kind::Exe => windows::exe(app, &programs, options, out),
        Kind::Msi => windows::msi(app, &programs, options, out),
        Kind::Deb => linux::deb(app, &programs, options, out),
        Kind::AppImage => linux::appimage(app, &programs, options, out),
        Kind::Apk => android::apk(app, &programs, options, out),
        Kind::Aab => android::aab(app, &programs, options, out),
        Kind::IosProject => macos::ios_project(app, &programs, out),
    }?;
    let warnings = icon::Icon::new(app)?.map_or(Vec::new(), |i| i.warnings());
    made.iter_mut().for_each(|m| m.warnings = warnings.clone());
    Ok(made)
}

/// Writes a package that is one file.
fn write(path: PathBuf, data: &[u8], mut parts: Vec<Part>) -> Result<Package, Error> {
    // An AppImage is started itself.
    let is_program = path.extension().is_some_and(|e| e == "AppImage");
    out::file(&path, data, is_program)?;
    parts.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    Ok(Package::new(path, data.len() as u64, parts))
}
