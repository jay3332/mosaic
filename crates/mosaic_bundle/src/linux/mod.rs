//! Packages for Linux: Debian's, and AppImage.

mod squashfs;
mod tar;

use crate::icon::Icon;
use crate::program::Elf;
use crate::tree::Tree;
use crate::xml::escape;
use crate::zip::gzip;
use crate::{App, Arch, Error, Options, Package, Program};
use std::path::Path;

/// What the shell of Mosaic loads when it runs, if it is there. A desktop has these.
const LOADED: &str = "libwayland-client0, libwayland-cursor0, libxkbcommon0, libx11-6, libx11-xcb1, libxcb1, libxcb-present0, libxcursor1, \
                      libxext6, libxi6, xdg-desktop-portal";

/// Debian's packages of the libraries with which programs are linked most often.
const LIBRARIES: &[(&str, &str)] = &[
    ("libgcc_s.so.1", "libgcc-s1"),
    ("libstdc++.so.6", "libstdc++6"),
    ("libz.so.1", "zlib1g"),
    ("libX11.so.6", "libx11-6"),
    ("libxcb.so.1", "libxcb1"),
    ("libxkbcommon.so.0", "libxkbcommon0"),
    ("libwayland-client.so.0", "libwayland-client0"),
    ("libfontconfig.so.1", "libfontconfig1"),
    ("libfreetype.so.6", "libfreetype6"),
    ("libGL.so.1", "libgl1"),
    ("libEGL.so.1", "libegl1"),
    ("libasound.so.2", "libasound2t64 | libasound2"),
    ("libdbus-1.so.3", "libdbus-1-3"),
    ("libssl.so.3", "libssl3t64 | libssl3"),
    ("libcrypto.so.3", "libssl3t64 | libssl3"),
    ("libsqlite3.so.0", "libsqlite3-0"),
    ("libcurl.so.4", "libcurl4t64 | libcurl4"),
];

/// The folders of `/usr`: the program, its files, the entry in menus, icons and licenses.
fn usr(app: &App, program: &Program, icon: Option<&Icon>, root: &str) -> Result<Tree, Error> {
    let mut tree = Tree::default();
    let name = &app.command;
    let files = app.read_files()?;
    if files.is_empty() {
        tree.program(format!("{root}usr/bin/{name}"), program.data.clone());
    } else {
        // Files are beside the program, as on Windows, so they have a folder of their own.
        let folder = format!("{root}usr/lib/{name}");
        for (file, data) in files {
            if file == name {
                return Err(Error::invalid(
                    "files",
                    "has one with the name of the program",
                ));
            }
            tree.file(format!("{folder}/{file}"), data);
        }
        tree.program(format!("{folder}/{name}"), program.data.clone());
        tree.link(
            format!("{root}usr/bin/{name}"),
            format!("../lib/{name}/{name}"),
        );
    }
    let share = format!("{root}usr/share");
    // Named like the identifier, with which Wayland finds the icon of a window.
    let id = &app.id;
    tree.file(
        format!("{share}/applications/{id}.desktop"),
        desktop(app, icon.is_some()),
    );
    if let Some(icon) = icon {
        for size in [16, 24, 32, 48, 64, 128, 256] {
            let path = format!("{share}/icons/hicolor/{size}x{size}/apps/{id}.png");
            tree.file(path, icon.png(size)?);
        }
        if let Some(svg) = icon.svg() {
            tree.file(format!("{share}/icons/hicolor/scalable/apps/{id}.svg"), svg);
        }
    }
    if let Some(types) = mime_types(app) {
        tree.file(format!("{share}/mime/packages/{id}.xml"), types);
    }
    Ok(tree)
}

/// The entry in menus.
fn desktop(app: &App, has_icon: bool) -> String {
    let mut out = String::from("[Desktop Entry]\nType=Application\n");
    let mut line = |key: &str, value: &str| {
        if !value.is_empty() {
            out.push_str(&format!("{key}={}\n", value.replace('\\', "\\\\")));
        }
    };
    line("Name", app.name.trim());
    line("Comment", app.summary.trim());
    let mut types: Vec<String> = app.file_types.iter().map(|t| t.mime.clone()).collect();
    let schemes = app.url_schemes.iter();
    types.extend(schemes.map(|s| format!("x-scheme-handler/{s}")));
    let opens = if types.is_empty() { "" } else { " %U" };
    line("Exec", &(app.command.clone() + opens));
    if has_icon {
        line("Icon", &app.id);
    }
    line("Terminal", if app.has_console { "true" } else { "false" });
    line("Categories", app.category.names().1);
    line("StartupWMClass", &app.id);
    if !types.is_empty() {
        line("MimeType", &(types.join(";") + ";"));
    }
    out
}

