//! Packages for Android.

mod der;
mod dex;
mod library;
mod resources;
mod rsa;
mod sign;
mod xml;

pub use dex::classes_dex;
pub(crate) use dex::java;
pub use library::{AndroidLibrary, android_library};
pub use sign::Signing;

use crate::program::Elf;
use crate::tool::{Folder, run};
use crate::zip::{Pack, Zip};
use crate::{App, Arch, Error, JavaPart, Options, Package, Part, Permission, Program};
use resources::Resources;
use sign::Signer;
use std::path::Path;
use std::process::Command;
use xml::{Element, Proto, Value};

/// The oldest version of Android on which the shell runs, and the newest for which it is made. Google Play wants a new one every year: 36 since
/// August 31, 2026, so look again in August 2027. `tests/phones/android.sh` of the shell reads this number, and an emulator with it is in `shell.yml`.
const OLDEST: u32 = 23;
const NEWEST: u32 = 36;
/// Newer phones have pages of this size, and older ones don't mind.
const PAGE: u16 = 16384;

fn abi(arch: Arch) -> &'static str {
    match arch {
        Arch::X86 => "x86",
        Arch::X86_64 => "x86_64",
        Arch::Arm => "armeabi-v7a",
        Arch::Arm64 => "arm64-v8a",
    }
}

fn check_pages(programs: &[&Program]) -> Result<(), Error> {
    for program in programs {
        let page = Elf::new(&program.data).map_or(0, |e| e.page());
        if matches!(program.arch, Arch::Arm64 | Arch::X86_64) && page < PAGE.into() {
            let why = "is made for pages of 4 kB, and newer phones have 16 kB. Link it with `-z max-page-size=16384`, or with a \
                       newer NDK";
            return Err(Error::program(&program.path, why));
        }
    }
    Ok(())
}

