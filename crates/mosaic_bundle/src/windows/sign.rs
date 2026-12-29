//! Signatures for Windows, by Microsoft's `signtool`.

use crate::tool::{Folder, newest, run};
use crate::{Error, Options};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Whether there is something to sign with.
pub(super) fn is_on(options: &Options) -> Result<bool, Error> {
    match (&options.windows_dlib, &options.windows_metadata) {
        (Some(_), Some(_)) => Ok(true),
        (None, None) => Ok(options.windows_certificate.is_some()),
        _ => Err(Error::Key(
            "for Windows is in a cloud, and that needs both MOSAIC_WINDOWS_DLIB and MOSAIC_WINDOWS_METADATA".into(),
        )),
    }
}

/// Signs a program or an installer, if there is something to sign with. Windows shows `title` when it asks whether to run it.
pub(super) fn sign(
    data: Vec<u8>,
    name: &str,
    title: &str,
    options: &Options,
) -> Result<Vec<u8>, Error> {
    if !is_on(options)? {
        return Ok(data);
    }
    let folder = Folder::new()?;
    let path = folder.path().join(name);
    std::fs::write(&path, data).map_err(|e| Error::file(&path, e))?;
    let mut command = Command::new(signtool());
    command.args(["sign", "/fd", "SHA256", "/d", title]);
    if let Some(certificate) = &options.windows_certificate {
        // Windows shows the hash of a certificate with spaces.
        let hash = certificate.replace(' ', "");
        if hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            command.args(["/sha1", &hash]);
        } else {
            command.args(["/n", certificate]);
        }
    }
    if let (Some(library), Some(metadata)) = (&options.windows_dlib, &options.windows_metadata) {
        mosaic_base::progress::say(&format!(
            "Signs {name} through {}, which may go online",
            library.display()
        ));
        command.arg("/dlib").arg(library).arg("/dmdf").arg(metadata);
    }
    if let Some(server) = &options.windows_timestamp {
        mosaic_base::progress::say(&format!("Gets the time for the signature from {server}"));
        command.args(["/tr", server, "/td", "SHA256"]);
    }
    let install = match cfg!(windows) {
        true => "This installs it: winget install Microsoft.WindowsSDK.10.0.26100",
        false => "Only Windows has it. Make this package there, or without a certificate",
    };
    run(command.arg(&path), "`signtool`", install)?;
    std::fs::read(&path).map_err(|e| Error::file(&path, e))
}

/// It belongs to the SDK of Windows, which doesn't put it where programs are looked for.
fn signtool() -> PathBuf {
    let name = PathBuf::from("signtool");
    let Some(programs) = std::env::var_os("ProgramFiles(x86)") else {
        return name;
    };
    let found = std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|p| p.join("signtool.exe").is_file()));
    if found {
        return name;
    }
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "arm64",
        _ => "x86",
    };
    let kits = Path::new(&programs).join("Windows Kits/10/bin");
    newest(&kits, &format!("{arch}/signtool.exe")).unwrap_or(name)
}