/// The kinds of files that the app has invented.
fn mime_types(app: &App) -> Option<String> {
    let mut out = String::new();
    for kind in app.file_types.iter().filter(|t| t.is_own) {
        out.push_str(&format!(
            "  <mime-type type=\"{}\">\n    <comment>{}</comment>\n",
            escape(&kind.mime),
            escape(&kind.name)
        ));
        for extension in &kind.extensions {
            out.push_str(&format!("    <glob pattern=\"*.{extension}\"/>\n"));
        }
        out.push_str("  </mime-type>\n");
    }
    (!out.is_empty()).then(|| {
        format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <mime-info xmlns=\"http://www.freedesktop.org/standards/shared-mime-info\">\n{out}</mime-info>\n"
        )
    })
}

pub(crate) fn deb(
    app: &App,
    programs: &[&Program],
    options: &Options,
    out: &Path,
) -> Result<Vec<Package>, Error> {
    let name = app.command.to_ascii_lowercase().replace('_', "-");
    if name.len() < 2 {
        let why = "needs at least two letters for a package of Debian";
        return Err(Error::invalid("command", why));
    }
    if app.email.is_empty() {
        let why = "is empty, and packages for Debian have to name an address";
        return Err(Error::invalid("email", why));
    }
    let icon = Icon::new(app)?;
    let mut all = Vec::new();
    for program in programs {
        let arch = match program.arch {
            Arch::X86 => "i386",
            Arch::X86_64 => "amd64",
            Arch::Arm => "armhf",
            Arch::Arm64 => "arm64",
        };
        let mut tree = usr(app, program, icon.as_ref(), "")?;
        let licenses = app.licenses();
        if !licenses.is_empty() {
            tree.file(format!("usr/share/doc/{name}/copyright"), licenses);
        }
        let parts = tree.parts();
        let size: u64 = parts.iter().map(|p| p.size).sum();
        let mut control = Tree::default();
        control.file("control", control_file(app, &name, arch, program, size)?);

        let mut data = b"!<arch>\n".to_vec();
        for (member, content) in [
            ("debian-binary", b"2.0\n".to_vec()),
            (
                "control.tar.gz",
                gzip(&tar::archive(&control, options.time)),
            ),
            ("data.tar.gz", gzip(&tar::archive(&tree, options.time))),
        ] {
            let time = options.time;
            let length = content.len();
            let head = format!(
                "{member:<16}{time:<12}{:<6}{:<6}{:<8}{length:<10}`\n",
                0, 0, 100644
            );
            data.extend(head.as_bytes());
            data.extend(content);
            data.resize(data.len().next_multiple_of(2), b'\n');
        }
        let path = out.join(format!("{name}_{}_{arch}.deb", app.version));
        all.push(crate::write(path, &data, parts)?);
    }
    Ok(all)
}

fn control_file(
    app: &App,
    name: &str,
    arch: &str,
    program: &Program,
    size: u64,
) -> Result<String, Error> {
    let elf = Elf::new(&program.data).and_then(|e| e.needs());
    let needs = elf.ok_or_else(|| Error::program(&program.path, "is damaged"))?;
    let mut depends = Vec::new();
    if let Some((major, minor)) = needs.glibc {
        depends.push(format!("libc6 (>= {major}.{minor})"));
    }
    for library in &needs.libraries {
        // Parts of glibc.
        let base = library.split(".so").next().unwrap_or("");
        if matches!(base, "libc" | "libm" | "libdl" | "libpthread" | "librt")
            || base.starts_with("ld-")
        {
            continue;
        }
        let package = LIBRARIES.iter().find(|l| l.0 == library);
        match package {
            Some((_, package)) => depends.push((*package).to_owned()),
            // It is named by hand.
            None if !app.debian_depends.is_empty() => {}
            None => {
                let why = format!(
                    "is linked with {library}. Name the package of Debian that has it in `debian_depends`"
                );
                return Err(Error::program(&program.path, why));
            }
        }
    }
    depends.extend(app.debian_depends.iter().map(|d| d.trim().to_owned()));
    depends.dedup();

    let publisher = match app.publisher.trim() {
        "" => app.name.trim(),
        name => name,
    };
    let mut out = String::new();
    let mut line = |key: &str, value: &str| {
        if !value.is_empty() {
            out.push_str(&format!("{key}: {value}\n"));
        }
    };
    line("Package", name);
    line("Version", &app.version);
    line("Architecture", arch);
    line(
        "Maintainer",
        &format!("{} <{}>", publisher.replace(['<', '>'], ""), app.email),
    );
    line("Installed-Size", &size.div_ceil(1024).to_string());
    line("Depends", &depends.join(", "));
    if !app.has_console {
        line("Recommends", LOADED);
    }
    line(
        "Section",
        if app.category == crate::Category::Games {
            "games"
        } else {
            "utils"
        },
    );
    line("Priority", "optional");
    line("Homepage", &app.website);
    let summary = match app.summary.trim() {
        "" => app.name.trim(),
        text => text,
    };
    line("Description", summary);
    // More of it is indented by a space, and a dot stands for an empty line.
    for text in app.description.trim().lines().map(str::trim) {
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        out.push_str(&format!(" {}\n", if text.is_empty() { "." } else { &text }));
    }
    Ok(out)
}

