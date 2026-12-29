//! The program that an AppImage begins with. It is that of the AppImage project, because it has to be linked statically with parts for FUSE.

use crate::Error;
use crate::hash::sha256;
use crate::out::{clean, part};
use crate::tool::run;
use std::io::ErrorKind;
use std::path::Path;
use std::process::Command;

/// A fixed version, so that packages don't change by themselves.
const FROM: &str = "https://github.com/AppImage/type2-runtime/releases/download/20251108";

/// The hashes (SHA-256) of the only files that get into packages. With another version, `runtime-notices.txt` has to fit it too.
const KNOWN: [(&str, &str); 4] = [
    (
        "x86_64",
        "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d",
    ),
    (
        "aarch64",
        "00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444",
    ),
    (
        "i686",
        "e72ea0b140a0a16e680713238a6f30aad278b62c4ca17919c554864124515498",
    ),
    (
        "armhf",
        "e9060d37577b8a29914ec12d8740add24e19ff29012fb1fa0f60daf62db0688d",
    ),
];

/// The licenses of what is in it, and where its source is.
pub(super) const NOTICES: &str = include_str!("runtime-notices.txt");

/// Reads it from this folder, where it is put first when it is missing, unless nothing may be downloaded.
pub(super) fn read(folder: &Path, arch: &str, offline: bool) -> Result<Vec<u8>, Error> {
    if folder.as_os_str().is_empty() {
        return Err(crate::no_folder("the start of an AppImage"));
    }
    let name = format!("runtime-{arch}");
    let path = folder.join(&name);
    match std::fs::read(&path) {
        // It ends where its own header says, which is where it looks for the files.
        Ok(data) if is_known(&data, arch) => Ok(data),
        Ok(_) => {
            let why = "isn't the start of an AppImage that Mosaic knows. Without that file, Mosaic gets the right one";
            Err(Error::program(&path, why))
        }
        Err(e) if e.kind() == ErrorKind::NotFound && offline => Err(Error::Missing {
            tool: "the start of an AppImage".to_owned(),
            install: format!("Get {FROM}/{name} as {}", path.display()),
        }),
        Err(e) if e.kind() == ErrorKind::NotFound => get(folder, &name, arch),
        Err(e) => Err(Error::file(&path, e)),
    }
}

fn is_known(data: &[u8], arch: &str) -> bool {
    let hash: String = sha256(data).iter().map(|b| format!("{b:02x}")).collect();
    KNOWN.contains(&(arch, &hash))
}

fn get(folder: &Path, name: &str, arch: &str) -> Result<Vec<u8>, Error> {
    std::fs::create_dir_all(folder).map_err(|e| Error::file(folder, e))?;
    let path = folder.join(name);
    let from = format!("{FROM}/{name}");
    // It gets its name when it is complete and right, also when two of these run at once.
    clean(folder);
    let part = part(folder)?;
    mosaic_base::progress::say(&format!("Gets the start of an AppImage from {from}"));
    let mut curl = Command::new("curl");
    curl.args(["-fsSL", "--proto", "=https", "--connect-timeout", "20"]);
    let install = format!("Get {from} in another way, as {}", path.display());
    let got = run(curl.arg("-o").arg(&part).arg(&from), "`curl`", &install).and_then(|_| {
        let data = std::fs::read(&part).map_err(|e| Error::file(&part, e))?;
        if !is_known(&data, arch) {
            return Err(Error::Tool {
                tool: "Getting the start of an AppImage".into(),
                message: format!("{from} isn't the file that Mosaic knows, so it is not used"),
            });
        }
        std::fs::rename(&part, &path).map_err(|e| Error::file(&path, e))?;
        Ok(data)
    });
    if got.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    got
}