/// Everything that both kinds of packages have.
struct Contents {
    dex: Vec<u8>,
    resources: Resources,
    manifest: Element,
    /// By the names of processors.
    libraries: Vec<(&'static str, Vec<u8>)>,
    library: String,
    assets: Vec<(String, Vec<u8>)>,
    package: String,
}

impl Contents {
    fn new(app: &App, programs: &[&Program], options: &Options) -> Result<Contents, Error> {
        check_pages(programs)?;
        let dex = match &options.android_dex {
            Some(path) => std::fs::read(path).map_err(|e| Error::file(path, e))?,
            None => dex::dex_for(app.java.as_deref())?,
        };
        let resources = Resources::new(app)?;
        let library = app.command.replace('-', "_");
        let package = app.id.replace('-', "_");
        let mut assets: Vec<(String, Vec<u8>)> = app
            .read_files()?
            .into_iter()
            .map(|(name, data)| (format!("assets/{name}"), data))
            .collect();
        let licenses = app.licenses();
        if !licenses.is_empty() {
            assets.push(("assets/Licenses.txt".into(), licenses.into_bytes()));
        }
        Ok(Contents {
            dex,
            manifest: manifest(app, &package, &library, &resources),
            resources,
            libraries: programs
                .iter()
                .map(|p| (abi(p.arch), p.data.clone()))
                .collect(),
            library: format!("lib{library}.so"),
            assets,
            package,
        })
    }
}

/// What programs with voices answer to.
const VOICES: &str = "android.intent.action.TTS_SERVICE";

fn manifest(app: &App, package: &str, library: &str, resources: &Resources) -> Element {
    let mut root = Element::new("manifest")
        .with("versionCode", app.build)
        .with("versionName", app.version.as_str())
        .with_plain("package", package);
    root.push(
        Element::new("uses-sdk")
            .with("minSdkVersion", OLDEST)
            .with("targetSdkVersion", NEWEST),
    );
    let has_location = app.permissions.iter().any(
        |(permission, _)| matches!(permission, Permission::Ask(ask) if ask.service == "location"),
    );
    for (permission, _) in &app.permissions {
        let names: &[&str] = match permission {
            Permission::Internet => &["INTERNET"],
            Permission::Ask(ask) => ask.android,
            Permission::Photos => &["READ_MEDIA_IMAGES"],
            Permission::Contacts => &["READ_CONTACTS"],
            Permission::Calendars => &["READ_CALENDAR", "WRITE_CALENDAR"],
            Permission::Bluetooth => &["BLUETOOTH_CONNECT", "BLUETOOTH_SCAN"],
            Permission::Notifications => &["POST_NOTIFICATIONS"],
        };
        for name in names {
            let mut one =
                Element::new("uses-permission").with("name", format!("android.permission.{name}"));
            if *name == "BLUETOOTH_SCAN" {
                // Not to find out where the phone is, for which another consent would be needed.
                one = one.with("usesPermissionFlags", Value::Flags(0x10000));
            }
            root.push(one);
        }
        // What was asked for in older versions of Android.
        let older: &[(&str, u32)] = match permission {
            Permission::Photos => &[("READ_EXTERNAL_STORAGE", 32)],
            Permission::Bluetooth if has_location => &[("BLUETOOTH", 30), ("BLUETOOTH_ADMIN", 30)],
            // Finding other devices could have told where the phone is.
            Permission::Bluetooth => &[
                ("BLUETOOTH", 30),
                ("BLUETOOTH_ADMIN", 30),
                ("ACCESS_FINE_LOCATION", 30),
            ],
            _ => &[],
        };
        for (name, last) in older {
            let one =
                Element::new("uses-permission").with("name", format!("android.permission.{name}"));
            root.push(one.with("maxSdkVersion", *last));
        }
        // Without this, stores would hide the app from devices that don't have these.
        let parts: &[&str] = match permission {
            Permission::Ask(ask) => ask.parts,
            Permission::Bluetooth if has_location => &["bluetooth"],
            Permission::Bluetooth => &["bluetooth", "location"],
            _ => &[],
        };
        for part in parts {
            let one = Element::new("uses-feature").with("name", format!("android.hardware.{part}"));
            root.push(one.with("required", false));
        }
    }
    if app.plays_in_background {
        for name in ["FOREGROUND_SERVICE", "FOREGROUND_SERVICE_MEDIA_PLAYBACK"] {
            let name = format!("android.permission.{name}");
            root.push(Element::new("uses-permission").with("name", name));
        }
    }
    if app.reads_aloud {
        let mut intent = Element::new("intent");
        intent.push(Element::new("action").with("name", VOICES));
        let mut queries = Element::new("queries");
        queries.push(intent);
        root.push(queries);
    }

    let mut all = Element::new("application")
        .with("label", app.name.as_str())
        .with("hasCode", true)
        .with("supportsRtl", true)
        // The library is used where it is in the package, instead of being copied when the app is installed.
        .with("extractNativeLibs", false);
    if let Some(icon) = &resources.icon {
        all = all.with("icon", icon.clone());
    }
    if let Some(languages) = &resources.languages {
        all = all.with("localeConfig", languages.clone());
    }
    if let Some(category) = app.category.android() {
        all = all.with("appCategory", category);
    }
    let filter = |action: &str, categories: &[&str]| {
        let mut out = Element::new("intent-filter")
            .child(Element::new("action").with("name", format!("android.intent.action.{action}")));
        for category in categories {
            let name = format!("android.intent.category.{category}");
            out.push(Element::new("category").with("name", name));
        }
        out
    };
    let mut activity = Element::new("activity")
        .with("name", "dev.mosaic.MosaicActivity")
        .with("exported", true)
        // `Theme.DeviceDefault.NoActionBar`, and `singleTask`.
        .with("theme", Value::Resource(0x0103_0129))
        .with("launchMode", 2)
        // Everything that the shell takes care of: all but colors and the weight of fonts.
        .with("configChanges", Value::Flags(0x4000_3fff))
        .child(
            Element::new("meta-data")
                .with("name", "dev.mosaic.library")
                .with("value", library),
        )
        .child(filter("MAIN", &["LAUNCHER"]));
    for scheme in &app.url_schemes {
        let data = Element::new("data").with("scheme", scheme.as_str());
        activity.push(filter("VIEW", &["DEFAULT", "BROWSABLE"]).child(data));
    }
    if !app.file_types.is_empty() {
        let mut open = filter("VIEW", &["DEFAULT"]);
        for kind in &app.file_types {
            // Android tells upper and lower case apart here.
            let mime = kind.mime.to_ascii_lowercase();
            open.push(Element::new("data").with("mimeType", mime));
        }
        activity.push(open);
        // Android doesn't learn about new kinds of files. Those have this type there, and only the name in the address says more.
        let own = app.file_types.iter().filter(|t| t.is_own);
        for extension in own.flat_map(|t| &t.extensions) {
            let extension = extension.to_ascii_lowercase();
            let mut open = filter("VIEW", &["DEFAULT"]).child(
                Element::new("data")
                    .with("scheme", "content")
                    .with("host", "*")
                    .with("mimeType", "application/octet-stream"),
            );
            // A pattern ends at the first dot that fits, so there is one for each number of dots before the last. Android 12 has a better way.
            for dots in 0..4 {
                let pattern = format!(r".*{}\.{extension}", r"\..*".repeat(dots));
                open.push(Element::new("data").with("pathPattern", pattern));
            }
            open.push(Element::new("data").with("pathSuffix", format!(".{extension}")));
            activity.push(open);
        }
    }
    all.push(activity);
    let may_notify = (app.permissions.iter()).any(|p| p.0 == Permission::Notifications);
    let parts = app.java.as_deref();
    if may_notify && parts.is_none_or(|parts| parts.contains(&JavaPart::Notifications)) {
        // It shows a message at its time. `Notes.java` plans it.
        let alarm = Element::new("receiver")
            .with("name", "dev.mosaic.Notes$Alarm")
            .with("exported", false);
        all.push(alarm);
    }
    if app.plays_in_background {
        // It keeps the program alive while something plays. `Media.java` starts it.
        let keeper = Element::new("service")
            .with("name", "dev.mosaic.Media$Keeper")
            .with("exported", false)
            // `mediaPlayback`.
            .with("foregroundServiceType", Value::Flags(2));
        all.push(keeper);
    }
    if app.copies_pictures {
        // `Clipboard.java` gives them to whoever pastes one, and to nobody else.
        let giver = Element::new("provider")
            .with("name", "dev.mosaic.Clipboard")
            .with("exported", false)
            .with("authorities", format!("{package}.clipboard"))
            .with("grantUriPermissions", true);
        all.push(giver);
    }
    root.push(all);
    root
}

/// The tools for a store of keys read passwords from the environment by themselves, so none is in a command or in this process.
fn store<'a>(path: &'a Path, alias: &str) -> Result<&'a Path, Error> {
    if alias.is_empty() {
        return Err(Error::Key(
            "needs the name of the key in its store, in MOSAIC_ANDROID_KEY_ALIAS".into(),
        ));
    }
    if std::env::var_os(sign::STORE_PASSWORD).is_none() {
        return Err(Error::Key(format!(
            "needs the password of its store, in {}",
            sign::STORE_PASSWORD
        )));
    }
    if !path.exists() {
        let missing = std::io::Error::from(std::io::ErrorKind::NotFound);
        return Err(Error::file(path, missing));
    }
    Ok(path)
}

