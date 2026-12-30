//! Packages for macOS, and the project for iOS.

mod dmg;
mod hfs;
mod identity;
mod ios;
mod library;
mod project;
mod sign;

pub(crate) use ios::ios_project;
pub use ios::simulated_rights;
pub use library::{IosLibrary, ios_library};

use crate::icon::Icon;
use crate::tree::Tree;
use crate::xml::{Dict, Plist};
use crate::{App, Error, FileType, Options, Package, Permission, Program};
use identity::Identity;
use mosaic_base::decompose;
use std::path::Path;

pub(crate) fn app(
    app: &App,
    programs: &[&Program],
    options: &Options,
    out: &Path,
) -> Result<Vec<Package>, Error> {
    let identity = Identity::new(options)?;
    let mut tree = contents(app, programs, identity.is_some())?;
    if let Some(identity) = &identity {
        identity.app(app, &mut tree, true)?;
    }
    let path = out.join(app.file_name() + ".app");
    crate::out::folder(&path, &tree, |old| is_this(old, &app.id))?;
    let parts = tree.parts();
    let size = parts.iter().map(|p| p.size).sum();
    Ok(vec![Package::new(path, size, parts)])
}

pub(crate) fn dmg(
    app: &App,
    programs: &[&Program],
    options: &Options,
    out: &Path,
) -> Result<Vec<Package>, Error> {
    let identity = Identity::new(options)?;
    let mut bundle = contents(app, programs, identity.is_some())?;
    if let Some(identity) = &identity {
        identity.app(app, &mut bundle, false)?;
    }
    let parts = bundle.parts();
    let name = app.file_name();
    let mut tree = Tree::default();
    for (path, node) in bundle.0 {
        tree.0.insert(format!("{name}.app/{path}"), node);
    }
    tree.link("Applications", "/Applications");
    let volume = hfs::volume(&name, &tree, options.time)?;
    let mut image = dmg::image(&volume);
    let file = format!("{name}-{}.dmg", app.version);
    if let Some(identity) = &identity {
        image = identity.image(&file, &image)?;
    }
    Ok(vec![crate::write(out.join(file), &image, parts)?])
}

/// Only this app is replaced, not one of the same name.
fn is_this(path: &Path, id: &str) -> Result<(), Error> {
    if !path.exists() && !path.is_symlink() {
        return Ok(());
    }
    let info = std::fs::read(path.join("Contents/Info.plist")).unwrap_or_default();
    let info = String::from_utf8_lossy(&info);
    let found = info.split_once("<key>CFBundleIdentifier</key>");
    let wanted = format!("<string>{id}</string>");
    if found.is_some_and(|f| f.1.trim_start().starts_with(&wanted)) {
        return Ok(());
    }
    let why = format!("is there already and isn't the app `{id}`, so it is not replaced");
    Err(Error::file(
        path,
        std::io::Error::new(std::io::ErrorKind::AlreadyExists, why),
    ))
}

/// Everything in the `.app`, with an ad-hoc signature.
fn contents(app: &App, programs: &[&Program], is_signed_later: bool) -> Result<Tree, Error> {
    let icon = Icon::new(app)?;
    let mut tree = Tree::default();
    let documents = |t: &FileType| match t.is_own {
        true => document(t).with("LSItemContentTypes", vec![type_id(app, t)]),
        false => document(t)
            .with("CFBundleTypeExtensions", t.extensions.clone())
            .with("CFBundleTypeMIMETypes", vec![t.mime.as_str()]),
    };
    let documents = app.file_types.iter().map(|t| documents(t).into());
    let mut info = common_info(app, documents.collect());
    if icon.is_some() {
        info.set("CFBundleIconFile", "AppIcon");
    }
    let (major, minor) = oldest(programs.iter().copied(), (11, 0));
    info.set("LSMinimumSystemVersion", format!("{major}.{minor}"));
    let category = app.category.names().0;
    info.set(
        "LSApplicationCategoryType",
        format!("public.app-category.{category}"),
    );
    info.set("NSHighResolutionCapable", true);
    info.set("NSPrincipalClass", "NSApplication");
    info.set("NSSupportsAutomaticGraphicsSwitching", true);
    if !app.copyright.is_empty() {
        info.set("NSHumanReadableCopyright", app.copyright.as_str());
    }
    let info = Plist::from(info).file();

    if let Some(icon) = &icon {
        tree.file("Contents/Resources/AppIcon.icns", icon.icns()?);
    }
    for (name, data) in app.read_files()? {
        // As a disk image has it, or the file there wouldn't be the one that is in the signature.
        tree.given(format!("Contents/Resources/{}", decompose(name)), data);
    }
    for (name, data) in reasons_in_languages(app) {
        tree.file(format!("Contents/Resources/{name}"), data);
    }
    let licenses = app.licenses();
    if !licenses.is_empty() {
        tree.file("Contents/Resources/Licenses.txt", licenses);
    }
    let resources = sign::resources(&tree);

    let mut signed = Vec::new();
    for program in programs {
        let one = sign::program(&program.data, &app.id, &info, &resources, is_signed_later)
            .map_err(|why| Error::program(&program.path, why))?;
        signed.push((program.arch, one));
    }
    tree.program(
        format!("Contents/MacOS/{}", app.command),
        sign::universal(signed),
    );
    tree.file("Contents/Info.plist", info);
    tree.file("Contents/PkgInfo", "APPL????");
    tree.file("Contents/_CodeSignature/CodeResources", resources);
    Ok(tree)
}

