//! Installers for Windows: a database of tables in a compound file, with the files in a cabinet.

use super::pe::file_version;
use super::sign::sign;
use super::{arch, cab, cfb, finished};
use crate::hash::{guid, sha256};
use crate::icon::{Icon, ico};
use crate::{App, Arch, Error, Options, Package, Program};
use std::collections::HashMap;
use std::path::Path;

pub(crate) fn msi(
    app: &App,
    programs: &[&Program],
    options: &Options,
    out: &Path,
) -> Result<Vec<Package>, Error> {
    let icon = Icon::new(app)?;
    let mut all = Vec::new();
    for program in programs {
        let name = format!("{}.exe", app.command);
        let data = finished(app, program, icon.as_ref(), options)?;
        let data = sign(data, &name, &app.name, options)?;
        let mut files = vec![(name, data)];
        for (name, data) in app.read_files()? {
            files.push((name.to_owned(), data));
        }
        let licenses = app.licenses();
        if !licenses.is_empty() {
            files.push((
                "Licenses.txt".to_owned(),
                licenses.replace('\n', "\r\n").into(),
            ));
        }
        let picture = icon.as_ref().map(|i| i.windows()).transpose()?;
        let data = installer(
            app,
            program.arch,
            &files,
            picture.map(|p| ico(&p)),
            options.time,
        )
        .ok_or_else(|| Error::invalid("files", "are too many or too large for an installer"))?;
        let name = format!("{}-{}-{}.msi", app.command, app.version, arch(program.arch));
        let data = sign(data, &name, &app.name, options)?;
        let parts = files.iter().map(|(name, data)| crate::Part {
            name: name.clone(),
            size: data.len() as u64,
        });
        all.push(crate::write(out.join(name), &data, parts.collect())?);
    }
    Ok(all)
}

/// A value in a table.
#[derive(Clone)]
enum Cell {
    Null,
    Int(i32),
    Text(String),
    /// The content is a stream of its own.
    Stream(Vec<u8>),
}

impl From<i32> for Cell {
    fn from(value: i32) -> Cell {
        Cell::Int(value)
    }
}

impl From<&str> for Cell {
    fn from(text: &str) -> Cell {
        // The format doesn't tell the empty text from none.
        match text {
            "" => Cell::Null,
            _ => Cell::Text(text.to_owned()),
        }
    }
}

impl From<String> for Cell {
    fn from(text: String) -> Cell {
        Cell::from(text.as_str())
    }
}

impl From<&String> for Cell {
    fn from(text: &String) -> Cell {
        Cell::from(text.as_str())
    }
}

impl From<()> for Cell {
    fn from((): ()) -> Cell {
        Cell::Null
    }
}

macro_rules! row {
    ($($cell:expr),* $(,)?) => { vec![$(Cell::from($cell)),*] };
}