fn signer(signing: &Signing) -> Result<Option<Signer>, Error> {
    match signing {
        Signing::Test(path) => Signer::test(path).map(Some),
        Signing::Pem(path) => Signer::read(path).map(Some),
        Signing::Keystore { path, alias } => store(path, alias).map(|_| None),
    }
}

fn too_large() -> Error {
    Error::invalid(
        "files",
        "are too many or too large for a package of Android, which holds 65,534 files in all",
    )
}

fn parts(files: &[(String, Vec<u8>)]) -> Vec<Part> {
    let part = |(name, data): &(String, Vec<u8>)| Part {
        name: name.clone(),
        size: data.len() as u64,
    };
    files.iter().map(part).collect()
}

pub(crate) fn apk(
    app: &App,
    programs: &[&Program],
    options: &Options,
    out: &Path,
) -> Result<Vec<Package>, Error> {
    // Before anything that takes long.
    let signer = signer(&options.signing)?;
    let contents = Contents::new(app, programs, options)?;
    let mut files = vec![
        ("AndroidManifest.xml".to_owned(), contents.manifest.binary()),
        ("classes.dex".to_owned(), contents.dex),
    ];
    files.extend(
        contents
            .resources
            .table(&contents.package)
            .map(|t| ("resources.arsc".to_owned(), t)),
    );
    let documents = &contents.resources.documents;
    files.extend(documents.iter().map(|(path, e)| (path.clone(), e.binary())));
    files.extend(contents.resources.pictures);
    files.extend(contents.assets);
    for (abi, data) in contents.libraries {
        files.push((format!("lib/{abi}/{}", contents.library), data));
    }

    let mut zip = Zip::new();
    for (name, data) in &files {
        let pack = if name.ends_with(".so") {
            Pack::Aligned(PAGE)
        } else if name == "resources.arsc" || name.ends_with(".png") {
            // Android refuses to unpack the first, and the others are compressed already.
            Pack::Aligned(4)
        } else {
            Pack::Small
        };
        zip.add(name, data, pack);
    }
    let path = out.join(format!("{}-{}.apk", app.command, app.version));
    if let Some(signer) = signer {
        sign::sign_jar(&mut zip, &files, &signer, true)?;
        let data = sign::sign_package(zip, &signer)?.ok_or_else(too_large)?;
        return Ok(vec![crate::write(path, &data, parts(&files))?]);
    }
    let folder = Folder::new()?;
    let unsigned = folder.path().join("unsigned.apk");
    crate::write(
        unsigned.clone(),
        &zip.finish().ok_or_else(too_large)?,
        Vec::new(),
    )?;
    if let Signing::Keystore { path: store, alias } = &options.signing {
        let mut command = Command::new(dex::build_tool("apksigner")?);
        command
            .arg("sign")
            .arg("--ks")
            .arg(store)
            .args(["--ks-key-alias", alias]);
        command.args(["--ks-pass", &format!("env:{}", sign::STORE_PASSWORD)]);
        if std::env::var_os(sign::KEY_PASSWORD).is_some() {
            command.args(["--key-pass", &format!("env:{}", sign::KEY_PASSWORD)]);
        }
        command
            .args(["--v4-signing-enabled", "false", "--out"])
            .arg(&path)
            .arg(&unsigned);
        run(&mut command, "`apksigner` of Android's SDK", &java())?;
    }
    finished(path, parts(&files))
}