/// The oldest system on which all of these programs run, and also the shell of Mosaic, whose README names the version. A program can say an
/// older one, because linkers have their own that they take when they aren't told any.
fn oldest<'a>(programs: impl Iterator<Item = &'a Program>, shell: (u32, u32)) -> (u32, u32) {
    programs.filter_map(|p| p.oldest).fold(shell, Ord::max)
}

/// What the property lists of macOS and iOS have in common. `documents` are the kinds of files that it opens.
fn common_info(app: &App, documents: Vec<Plist>) -> Dict {
    let mut info = Dict::new()
        .with("CFBundleDevelopmentRegion", app.languages[0].as_str())
        .with("CFBundleDisplayName", app.name.as_str())
        .with("CFBundleExecutable", app.command.as_str())
        .with("CFBundleIdentifier", app.id.as_str())
        .with("CFBundleInfoDictionaryVersion", "6.0")
        .with("CFBundleLocalizations", app.languages.clone())
        .with("CFBundleName", app.name.as_str())
        .with("CFBundlePackageType", "APPL")
        .with("CFBundleShortVersionString", app.version.as_str())
        .with("CFBundleVersion", app.build.to_string());
    if !app.file_types.is_empty() {
        let own = app.file_types.iter().filter(|t| t.is_own);
        let own: Vec<Plist> = own
            .map(|t| declaration(t, &type_id(app, t), &t.extensions).into())
            .collect();
        info.set("CFBundleDocumentTypes", documents);
        if !own.is_empty() {
            info.set("UTExportedTypeDeclarations", own);
        }
    }
    if !app.url_schemes.is_empty() {
        let schemes = Dict::new()
            .with("CFBundleURLName", app.id.as_str())
            .with("CFBundleURLSchemes", app.url_schemes.clone());
        info.set("CFBundleURLTypes", vec![Plist::from(schemes)]);
    }
    for (permission, reason) in &app.permissions {
        let keys = keys(*permission);
        keys.iter().for_each(|key| info.set(key, reason.as_str()));
    }
    info
}

/// Where the property lists have the reason for a permission.
fn keys(permission: Permission) -> &'static [&'static str] {
    match permission {
        Permission::Ask(ask) => ask.plist,
        Permission::Photos => &["NSPhotoLibraryUsageDescription"],
        Permission::Contacts => &["NSContactsUsageDescription"],
        Permission::Calendars => &[
            "NSCalendarsFullAccessUsageDescription",
            "NSCalendarsUsageDescription",
        ],
        Permission::Bluetooth => &["NSBluetoothAlwaysUsageDescription"],
        Permission::Internet | Permission::Notifications => &[],
    }
}

/// The reasons in the other languages of the app, as files beside its own: `de.lproj/InfoPlist.strings`.
fn reasons_in_languages(app: &App) -> Vec<(String, Vec<u8>)> {
    let languages = app.languages.iter().skip(1);
    let files = languages.filter_map(|language| {
        let mut texts = Dict::new();
        for (_, permission, reason) in app.reasons.iter().filter(|(of, ..)| of == language) {
            for key in keys(*permission) {
                texts.set(key, reason.as_str());
            }
        }
        let name = format!("{language}.lproj/InfoPlist.strings");
        (!texts.is_empty()).then(|| (name, Plist::from(texts).file()))
    });
    files.collect()
}

/// What an entry for a kind of file says on both systems.
fn document(kind: &FileType) -> Dict {
    let rank = if kind.is_own { "Owner" } else { "Alternate" };
    Dict::new()
        .with("CFBundleTypeName", kind.name.as_str())
        .with("CFBundleTypeRole", "Editor")
        .with("LSHandlerRank", rank)
}

fn type_id(app: &App, kind: &FileType) -> String {
    match kind.identifier.is_empty() {
        true => format!("{}.{}", app.id, kind.extensions[0].to_ascii_lowercase()),
        false => kind.identifier.clone(),
    }
}

/// Tells the system about a kind of file.
fn declaration(kind: &FileType, id: &str, extensions: &[String]) -> Dict {
    let tags = Dict::new()
        .with("public.filename-extension", extensions.to_vec())
        .with("public.mime-type", vec![kind.mime.as_str()]);
    Dict::new()
        .with("UTTypeIdentifier", id)
        .with("UTTypeDescription", kind.name.as_str())
        .with("UTTypeConformsTo", vec!["public.data", "public.content"])
        .with("UTTypeTagSpecification", tags)
}