/// Columns as Microsoft's documentation writes them: `s72` is a text, `l` one that can be translated, `i2` a number, `v0` a stream, with
/// capital letters where there may be nothing. A `*` marks the key.
const TABLES: &[(&str, &str)] = &[
    (
        "AdminExecuteSequence",
        "Action*s72 Condition:S255 Sequence:I2",
    ),
    (
        "Component",
        "Component*s72 ComponentId:S38 Directory_:s72 Attributes:i2 Condition:S255 KeyPath:S72",
    ),
    (
        "Directory",
        "Directory*s72 Directory_Parent:S72 DefaultDir:l255",
    ),
    (
        "Feature",
        "Feature*s38 Feature_Parent:S38 Title:L64 Description:L255 Display:I2 Level:i2 Directory_:S72 Attributes:i2",
    ),
    ("FeatureComponents", "Feature_*s38 Component_*s72"),
    (
        "File",
        "File*s72 Component_:s72 FileName:l255 FileSize:i4 Version:S72 Language:S20 Attributes:I2 Sequence:i2",
    ),
    ("Icon", "Name*s72 Data:v0"),
    (
        "InstallExecuteSequence",
        "Action*s72 Condition:S255 Sequence:I2",
    ),
    ("InstallUISequence", "Action*s72 Condition:S255 Sequence:I2"),
    ("LaunchCondition", "Condition*s255 Description:l255"),
    (
        "Media",
        "DiskId*i2 LastSequence:i2 DiskPrompt:L64 Cabinet:S255 VolumeLabel:S32 Source:S72",
    ),
    ("Property", "Property*s72 Value:l0"),
    (
        "Registry",
        "Registry*s72 Root:i2 Key:l255 Name:L255 Value:L0 Component_:s72",
    ),
    (
        "Shortcut",
        "Shortcut*s72 Directory_:s72 Name:l128 Component_:s72 Target:s72 Arguments:S255 Description:L255 Hotkey:I2 Icon_:S72 IconIndex:I2 \
         ShowCmd:I2 WkDir:S72",
    ),
    (
        "Upgrade",
        "UpgradeCode*s38 VersionMin*S20 VersionMax*S20 Language*S255 Attributes*i4 Remove:S255 ActionProperty:s72",
    ),
];

struct Column {
    name: &'static str,
    is_key: bool,
    /// As the format has it.
    kind: u16,
}

fn columns(text: &'static str) -> Vec<Column> {
    let one = |text: &'static str| {
        let at = text.find(['*', ':'])?;
        let (kind, size) = text[at + 1..].split_at(1);
        let size: u16 = size.parse().ok()?;
        let base = match kind.to_ascii_lowercase().as_str() {
            "s" => 0x0d00,
            "l" => 0x0f00,
            "v" => 0x0900,
            _ if size == 2 => 0x0500,
            _ => 0x0100,
        };
        let is_key = text.as_bytes()[at] == b'*';
        let may_be_null = kind.bytes().all(|b| b.is_ascii_uppercase());
        Some(Column {
            name: &text[..at],
            is_key,
            kind: base | size | u16::from(may_be_null) << 12 | u16::from(is_key) << 13,
        })
    };
    text.split_whitespace().filter_map(one).collect()
}

/// All texts of the database, each once, with the number of its uses.
#[derive(Default)]
struct Texts {
    all: Vec<(String, u16)>,
    numbers: HashMap<String, u16>,
}

impl Texts {
    /// `None` when there are too many.
    fn number(&mut self, text: &str) -> Option<u16> {
        let number = match self.numbers.get(text) {
            Some(number) => *number,
            None => {
                let next = u16::try_from(self.all.len() + 1).ok()?;
                self.numbers.insert(text.to_owned(), next);
                self.all.push((text.to_owned(), 0));
                next
            }
        };
        let uses = &mut self.all[usize::from(number) - 1].1;
        *uses = uses.saturating_add(1);
        Some(number)
    }
}

/// Names of streams have at most 31 signs, so two of the most common signs become one.
fn stream_name(name: &str, is_table: bool) -> Vec<u16> {
    let value = |b: u8| match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'A'..=b'Z' => Some(b - b'A' + 10),
        b'a'..=b'z' => Some(b - b'a' + 36),
        b'.' => Some(62),
        b'_' => Some(63),
        _ => None,
    };
    let mut out: Vec<u16> = is_table.then_some(0x4840).into_iter().collect();
    let bytes = name.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let two = bytes.get(at + 1).copied().and_then(value);
        match (value(bytes[at]), two) {
            (Some(a), Some(b)) => {
                out.push(0x3800 + u16::from(a) + (u16::from(b) << 6));
                at += 1;
            }
            (Some(a), None) => out.push(0x4800 + u16::from(a)),
            (None, _) => out.push(bytes[at].into()),
        }
        at += 1;
    }
    out
}