/// A package that another program has written.
fn finished(path: std::path::PathBuf, mut parts: Vec<Part>) -> Result<Vec<Package>, Error> {
    let size = std::fs::metadata(&path)
        .map_err(|e| Error::file(&path, e))?
        .len();
    parts.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)));
    Ok(vec![Package::new(path, size, parts)])
}

pub(crate) fn aab(
    app: &App,
    programs: &[&Program],
    options: &Options,
    out: &Path,
) -> Result<Vec<Package>, Error> {
    let signer = signer(&options.signing)?;
    let contents = Contents::new(app, programs, options)?;
    // The version of bundletool whose rules this follows. Libraries are aligned to 16 kB in what the store makes of it.
    let config = Proto::default()
        .message(1, Proto::default().text(2, "1.18.3"))
        .message(
            2,
            Proto::default().message(2, Proto::default().bool(1, true).int(2, 2)),
        );
    let mut native = Proto::default();
    for program in programs {
        let number = match program.arch {
            Arch::Arm => 2,
            Arch::Arm64 => 3,
            Arch::X86 => 4,
            Arch::X86_64 => 5,
        };
        let targeting = Proto::default().message(1, Proto::default().int(1, number));
        let folder = Proto::default().text(1, &format!("lib/{}", abi(program.arch)));
        native = native.message(1, folder.message(2, targeting));
    }
    let base = |name: &str| format!("base/{name}");
    let mut files = vec![
        ("BundleConfig.pb".to_owned(), config.0),
        (
            base("manifest/AndroidManifest.xml"),
            contents.manifest.proto(),
        ),
        (base("dex/classes.dex"), contents.dex),
        (base("native.pb"), native.0),
    ];
    files.extend(
        contents
            .resources
            .proto(&contents.package)
            .map(|t| (base("resources.pb"), t)),
    );
    let documents = &contents.resources.documents;
    files.extend(documents.iter().map(|(path, e)| (base(path), e.proto())));
    files.extend(
        contents
            .resources
            .pictures
            .into_iter()
            .map(|(path, data)| (base(&path), data)),
    );
    files.extend(
        contents
            .assets
            .into_iter()
            .map(|(path, data)| (base(&path), data)),
    );
    for (abi, data) in contents.libraries {
        files.push((base(&format!("lib/{abi}/{}", contents.library)), data));
    }
    let mut zip = Zip::new();
    files
        .iter()
        .for_each(|(name, data)| zip.add(name, data, Pack::Small));
    let path = out.join(format!("{}-{}.aab", app.command, app.version));
    if let Some(signer) = signer {
        sign::sign_jar(&mut zip, &files, &signer, false)?;
        let data = zip.finish().ok_or_else(too_large)?;
        return Ok(vec![crate::write(path, &data, parts(&files))?]);
    }
    let folder = Folder::new()?;
    let unsigned = folder.path().join("unsigned.aab");
    crate::write(
        unsigned.clone(),
        &zip.finish().ok_or_else(too_large)?,
        Vec::new(),
    )?;
    if let Signing::Keystore { path: store, alias } = &options.signing {
        let mut command = Command::new("jarsigner");
        command
            .arg("-keystore")
            .arg(store)
            .args(["-storepass:env", sign::STORE_PASSWORD]);
        if std::env::var_os(sign::KEY_PASSWORD).is_some() {
            command.args(["-keypass:env", sign::KEY_PASSWORD]);
        }
        command.args([
            "-sigalg",
            "SHA256withRSA",
            "-digestalg",
            "SHA-256",
            "-signedjar",
        ]);
        command.arg(&path).arg(&unsigned).arg(alias);
        run(&mut command, "`jarsigner` of a JDK", &java())?;
    }
    finished(path, parts(&files))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::program::{u16_at, u32_at};
    use xml::tests::has_text;

    fn asked(service: &str) -> Permission {
        Permission::Ask(mosaic_base::Ask::of_service(service).unwrap())
    }

    fn in_manifest(change: impl FnOnce(&mut App)) -> impl Fn(&str) -> bool {
        let mut app = App::new("To-do", "com.example.todo", "1.2");
        change(&mut app);
        let resources = Resources::new(&app).unwrap();
        let data = manifest(&app, "com.example.todo", "todo", &resources).binary();
        move |text| has_text(&data, text)
    }

    #[test]
    fn invented_kinds_of_files_are_found_by_their_names() {
        let kind = |extension: &str, mime: &str, is_own| crate::FileType {
            name: "Kind".into(),
            extensions: vec![extension.into()],
            mime: mime.into(),
            is_own,
            ..crate::FileType::default()
        };
        let has = in_manifest(|app| {
            app.file_types = vec![
                kind("Todo", "application/X-Todo", true),
                kind("txt", "text/plain", false),
            ];
        });
        let texts = [
            "application/x-todo",
            "text/plain",
            "application/octet-stream",
            r".*\.todo",
            r".*\..*\.todo",
            r".*\..*\..*\..*\.todo",
            ".todo",
        ];
        for text in texts {
            assert!(has(text), "{text}");
        }
        assert!(!has(r".*\.txt") && !has(".txt"));
        let has = in_manifest(|app| app.file_types = vec![kind("txt", "text/plain", false)]);
        assert!(!has("application/octet-stream"));
    }

    #[test]
    fn devices_without_a_part_get_the_app_too() {
        let has = in_manifest(|app| app.permissions = vec![(asked("camera"), String::new())]);
        assert!(has("android.hardware.camera") && has("android.hardware.camera.autofocus"));
    }

    #[test]
    fn only_what_plays_in_the_background_has_the_service_for_it() {
        let texts = [
            "android.permission.FOREGROUND_SERVICE",
            "android.permission.FOREGROUND_SERVICE_MEDIA_PLAYBACK",
            "dev.mosaic.Media$Keeper",
        ];
        let has = in_manifest(|app| app.plays_in_background = true);
        assert!(texts.iter().all(|text| has(text)));
        let has = in_manifest(|_| ());
        assert!(!texts.iter().any(|text| has(text)));
    }

    #[test]
    fn only_what_reads_aloud_looks_for_voices() {
        assert!(in_manifest(|app| app.reads_aloud = true)(VOICES));
        assert!(!in_manifest(|_| ())(VOICES));
    }

    #[test]
    fn what_shows_messages_can_do_so_at_a_time() {
        let notifications = (Permission::Notifications, String::new());
        let has = in_manifest(|app| app.permissions = vec![notifications]);
        assert!(has("dev.mosaic.Notes$Alarm"));
        // Without the class for it, nothing can be named.
        let has = in_manifest(|app| {
            app.permissions = vec![(Permission::Notifications, String::new())];
            app.java = Some(Vec::new());
        });
        assert!(!has("dev.mosaic.Notes$Alarm") && has("android.permission.POST_NOTIFICATIONS"));
        assert!(!in_manifest(|_| ())("dev.mosaic.Notes$Alarm"));
    }

    #[test]
    fn only_what_copies_pictures_gives_them_to_others() {
        let texts = ["dev.mosaic.Clipboard", "com.example.todo.clipboard"];
        let has = in_manifest(|app| app.copies_pictures = true);
        assert!(texts.iter().all(|text| has(text)));
        assert!(!in_manifest(|_| ())(texts[0]));
    }

    #[test]
    fn bluetooth_finds_devices_on_older_versions() {
        let counts = |permissions: &[Permission]| {
            let app = App {
                permissions: permissions.iter().map(|p| (*p, String::new())).collect(),
                ..App::new("To-do", "com.example.todo", "1.2")
            };
            let resources = Resources::new(&app).unwrap();
            let data = manifest(&app, "com.example.todo", "todo", &resources).proto();
            let count = |text: &str| {
                data.windows(text.len())
                    .filter(|w| *w == text.as_bytes())
                    .count()
            };
            [
                count("android.permission.ACCESS_FINE_LOCATION"),
                count("maxSdkVersion"),
                count("android.hardware.location"),
            ]
        };
        assert_eq!(counts(&[Permission::Bluetooth]), [1, 3, 1]);
        assert_eq!(
            counts(&[Permission::Bluetooth, asked("location")]),
            [1, 2, 1]
        );
    }

    #[test]
    fn a_manifest_consists_of_whole_pieces() {
        let mut app = App::new("To-do", "com.example.to-do", "1.2");
        app.permissions = vec![(asked("camera"), "To scan".into())];
        let resources = Resources::new(&app).unwrap();
        assert!(resources.table("a.b").is_none());
        let data = manifest(&app, "com.example.to_do", "to_do", &resources).binary();
        assert_eq!(u32_at(&data, 4), Some(data.len() as u32));
        let (mut at, mut open, mut kinds) = (8, 0, Vec::new());
        while at < data.len() {
            let kind = u16_at(&data, at).unwrap();
            open += match kind {
                0x102 => 1,
                0x103 => -1,
                _ => 0,
            };
            kinds.push(kind);
            at += u32_at(&data, at + 4).unwrap() as usize;
        }
        assert_eq!((at, open), (data.len(), 0));
        assert_eq!(kinds[..3], [1, 0x180, 0x100]);
        assert_eq!(kinds.last(), Some(&0x101));
    }
}
