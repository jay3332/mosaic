//! Programs and installers for Windows.

mod cab;
mod cfb;
mod msi;
mod pe;
mod sign;

pub(crate) use msi::msi;

use crate::icon::Icon;
use crate::program::Program;
use crate::{App, Arch, Error, Options, Package, Part};
use std::path::Path;

pub(crate) fn exe(
    app: &App,
    programs: &[&Program],
    options: &Options,
    out: &Path,
) -> Result<Vec<Package>, Error> {
    let icon = Icon::new(app)?;
    let mut all = Vec::new();
    for program in programs {
        let data = finished(app, program, icon.as_ref(), options)?;
        let name = match programs.len() {
            1 => format!("{}.exe", app.command),
            _ => format!("{}-{}.exe", app.command, arch(program.arch)),
        };
        let own = program.data.len() as u64;
        let part = |name: &str, size| Part {
            name: name.to_owned(),
            size,
        };
        let resources = (data.len() as u64).saturating_sub(own);
        let mut parts = vec![part("program", own), part("resources", resources)];
        let unsigned = data.len() as u64;
        let data = sign::sign(data, &name, &app.name, options)?;
        if options.windows_certificate.is_some() {
            let size = (data.len() as u64).saturating_sub(unsigned);
            parts.push(part("signature", size));
        }
        all.push(crate::write(out.join(name), &data, parts)?);
    }
    Ok(all)
}

/// The names that Microsoft uses for processors.
fn arch(arch: Arch) -> &'static str {
    match arch {
        Arch::X86 => "x86",
        Arch::X86_64 => "x64",
        Arch::Arm => "arm",
        Arch::Arm64 => "arm64",
    }
}

/// The program with everything that Windows shows of it.
fn finished(
    app: &App,
    program: &Program,
    icon: Option<&Icon>,
    options: &Options,
) -> Result<Vec<u8>, Error> {
    let mut resources = pe::Resources::default();
    if let Some(icon) = icon {
        let pictures = icon.windows()?;
        // The shell of Mosaic asks for number 1.
        resources.set(pe::GROUP_ICON, 1, crate::icon::directory(&pictures, true));
        for (i, (_, data)) in pictures.into_iter().enumerate() {
            resources.set(pe::ICON, i as u32 + 1, data);
        }
    }
    resources.set(pe::VERSION, 1, pe::version(app));
    resources.set(
        pe::MANIFEST,
        1,
        pe::manifest(app, program.arch).into_bytes(),
    );
    let licenses = app.licenses();
    if !licenses.is_empty() {
        resources.set_named(pe::DATA, "LICENSES", licenses.into_bytes());
    }
    let is_signed_later = options.windows_certificate.is_some();
    pe::with_resources(&program.data, resources, app.has_console, is_signed_later)
        .map_err(|why| Error::program(&program.path, why))
}