/// The tables as streams. `None` when they have too many texts.
fn database(
    mut tables: Vec<(&'static str, Vec<Vec<Cell>>)>,
    streams: &mut Vec<(Vec<u16>, Vec<u8>)>,
) -> Option<()> {
    tables.retain(|(_, rows)| !rows.is_empty());
    let mut texts = Texts::default();
    let layout = |name: &str| {
        let text = TABLES.iter().find(|t| t.0 == name).map_or("", |t| t.1);
        columns(text)
    };
    let (mut names, mut fields) = (Vec::new(), Vec::new());
    for (name, _) in &tables {
        names.push(row![*name]);
        for (i, column) in layout(name).iter().enumerate() {
            fields.push(row![
                *name,
                i as i32 + 1,
                column.name,
                i32::from(column.kind)
            ]);
        }
    }
    let mut store = |name: &str, columns: Vec<Column>, rows: Vec<Vec<Cell>>| {
        let mut encoded: Vec<Vec<u32>> = Vec::new();
        for cells in rows {
            // Streams are named after the key.
            let key = match &cells[0] {
                Cell::Text(text) => text.clone(),
                _ => String::new(),
            };
            let one = cells.into_iter().zip(&columns).map(|(cell, column)| {
                Some(match cell {
                    Cell::Null => 0,
                    Cell::Int(v) if column.kind & 0xff == 4 => v as u32 ^ 0x8000_0000,
                    Cell::Int(v) => u32::from(v as u16 ^ 0x8000),
                    Cell::Text(text) => texts.number(&text)?.into(),
                    Cell::Stream(data) => {
                        streams.push((stream_name(&format!("{name}.{key}"), false), data));
                        1
                    }
                })
            });
            encoded.push(one.collect::<Option<_>>()?);
        }
        // Windows looks for rows by their keys, as they are stored.
        let keys = columns.iter().filter(|c| c.is_key).count();
        encoded.sort_by(|a, b| a[..keys].cmp(&b[..keys]));
        let mut data = Vec::new();
        for (i, column) in columns.iter().enumerate() {
            let is_wide = column.kind & 0x0fff == 0x0104;
            for row in &encoded {
                let bytes = row[i].to_le_bytes();
                data.extend(&bytes[..if is_wide { 4 } else { 2 }]);
            }
        }
        Some(data)
    };
    let mut stored = vec![
        ("_Tables", store("_Tables", columns("Name*s64"), names)?),
        (
            "_Columns",
            store(
                "_Columns",
                columns("Table*s64 Number*i2 Name:s64 Type:i2"),
                fields,
            )?,
        ),
    ];
    for (name, rows) in tables {
        stored.push((name, store(name, layout(name), rows)?));
    }
    // UTF-8, which Windows Installer reads although its documentation doesn't promise it.
    let mut pool = 65001u32.to_le_bytes().to_vec();
    let mut data = Vec::new();
    for (text, uses) in &texts.all {
        let size = text.len() as u32;
        if size > 0xffff {
            pool.extend([0, 0]);
            pool.extend(((size >> 16) as u16).to_le_bytes());
        }
        pool.extend((size as u16).to_le_bytes());
        pool.extend(uses.to_le_bytes());
        data.extend(text.as_bytes());
    }
    stored.push(("_StringPool", pool));
    stored.push(("_StringData", data));
    streams.extend(
        stored
            .into_iter()
            .map(|(name, data)| (stream_name(name, true), data)),
    );
    Some(())
}

/// What the properties of the installer's file show, and what Windows needs to know before it opens the database.
fn summary(app: &App, template: &str, code: &str, schema: i32, time: u32) -> Vec<u8> {
    let text = |text: &str| {
        let mut out = 30u32.to_le_bytes().to_vec();
        out.extend((text.len() as u32 + 1).to_le_bytes());
        out.extend(text.as_bytes());
        out.push(0);
        out.resize(out.len().next_multiple_of(4), 0);
        out
    };
    let number = |v: i32| [3u32.to_le_bytes(), v.to_le_bytes()].concat();
    // Tenths of microseconds since 1601.
    let when = (u64::from(time) + 11_644_473_600) * 10_000_000;
    let when = [&64u32.to_le_bytes()[..], &when.to_le_bytes()].concat();
    let publisher = publisher(app);
    let properties = [
        (1, [2u32.to_le_bytes(), 65001u32.to_le_bytes()].concat()),
        (2, text("Installation Database")),
        (3, text(&app.name)),
        (4, text(publisher)),
        (5, text("Installer")),
        (6, text(&app.summary)),
        (7, text(template)),
        (9, text(code)),
        (12, when.clone()),
        (13, when),
        (14, number(schema)),
        // Compressed, with long names.
        (15, number(2)),
        (18, text("Mosaic")),
        // Better not to change it.
        (19, number(2)),
    ];
    let mut places = Vec::new();
    let mut values: Vec<u8> = Vec::new();
    let start = 8 + 8 * properties.len();
    for (id, value) in &properties {
        places.extend(u32::to_le_bytes(*id));
        places.extend(((start + values.len()) as u32).to_le_bytes());
        values.extend(value);
    }
    let mut out = vec![0xfe, 0xff, 0, 0, 6, 0, 2, 0];
    out.extend([0; 16]);
    out.extend(1u32.to_le_bytes());
    out.extend([
        0xe0, 0x85, 0x9f, 0xf2, 0xf9, 0x4f, 0x68, 0x10, 0xab, 0x91, 0x08, 0x00, 0x2b, 0x27, 0xb3,
        0xd9,
    ]);
    out.extend(48u32.to_le_bytes());
    out.extend(((start + values.len()) as u32).to_le_bytes());
    out.extend((properties.len() as u32).to_le_bytes());
    out.extend(places);
    out.extend(values);
    out
}

fn publisher(app: &App) -> &str {
    match app.publisher.trim() {
        "" => &app.name,
        name => name,
    }
}

/// A short name in the old form, which every name needs beside it.
fn names(number: usize, long: &str) -> String {
    let ending: String = match long.rsplit_once('.') {
        Some((_, e)) => e
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .take(3)
            .collect::<String>()
            .to_ascii_uppercase(),
        None => String::new(),
    };
    match ending.is_empty() {
        true => format!("N{number:07}|{long}"),
        false => format!("N{number:07}.{ending}|{long}"),
    }
}

/// Text for the registry from outside. With one `#` in front it would be a number, with two it is text that begins with one.
fn registry_text(text: &str) -> String {
    let sign = if text.starts_with('#') { "#" } else { "" };
    format!("{sign}{}", formatted(text))
}

/// Text where `[` begins the name of a property.
fn formatted(text: &str) -> String {
    text.replace('[', "[\\[]")
}

/// What the installer writes below `Software` in the registry: keys, names and values. All of it is gone when the app is removed, so nothing may be
/// here that others have written before.
fn registry(app: &App) -> Vec<(String, String, String)> {
    let mut all = Vec::new();
    let mut set = |key: String, name: &str, value: String| all.push((key, name.to_owned(), value));
    let opens = |set: &mut dyn FnMut(String, &str, String), key: &str| {
        set(format!("{key}\\DefaultIcon"), "", "[#F0],0".to_owned());
        set(
            format!("{key}\\shell\\open\\command"),
            "",
            "\"[#F0]\" \"%1\"".to_owned(),
        );
    };
    for kind in &app.file_types {
        let id = format!("{}.{}", app.id, kind.extensions[0].to_ascii_lowercase());
        set(format!("Classes\\{id}"), "", registry_text(&kind.name));
        opens(&mut set, &format!("Classes\\{id}"));
        for extension in &kind.extensions {
            let key = format!("Classes\\.{}", extension.to_ascii_lowercase());
            set(format!("{key}\\OpenWithProgids"), &id, String::new());
            if kind.is_own {
                set(key.clone(), "", id.clone());
                set(key, "Content Type", kind.mime.clone());
            }
        }
    }
    let address = |set: &mut dyn FnMut(String, &str, String), key: &str| {
        let key = format!("Classes\\{key}");
        set(key.clone(), "", format!("URL:{}", formatted(&app.name)));
        set(key.clone(), "URL Protocol", String::new());
        opens(set, &key);
    };
    if app.has_places_in_notifications {
        // Windows starts the server of this class when somebody clicks a notification of the app: `Shell::hear_places` has the other half.
        let class = guid(&["notifications", &app.id]);
        let key = format!("Classes\\AppUserModelId\\{}", app.id);
        set(key.clone(), "DisplayName", registry_text(&app.name));
        set(key, "CustomActivator", registry_text(&class));
        let key = format!("Classes\\CLSID\\{class}");
        set(key.clone(), "", registry_text(&app.name));
        set(format!("{key}\\LocalServer32"), "", "\"[#F0]\"".to_owned());
    }
    let is_shared = |s: &&String| SHARED_SCHEMES.contains(&s.as_str()) || s.starts_with("ms-");
    let (shared, own): (Vec<_>, Vec<_>) = app.url_schemes.iter().partition(is_shared);
    for scheme in own {
        address(&mut set, scheme);
    }
    if !shared.is_empty() {
        // Windows then offers the app for these, and people choose. An ending has no dot, so no kind of file has this name.
        let class = format!("{}.open.url", app.id);
        address(&mut set, &class);
        let key = format!("{}\\Capabilities", app.id);
        let summary = match app.summary.trim() {
            "" => &app.name,
            summary => summary,
        };
        set(key.clone(), "ApplicationName", registry_text(&app.name));
        set(
            key.clone(),
            "ApplicationDescription",
            registry_text(summary),
        );
        for scheme in shared {
            set(format!("{key}\\UrlAssociations"), scheme, class.clone());
        }
        set(
            "RegisteredApplications".to_owned(),
            &app.id,
            format!("Software\\{key}"),
        );
    }
    all
}

/// Schemes that belong to nobody, and that other programs may already open.
const SHARED_SCHEMES: [&str; 22] = [
    "http", "https", "ftp", "sftp", "ssh", "mailto", "tel", "sms", "mms", "callto", "sip", "sips",
    "xmpp", "im", "irc", "ircs", "news", "nntp", "webcal", "geo", "magnet", "urn",
];

fn installer(
    app: &App,
    arch: Arch,
    files: &[(String, Vec<u8>)],
    icon: Option<Vec<u8>>,
    time: u32,
) -> Option<Vec<u8>> {
    let mut all = Vec::new();
    for (name, data) in files {
        all.extend(name.as_bytes());
        all.extend(sha256(data));
    }
    // The icon is in the program already, and where the files come from doesn't matter.
    let rest = App {
        icon: None,
        files: Vec::new(),
        ..app.clone()
    };
    all.extend(format!("{rest:?}{arch:?}{time}").as_bytes());
    let hash: String = sha256(&all).iter().map(|b| format!("{b:02x}")).collect();
    let [major, minor, patch] = app.numbers();
    let version = format!("{major}.{minor}.{patch}");
    let (template, schema, folder, is_64) = match arch {
        Arch::X86 => ("Intel;1033", 200, "ProgramFilesFolder", false),
        Arch::Arm64 => ("Arm64;1033", 500, "ProgramFiles64Folder", true),
        _ => ("x64;1033", 200, "ProgramFiles64Folder", true),
    };
    let upgrade = guid(&["upgrade", &app.id]);

    let mut directories = vec![
        row!["TARGETDIR", (), "SourceDir"],
        row![folder, "TARGETDIR", "."],
        // Two apps may have the same name, and Windows would remove the files of both with one of them.
        row!["INSTALLFOLDER", folder, names(0, &app.id)],
        row!["ProgramMenuFolder", "TARGETDIR", "."],
    ];
    let mut known = HashMap::from([(String::new(), "INSTALLFOLDER".to_owned())]);
    let (mut components, mut members, mut rows) = (Vec::new(), Vec::new(), Vec::new());
    for (i, (path, data)) in files.iter().enumerate() {
        let (folders, name) = path.rsplit_once('/').unwrap_or(("", path));
        let mut inside = String::new();
        for part in folders.split('/').filter(|p| !p.is_empty()) {
            // Windows doesn't care about upper and lower case here.
            let path = format!("{inside}/{}", part.to_lowercase());
            if !known.contains_key(&path) {
                let id = format!("D{}", known.len());
                directories.push(row![&id, &known[&inside], names(known.len(), part)]);
                known.insert(path.clone(), id);
            }
            inside = path;
        }
        let (file, component) = (format!("F{i}"), format!("C{i}"));
        // Another place needs another one.
        let place = format!("{folder}/{}/{path}", app.id).to_lowercase();
        let id = guid(&["component", template, &place]);
        let attributes = if is_64 { 0x100 } else { 0 };
        components.push(row![&component, id, &known[&inside], attributes, (), &file]);
        members.push(row!["App", &component]);
        // Windows compares it with that of the file which is there.
        let (file_version, language) = match file_version(data) {
            Some((version, language)) => (version, language.to_string()),
            None => Default::default(),
        };
        let size = i32::try_from(data.len()).ok()?;
        rows.push(row![
            &file,
            &component,
            names(i, name),
            size,
            file_version,
            language,
            // Vital: without it, installing fails.
            512,
            i as i32 + 1,
        ]);
    }
    let last = i16::try_from(files.len()).ok()?;

    let registry = registry(app).into_iter().enumerate();
    let registry = registry.map(|(i, (key, name, value))| {
        // For all users.
        row![
            format!("R{i}"),
            2,
            format!("Software\\{key}"),
            name,
            value,
            "C0"
        ]
    });
    let registry = registry.collect();

    let mut properties = vec![
        // Changes with the content, because Windows takes an installer with the same one for the same program.
        row!["ProductCode", guid(&["product", &hash])],
        row!["ProductLanguage", "1033"],
        row!["ProductName", &app.name],
        row!["ProductVersion", &version],
        row!["Manufacturer", publisher(app)],
        row!["UpgradeCode", &upgrade],
        row!["ALLUSERS", "1"],
        row!["ARPNOMODIFY", "1"],
        // All files are replaced, also newer ones. Windows would leave those out, and then they go with the version of the app that is removed.
        row!["REINSTALLMODE", "amus"],
        row!["SecureCustomProperties", "NEWERFOUND;OLDERFOUND"],
    ];
    if !app.website.is_empty() {
        properties.push(row!["ARPURLINFOABOUT", &app.website]);
    }
    if !app.summary.is_empty() {
        properties.push(row!["ARPCOMMENTS", &app.summary]);
    }
    let mut icons = Vec::new();
    if let Some(icon) = icon {
        properties.push(row!["ARPPRODUCTICON", "app.ico"]);
        icons.push(vec![Cell::from("app.ico"), Cell::Stream(icon)]);
    }
    let sequence = |actions: &[(&str, i32)]| {
        let one = |(action, number): &(&str, i32)| row![*action, (), *number];
        actions.iter().map(one).collect::<Vec<_>>()
    };
    let costs = [
        ("CostInitialize", 800),
        ("FileCost", 900),
        ("CostFinalize", 1000),
    ];
    let first = [
        ("FindRelatedProducts", 25),
        ("LaunchConditions", 100),
        ("ValidateProductID", 700),
        costs[0],
        costs[1],
        costs[2],
    ];
    let install = [
        ("MigrateFeatureStates", 1200),
        ("InstallValidate", 1400),
        ("RemoveExistingProducts", 1450),
        ("InstallInitialize", 1500),
        ("ProcessComponents", 1600),
        ("UnpublishFeatures", 1800),
        ("RemoveRegistryValues", 2600),
        ("RemoveShortcuts", 3200),
        ("RemoveFiles", 3500),
        ("InstallFiles", 4000),
        ("CreateShortcuts", 4500),
        ("WriteRegistryValues", 5000),
        ("RegisterUser", 6000),
        ("RegisterProduct", 6100),
        ("PublishFeatures", 6300),
        ("PublishProduct", 6400),
        ("InstallFinalize", 6600),
    ];
    let admin = [
        ("InstallValidate", 1400),
        ("InstallInitialize", 1500),
        ("InstallAdminPackage", 3900),
        ("InstallFiles", 4000),
        ("InstallFinalize", 6600),
    ];
    let newer = format!(
        "A newer version of {} is installed already.",
        formatted(&app.name)
    );
    let tables = vec![
        (
            "AdminExecuteSequence",
            sequence(&[&costs[..], &admin].concat()),
        ),
        ("Component", components),
        ("Directory", directories),
        (
            "Feature",
            vec![row!["App", (), &app.name, (), 1, 1, "INSTALLFOLDER", 0]],
        ),
        ("FeatureComponents", members),
        ("File", rows),
        ("Icon", icons),
        (
            "InstallExecuteSequence",
            sequence(&[&first[..], &install].concat()),
        ),
        (
            "InstallUISequence",
            sequence(&[&first[..], &[("ExecuteAction", 1300)]].concat()),
        ),
        ("LaunchCondition", vec![row!["NOT NEWERFOUND", newer]]),
        (
            "Media",
            vec![row![1, i32::from(last), (), "#app.cab", (), ()]],
        ),
        ("Property", properties),
        ("Registry", registry),
        (
            "Shortcut",
            vec![row![
                "S0",
                "ProgramMenuFolder",
                format!("N0000000|{}", app.file_name()),
                "C0",
                "[#F0]",
                (),
                &app.summary,
                (),
                (),
                (),
                (),
                "INSTALLFOLDER",
            ]],
        ),
        (
            "Upgrade",
            vec![
                // Older ones and other builds of this one are replaced. Newer ones are only found.
                row![&upgrade, "0.0.0", &version, (), 0x300, (), "OLDERFOUND"],
                row![&upgrade, &version, (), (), 2, (), "NEWERFOUND"],
            ],
        ),
    ];

    let packed: Vec<(String, &[u8])> = files
        .iter()
        .enumerate()
        .map(|(i, (_, data))| (format!("F{i}"), &data[..]))
        .collect();
    let mut streams = vec![
        (stream_name("app.cab", false), cab::cabinet(&packed)?),
        (
            "\u{5}SummaryInformation".encode_utf16().collect(),
            summary(app, template, &guid(&["package", &hash]), schema, time),
        ),
    ];
    database(tables, &mut streams)?;
    let total: usize = streams.iter().map(|s| s.1.len()).sum();
    // The class of installers: 000C1084-0000-0000-C000-000000000046.
    let class = [
        0x84, 0x10, 0x0c, 0, 0, 0, 0, 0, 0xc0, 0, 0, 0, 0, 0, 0, 0x46,
    ];
    (total < 2_000_000_000).then(|| cfb::compound(streams, class))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn columns_have_the_numbers_of_the_format() {
        let kinds = |text| columns(text).iter().map(|c| c.kind).collect::<Vec<_>>();
        assert_eq!(kinds("Property*s72 Value:l0"), [0x2d48, 0x0f00]);
        assert_eq!(
            kinds("A:i2 B:I2 C:i4 D:v0 E:L64"),
            [0x502, 0x1502, 0x104, 0x900, 0x1f40]
        );
        for (name, text) in TABLES {
            assert_eq!(
                columns(text).len(),
                text.split_whitespace().count(),
                "{name}"
            );
        }
    }

    #[test]
    fn files_say_their_versions() {
        let library = super::super::pe::tests::library();
        let app = App::new("A", "org.example.a", "1");
        let files = [("a.exe", &b"MZ"[..]), ("b.dll", &library), ("c.txt", b"c")];
        let files = files.map(|(name, data)| (name.to_owned(), data.to_vec()));
        let made = installer(&app, Arch::X86_64, &files, None, 0).unwrap();
        // All texts are one after another, in the order in which they are used first.
        let has = |text: &[u8]| made.windows(text.len()).any(|w| w == text);
        assert!(has(b"N0000001.DLL|b.dll3.0.65535.01033"));
        assert!(has(b"REINSTALLMODEamus"));
    }

    #[test]
    fn too_many_texts_are_noticed() {
        let mut texts = Texts::default();
        for i in 1..=u16::MAX {
            assert_eq!(texts.number(&i.to_string()), Some(i));
        }
        assert_eq!(texts.number("one more"), None);
        assert_eq!(texts.number("7"), Some(7));
        assert_eq!((texts.all.len(), texts.all[6].1), (65_535, 2));
    }

    #[test]
    fn texts_for_the_registry_stay_texts() {
        assert_eq!(registry_text("#1 list"), "##1 list");
        assert_eq!(registry_text("#%PATH% [x"), "##%PATH% [\\[]x");
        assert_eq!(registry_text("list #1"), "list #1");
    }

    #[test]
    fn what_belongs_to_others_is_not_taken() {
        let app = App {
            url_schemes: vec!["todo".into(), "mailto".into(), "ms-word".into()],
            ..App::new("#1 list", "org.example.a", "1")
        };
        let all = registry(&app);
        let value = |key: &str, name: &str| {
            let one = all.iter().find(|r| r.0 == key && r.1 == name);
            one.map(|r| r.2.as_str())
        };
        assert_eq!(value("Classes\\todo", "URL Protocol"), Some(""));
        assert!(value("Classes\\todo\\shell\\open\\command", "").is_some());
        for scheme in ["mailto", "ms-word"] {
            assert!(!all.iter().any(|r| r.0.contains(scheme)), "{scheme}");
            let key = "org.example.a\\Capabilities\\UrlAssociations";
            assert_eq!(value(key, scheme), Some("org.example.a.open.url"));
        }
        let command = "Classes\\org.example.a.open.url\\shell\\open\\command";
        assert_eq!(value(command, ""), Some("\"[#F0]\" \"%1\""));
        let key = "org.example.a\\Capabilities";
        assert_eq!(value(key, "ApplicationDescription"), Some("##1 list"));
        let place = "Software\\org.example.a\\Capabilities";
        assert_eq!(
            value("RegisteredApplications", "org.example.a"),
            Some(place)
        );
    }

    #[test]
    fn a_click_on_a_notification_can_start_the_app() {
        let mut app = App::new("Tea", "org.example.tea", "1");
        assert!(registry(&app).is_empty());
        app.has_places_in_notifications = true;
        let all = registry(&app);
        let one = |name: &str| all.iter().find(|r| r.1 == name).unwrap();
        let class = &one("CustomActivator").2;
        assert_eq!(
            one("CustomActivator").0,
            "Classes\\AppUserModelId\\org.example.tea"
        );
        assert_eq!(one("DisplayName").2, "Tea");
        let server = format!("Classes\\CLSID\\{class}\\LocalServer32");
        let server = all.iter().find(|r| r.0 == server).unwrap();
        assert_eq!(server.2, "\"[#F0]\"");
    }

    #[test]
    fn names_of_streams_are_packed() {
        assert_eq!(stream_name("_Tables", true).len(), 5);
        assert_eq!(stream_name("01", false), [0x3840]);
        assert_eq!(stream_name("a", false), [0x4824]);
        assert_eq!(names(3, "a b.html"), "N0000003.HTM|a b.html");
    }
}