pub(crate) fn appimage(
    app: &App,
    programs: &[&Program],
    options: &Options,
    out: &Path,
) -> Result<Vec<Package>, Error> {
    let icon = Icon::new(app)?;
    let mut all = Vec::new();
    for program in programs {
        let arch = match program.arch {
            Arch::X86 => "i686",
            Arch::X86_64 => "x86_64",
            Arch::Arm => "armhf",
            Arch::Arm64 => "aarch64",
        };
        let start = runtime(&options.appimage_runtimes, arch)?;
        let mut tree = usr(app, program, icon.as_ref(), "")?;
        let id = &app.id;
        tree.link("AppRun", format!("usr/bin/{}", app.command));
        tree.file(format!("{id}.desktop"), desktop(app, icon.is_some()));
        if let Some(icon) = &icon {
            tree.file(format!("{id}.png"), icon.png(256)?);
            tree.link(".DirIcon", format!("{id}.png"));
        }
        let licenses = app.licenses();
        if !licenses.is_empty() {
            tree.file(format!("usr/share/doc/{}/copyright", app.command), licenses);
        }
        let mut parts = tree.parts();
        parts.push(crate::Part {
            name: "start of an AppImage".to_owned(),
            size: start.len() as u64,
        });
        let mut data = start;
        data.extend(
            squashfs::image(&tree, options.time)
                .ok_or_else(|| Error::invalid("files", "are too large for an AppImage"))?,
        );
        let path = out.join(format!("{}-{}-{arch}.AppImage", app.command, app.version));
        let package = crate::write(path, &data, parts)?;
        crate::tree::make_program(&package.path, true)
            .map_err(|e| Error::file(&package.path, e))?;
        all.push(package);
    }
    Ok(all)
}

/// The program that an AppImage begins with. It is that of the AppImage project, because it has to be linked statically with parts for FUSE.
fn runtime(folder: &Path, arch: &str) -> Result<Vec<u8>, Error> {
    let name = format!("runtime-{arch}");
    let path = folder.join(&name);
    let mut data = match std::fs::read(&path) {
        Ok(data) => data,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // A fixed version, so that packages don't change by themselves.
            let from = "https://github.com/AppImage/type2-runtime/releases/download/20251108";
            let install = format!(
                "This gets it: curl -fL --create-dirs -o \"{}\" {from}/{name}",
                path.display()
            );
            let tool = format!("The program `{name}`, which starts an AppImage,");
            return Err(Error::Missing { tool, install });
        }
        Err(e) => return Err(Error::file(&path, e)),
    };
    // It looks for the files where its own header says that it ends.
    let size = Elf::new(&data).map(|e| e.size as usize);
    match size {
        Some(size) if data.get(8..11) == Some(b"AI\x02") && size >= data.len() => {
            data.resize(size, 0);
            Ok(data)
        }
        _ => Err(Error::program(&path, "isn't the start of an AppImage")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FileType;

    #[test]
    fn menus_learn_what_it_opens() {
        let mut app = App::new("To-do", "com.example.todo", "1");
        assert!(desktop(&app, true).contains("\nExec=to-do\nIcon=com.example.todo\n"));
        assert_eq!(mime_types(&app), None);
        app.url_schemes = vec!["todo".into()];
        app.file_types = vec![FileType {
            name: "List & more".into(),
            extensions: vec!["todo".into()],
            mime: "application/x-todo".into(),
            is_own: true,
        }];
        let text = desktop(&app, false);
        assert!(text.contains("\nExec=to-do %U\n") && !text.contains("Icon"));
        assert!(text.contains("\nMimeType=application/x-todo;x-scheme-handler/todo;\n"));
        let types = mime_types(&app).unwrap();
        assert!(types.contains("List &amp; more") && types.contains("*.todo"));
    }
}
