//! The resources of a program for Windows: icon, version and manifest.

use crate::icon::directory;
use crate::program::{u16_at, u32_at};
use crate::xml::escape;
use crate::{App, Arch};
use std::collections::BTreeMap;

const ICON: u32 = 3;
pub(crate) const DATA: u32 = 10;
const GROUP_ICON: u32 = 14;
pub(crate) const VERSION: u32 = 16;
pub(crate) const MANIFEST: u32 = 24;
/// English as in the United States, which stands for every language here.
const LANGUAGE: u32 = 0x409;

/// A kind or a name of a resource. Those with text come first, as the format wants it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Name {
    Text(Vec<u16>),
    Number(u32),
}

/// Resources by kind, name and language.
#[derive(Default)]
pub(crate) struct Resources(BTreeMap<Name, BTreeMap<Name, BTreeMap<u32, Vec<u8>>>>);

/// What a program may do: the `level` and the `uiAccess` of its manifest.
pub(crate) type Rights = [&'static str; 2];

impl Resources {
    /// The only one of its kind. Those that are there go.
    pub fn set_only(&mut self, kind: u32, data: Vec<u8>) {
        self.0.remove(&Name::Number(kind));
        self.set(kind, 1, data);
    }

    pub fn set_named(&mut self, kind: u32, name: &str, data: Vec<u8>) {
        let name = Name::Text(name.encode_utf16().collect());
        self.names(kind).remove(&name);
        self.put(Name::Number(kind), name, LANGUAGE, data);
    }

    fn set(&mut self, kind: u32, number: u32, data: Vec<u8>) {
        self.names(kind).remove(&Name::Number(number));
        self.put(Name::Number(kind), Name::Number(number), LANGUAGE, data);
    }

    fn names(&mut self, kind: u32) -> &mut BTreeMap<Name, BTreeMap<u32, Vec<u8>>> {
        self.0.entry(Name::Number(kind)).or_default()
    }

    /// Makes these pictures the icon of the program. It gets number 1, for which the shell of Mosaic asks. Other icons stay.
    pub fn set_icon(&mut self, pictures: Vec<(u32, Vec<u8>)>) -> Result<(), &'static str> {
        let one = Name::Number(1);
        let groups = self.names(GROUP_ICON);
        let old = groups.remove(&one).unwrap_or_default();
        // Windows shows the first one, and sorts them like this.
        if groups.range(..one).next().is_some() {
            return Err(
                "has an icon with a name or with the number 0, which Windows would show instead of the app's. Give it a number above 1, or \
                 leave out the icon of the app",
            );
        }
        // An entry has 14 bytes, and the number of its picture at the end.
        let numbers = |group: &BTreeMap<u32, Vec<u8>>| -> Vec<u32> {
            let entries = group
                .values()
                .flat_map(|g| g.get(6..).unwrap_or(&[]).as_chunks::<14>().0);
            entries
                .filter_map(|e| u16_at(e, 12).map(u32::from))
                .collect()
        };
        let kept: Vec<u32> = groups.values().flat_map(numbers).collect();
        let all = self.names(ICON);
        for number in numbers(&old).iter().filter(|n| !kept.contains(n)) {
            all.remove(&Name::Number(*number));
        }
        let is_free = |n: &u16| !all.contains_key(&Name::Number(u32::from(*n)));
        let free: Vec<u16> = (1..=u16::MAX)
            .filter(is_free)
            .take(pictures.len())
            .collect();
        if free.len() < pictures.len() {
            return Err("has too many icons");
        }
        self.set(GROUP_ICON, 1, directory(&pictures, Some(&free)));
        for (number, (_, data)) in free.into_iter().zip(pictures) {
            self.set(ICON, number.into(), data);
        }
        Ok(())
    }

    /// What the manifest of the program asks for. `None` when it can't be read.
    pub fn rights(&self) -> Option<Rights> {
        let mut rights = ["asInvoker", "false"];
        let manifests = self.0.get(&Name::Number(MANIFEST));
        let Some(data) = manifests.and_then(|m| m.values().next()?.values().next()) else {
            return Some(rights);
        };
        let text = match data.strip_prefix(&[0xff, 0xfe]) {
            Some(units) => {
                let units = units.as_chunks().0.iter().map(|u| u16::from_le_bytes(*u));
                String::from_utf16(&units.collect::<Vec<_>>()).ok()?
            }
            None => String::from_utf8_lossy(data).into_owned(),
        };
        // Without comments.
        let mut parts = text.split("<!--");
        let mut text = parts.next()?.to_owned();
        parts.for_each(|p| text.push_str(p.split_once("-->").map_or("", |p| p.1)));
        let Some((_, element)) = text.split_once("requestedExecutionLevel") else {
            return Some(rights);
        };
        let element = element.split('>').next()?;
        let known: [(&str, &[&str]); 2] = [
            (
                "level",
                &["asInvoker", "highestAvailable", "requireAdministrator"],
            ),
            ("uiAccess", &["false", "true"]),
        ];
        for (right, (name, values)) in rights.iter_mut().zip(known) {
            if let Some((_, value)) = element.split_once(name) {
                let value = value.trim_start().strip_prefix('=')?.trim_start();
                let value = value.split(['"', '\'']).nth(1)?.trim();
                *right = values.iter().find(|v| v.eq_ignore_ascii_case(value))?;
            }
        }
        Some(rights)
    }

    fn put(&mut self, kind: Name, name: Name, language: u32, data: Vec<u8>) {
        let names = self.0.entry(kind).or_default();
        names.entry(name).or_default().insert(language, data);
    }

    /// Reads those of a program. `None` when they are damaged.
    fn read(section: &[u8], address: u32) -> Option<Resources> {
        type Entries = Vec<(Name, u32)>;
        let entries = |at: u32| -> Option<Entries> {
            let at = at as usize;
            let count =
                usize::from(u16_at(section, at + 12)?) + usize::from(u16_at(section, at + 14)?);
            let one = |i: usize| {
                let (name, to) = (
                    u32_at(section, at + 16 + i * 8)?,
                    u32_at(section, at + 20 + i * 8)?,
                );
                let name = if name >> 31 == 1 {
                    let at = (name & 0x7fff_ffff) as usize;
                    let units = 0..usize::from(u16_at(section, at)?);
                    Name::Text(
                        units
                            .map(|i| u16_at(section, at + 2 + i * 2))
                            .collect::<Option<_>>()?,
                    )
                } else {
                    Name::Number(name)
                };
                Some((name, to))
            };
            (0..count).map(one).collect()
        };
        // The first two levels lead to further ones, the third to the data.
        let below = |to: u32| (to >> 31 == 1).then_some(to & 0x7fff_ffff);
        let mut all = Resources::default();
        for (kind, to) in entries(0)? {
            for (name, to) in entries(below(to)?)? {
                for (language, at) in entries(below(to)?)? {
                    let Name::Number(language) = language else {
                        return None;
                    };
                    let at = at as usize;
                    let start = u32_at(section, at)?.checked_sub(address)? as usize;
                    let end = start.checked_add(u32_at(section, at + 4)? as usize)?;
                    let data = section.get(start..end)?.to_vec();
                    all.put(kind.clone(), name.clone(), language, data);
                }
            }
        }
        Some(all)
    }

    /// The section, for the place in memory where it will be.
    fn write(&self, address: u32) -> Vec<u8> {
        // Three levels of tables, then where the data is, then names, then the data.
        let names = || self.0.values().flat_map(|names| names.iter());
        let table = |entries: usize| 16 + 8 * entries as u32;
        let kinds_size = table(self.0.len());
        let names_size: u32 = self.0.values().map(|names| table(names.len())).sum();
        let languages_size: u32 = names().map(|(_, l)| table(l.len())).sum();
        let places = kinds_size + names_size + languages_size;
        let count: usize = names().map(|(_, l)| l.len()).sum();
        let texts = places + 16 * count as u32;

        let mut text_data = Vec::new();
        let mut text = |name: &Name| match name {
            Name::Number(number) => *number,
            Name::Text(units) => {
                let at = texts + text_data.len() as u32;
                text_data.extend((units.len() as u16).to_le_bytes());
                units.iter().for_each(|u| text_data.extend(u.to_le_bytes()));
                at | 1 << 31
            }
        };
        fn head<T>(out: &mut Vec<u8>, names: &BTreeMap<Name, T>) {
            let texts = names.keys().filter(|n| matches!(n, Name::Text(_))).count();
            out.extend([0; 12]);
            out.extend((texts as u16).to_le_bytes());
            out.extend(((names.len() - texts) as u16).to_le_bytes());
        }
        let (mut first, mut second, mut third) = (Vec::new(), Vec::new(), Vec::new());
        let mut pieces = Vec::new();
        head(&mut first, &self.0);
        for (kind, names) in &self.0 {
            first.extend(text(kind).to_le_bytes());
            first.extend(((kinds_size + second.len() as u32) | 1 << 31).to_le_bytes());
            head(&mut second, names);
            for (name, languages) in names {
                second.extend(text(name).to_le_bytes());
                let to = kinds_size + names_size + third.len() as u32;
                second.extend((to | 1 << 31).to_le_bytes());
                third.extend([0; 14]);
                third.extend((languages.len() as u16).to_le_bytes());
                for (language, data) in languages {
                    third.extend(language.to_le_bytes());
                    third.extend((places + 16 * pieces.len() as u32).to_le_bytes());
                    pieces.push(data);
                }
            }
        }
        let mut at = (texts + text_data.len() as u32).next_multiple_of(8);
        let mut out = [first, second, third].concat();
        for data in &pieces {
            for v in [address + at, data.len() as u32, 0, 0] {
                out.extend(v.to_le_bytes());
            }
            at = (at + data.len() as u32).next_multiple_of(8);
        }
        out.extend(text_data);
        for data in pieces {
            out.resize(out.len().next_multiple_of(8), 0);
            out.extend(data);
        }
        out
    }
}

fn put32(data: &mut [u8], at: usize, value: u32) {
    data[at..at + 4].copy_from_slice(&value.to_le_bytes());
}

/// A section without its content.
#[derive(Clone, Copy)]
struct Section {
    /// Where its line in the header is.
    line: usize,
    address: u32,
    memory: u32,
    start: u32,
    size: u32,
}

/// The program with changed resources. A signature would be wrong afterwards, so it is an error
/// when it isn't replaced by another one, and is removed.
pub(crate) fn with_resources(
    program: &[u8],
    has_console: bool,
    is_signed_later: bool,
    change: impl FnOnce(&mut Resources) -> Result<(), &'static str>,
) -> Result<Vec<u8>, &'static str> {
    let damaged = "is damaged";
    let mut data = program.to_vec();
    let get16 = |data: &[u8], at| u16_at(data, at).ok_or(damaged);
    let get32 = |data: &[u8], at| u32_at(data, at).ok_or(damaged);
    let pe = get32(&data, 0x3c)? as usize;
    let count = usize::from(get16(&data, pe + 6)?);
    let optional = pe + 24;
    let table = optional + usize::from(get16(&data, pe + 20)?);
    let folders = optional
        + if get16(&data, optional)? == 0x20b {
            112
        } else {
            96
        };
    if get32(&data, folders - 4)? < 6 {
        return Err("has a header without a place for resources");
    }
    let memory_step = get32(&data, optional + 32)?;
    let file_step = get32(&data, optional + 36)?;
    // The format has at most 64 K for files. Pages of memory can be larger, but no processor for Windows has any above that either.
    let is_step = |step: u32| step.is_power_of_two() && step <= 0x1_0000;
    if !is_step(memory_step) || !is_step(file_step) {
        return Err(damaged);
    }
    let (resource_folder, signature_folder) = (folders + 16, folders + 32);
    let moves_folder = folders + 40;

    let signature = get32(&data, signature_folder)? as usize;
    if signature != 0 {
        if !is_signed_later {
            return Err(
                "is signed, and needs another signature after it has got its icon and version. Name the certificate in \
                 MOSAIC_WINDOWS_CERTIFICATE, or give the program without its signature",
            );
        }
        if signature + get32(&data, signature_folder + 4)? as usize != data.len() {
            return Err("has a signature that isn't at its end");
        }
        data.truncate(signature);
        data[signature_folder..signature_folder + 8].fill(0);
    }

    let mut sections = Vec::new();
    for i in 0..count {
        let line = table + i * 40;
        sections.push(Section {
            line,
            memory: get32(&data, line + 8)?,
            address: get32(&data, line + 12)?,
            size: get32(&data, line + 16)?,
            start: get32(&data, line + 20)?,
        });
    }
    let end_of = |s: &Section| match s.size {
        0 => 0,
        size => s.start as usize + size as usize,
    };
    let end = sections.iter().map(end_of).max().ok_or(damaged)?;
    // Programs have 2 GB of memory for all of it.
    let is_too_far = |s: &Section| u64::from(s.address) + u64::from(s.memory) > 1 << 31;
    if end > data.len() || sections.iter().any(is_too_far) {
        return Err(damaged);
    }

    let own = get32(&data, resource_folder)?;
    let place = sections.iter().position(|s| s.address == own && own != 0);
    let mut all = Resources::default();
    if let Some(s) = place.map(|i| sections[i]) {
        let bytes = data
            .get(s.start as usize..s.start as usize + s.size as usize)
            .ok_or(damaged)?;
        all = Resources::read(bytes, s.address).ok_or("has damaged resources")?;
    }
    change(&mut all)?;

    // The section with resources is the last one, or only the one follows that says what changes when the program is moved in memory. Only the
    // header points to these two, so they can change their places. In any other order the old section stays, and a new one is added.
    let moves = get32(&data, moves_folder)?;
    let can_replace = place.is_some_and(|i| {
        let rest = &sections[i + 1..];
        rest.len() <= 1 && rest.iter().all(|s| s.address == moves)
    });
    let tail = data.split_off(end);
    let mut kept_moves = None;
    if let (Some(i), true) = (place, can_replace) {
        if let Some(s) = sections.get(i + 1) {
            let bytes = data.get(s.start as usize..end).ok_or(damaged)?.to_vec();
            let line = data.get(s.line..s.line + 40).ok_or(damaged)?.to_vec();
            kept_moves = Some((line, s.memory, bytes));
        }
        data.truncate(sections[i].start as usize);
        sections.truncate(i);
    }
    let added = 1 + usize::from(kept_moves.is_some());
    let lines_end = table + (sections.len() + added) * 40;
    let first = sections
        .iter()
        .filter(|s| s.size > 0)
        .map(|s| s.start)
        .min();
    if lines_end > first.ok_or(damaged)? as usize
        || lines_end > get32(&data, optional + 60)? as usize
    {
        return Err("has no room in its header for another section");
    }

    let last = sections.last().ok_or(damaged)?;
    let mut address = (last.address + last.memory.max(1)).next_multiple_of(memory_step);
    let mut line = table + sections.len() * 40;
    let mut add = |data: &mut Vec<u8>, header: &[u8], memory: u32, bytes: &[u8]| {
        data.resize(data.len().next_multiple_of(file_step as usize), 0);
        let start = data.len() as u32;
        data.extend(bytes);
        data.resize(data.len().next_multiple_of(file_step as usize), 0);
        let size = data.len() as u32 - start;
        data[line..line + 40].copy_from_slice(header);
        for (at, v) in [(8, memory), (12, address), (16, size), (20, start)] {
            put32(data, line + at, v);
        }
        let here = address;
        address = (address + memory.max(1)).next_multiple_of(memory_step);
        line += 40;
        here
    };
    let mut header = b".rsrc\0\0\0".to_vec();
    header.resize(36, 0);
    // Data that is read and never written.
    header.extend(0x4000_0040u32.to_le_bytes());
    // The place is known before the content, which needs it.
    let here = (last.address + last.memory.max(1)).next_multiple_of(memory_step);
    let bytes = all.write(here);
    add(&mut data, &header, bytes.len() as u32, &bytes);
    put32(&mut data, resource_folder, here);
    put32(&mut data, resource_folder + 4, bytes.len() as u32);
    if let Some((header, memory, bytes)) = kept_moves {
        let here = add(&mut data, &header, memory, &bytes);
        put32(&mut data, moves_folder, here);
    }
    let sections = sections.len() + added;
    data[pe + 6..pe + 8].copy_from_slice(&(sections as u16).to_le_bytes());
    put32(&mut data, optional + 56, address);
    let mut initialized = 0;
    for i in 0..sections {
        if get32(&data, table + i * 40 + 36)? & 0x40 != 0 {
            let size = get32(&data, table + i * 40 + 16)?;
            initialized = u32::checked_add(initialized, size).ok_or(damaged)?;
        }
    }
    put32(&mut data, optional + 8, initialized);
    // With a window or with a console.
    let subsystem = if has_console { 3u16 } else { 2 };
    data[optional + 68..optional + 70].copy_from_slice(&subsystem.to_le_bytes());

    // What MinGW leaves behind the sections: names of functions, with which the header also finds long names of sections.
    let symbols = get32(&data, pe + 12)? as usize;
    if symbols >= end {
        let moved = symbols - end + data.len();
        put32(&mut data, pe + 12, moved as u32);
    }
    data.extend(tail);
    put32(&mut data, optional + 64, 0);
    let sum = data.chunks(2).fold(0u32, |sum, two| {
        let v = sum + u32::from(two[0]) + (u32::from(two.get(1).copied().unwrap_or(0)) << 8);
        (v & 0xffff) + (v >> 16)
    });
    let length = data.len() as u32;
    put32(&mut data, optional + 64, sum + length);
    Ok(data)
}

/// The version of a program or library as `1.2.3.4`, and the number of its language. `None` when it doesn't say one.
pub(crate) fn file_version(data: &[u8]) -> Option<(String, u16)> {
    if !data.starts_with(b"MZ") {
        return None;
    }
    let pe = u32_at(data, 0x3c)? as usize;
    let optional = pe.checked_add(24)?;
    let folders = if u16_at(data, optional)? == 0x20b {
        112
    } else {
        96
    };
    if u32_at(data, optional + folders - 4)? < 3 {
        return None;
    }
    let own = u32_at(data, optional + folders + 16)?;
    let table = optional + usize::from(u16_at(data, pe + 20)?);
    let section = |i: usize| {
        let line = table + i * 40;
        let size = u32_at(data, line + 16)?;
        let inside = own.checked_sub(u32_at(data, line + 12)?)?;
        let start = u32_at(data, line + 20)? as usize;
        let bytes = data.get(start..start.checked_add(size as usize)?)?;
        bytes.get(inside as usize..).filter(|b| !b.is_empty())
    };
    let section = (0..usize::from(u16_at(data, pe + 6)?)).find_map(section)?;
    let all = Resources::read(section, own)?;
    let versions = all.0.get(&Name::Number(VERSION))?;
    let block = versions.values().next()?.values().next()?;
    // Behind three numbers and `VS_VERSION_INFO`.
    if u32_at(block, 40)? != 0xfeef_04bd {
        return None;
    }
    let (high, low) = (u32_at(block, 48)?, u32_at(block, 52)?);
    let [a, b, c, d] = [high >> 16, high & 0xffff, low >> 16, low & 0xffff];
    let name: Vec<u8> = "Translation\0"
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    let at = block.windows(name.len()).position(|w| w == name);
    let language = at.and_then(|at| u16_at(block, (at + name.len()).next_multiple_of(4)));
    Some((format!("{a}.{b}.{c}.{d}"), language.unwrap_or(0)))
}

/// What the properties of the file show.
pub(crate) fn version(app: &App) -> Vec<u8> {
    let [major, minor, patch] = app.numbers();
    let mut fixed = Vec::new();
    let high = u32::from(major) << 16 | u32::from(minor);
    let low = u32::from(patch) << 16;
    // Twice: for the file and for the product. Then no flags, a program for Windows NT.
    for v in [
        0xfeef_04bd,
        0x10000,
        high,
        low,
        high,
        low,
        0x3f,
        0,
        0x40004,
        1,
        0,
        0,
        0,
    ] {
        fixed.extend(v.to_le_bytes());
    }
    let file = format!("{}.exe", app.command);
    let description = match app.summary.is_empty() {
        true => &app.name,
        false => &app.summary,
    };
    let strings: Vec<Vec<u8>> = [
        ("CompanyName", &app.publisher),
        // The task manager calls the program like this.
        ("FileDescription", &app.name),
        ("FileVersion", &app.version),
        ("InternalName", &app.command),
        ("LegalCopyright", &app.copyright),
        ("OriginalFilename", &file),
        ("ProductName", &app.name),
        ("ProductVersion", &app.version),
        ("Comments", description),
    ]
    .into_iter()
    .filter(|(_, value)| !value.is_empty())
    .map(|(key, value)| {
        let units: Vec<u16> = value.encode_utf16().chain([0]).collect();
        let bytes: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
        block(key, &bytes, units.len(), true, &[])
    })
    .collect();
    let table = block("040904B0", &[], 0, true, &strings);
    let strings = block("StringFileInfo", &[], 0, true, &[table]);
    let translation = block("Translation", &[9, 4, 0xb0, 4], 4, false, &[]);
    let translations = block("VarFileInfo", &[], 0, true, &[translation]);
    block(
        "VS_VERSION_INFO",
        &fixed,
        fixed.len(),
        false,
        &[strings, translations],
    )
}

fn block(key: &str, value: &[u8], length: usize, is_text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0, 0];
    out.extend((length as u16).to_le_bytes());
    out.extend(u16::from(is_text).to_le_bytes());
    key.encode_utf16()
        .chain([0])
        .for_each(|u| out.extend(u.to_le_bytes()));
    out.resize(out.len().next_multiple_of(4), 0);
    out.extend(value);
    for child in children {
        out.resize(out.len().next_multiple_of(4), 0);
        out.extend(child);
    }
    let size = out.len() as u16;
    out[..2].copy_from_slice(&size.to_le_bytes());
    out
}

/// Without it, Windows would draw old controls in dialogs, stretch windows on sharp displays, and take text for that of an old code page.
pub(crate) fn manifest(app: &App, arch: Arch, [level, ui_access]: Rights) -> String {
    let [major, minor, patch] = app.numbers();
    let arch = match arch {
        Arch::X86 => "x86",
        Arch::X86_64 => "amd64",
        Arch::Arm => "arm",
        Arch::Arm64 => "arm64",
    };
    let id = escape(&app.id);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<assemblyIdentity type="win32" name="{id}" version="{major}.{minor}.{patch}.0" processorArchitecture="{arch}"/>
<dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="{level}" uiAccess="{ui_access}"/></requestedPrivileges></security></trustInfo>
<compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/></application></compatibility>
<application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
<dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
<dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
<activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
<longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
</windowsSettings></application>
</assembly>
"#
    )
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A file with a version.
    pub fn library() -> Vec<u8> {
        let mut new = Resources::default();
        new.set_only(
            VERSION,
            version(&App::new("A", "org.example.a", "3.0.65535")),
        );
        program(&new)
    }

    #[test]
    fn resources_can_be_read_again() {
        let mut one = Resources::default();
        one.set(ICON, 7, vec![1; 5]);
        one.set(VERSION, 1, vec![2; 9]);
        one.set_named(DATA, "LICENSES", b"text".to_vec());
        let bytes = one.write(0x5000);
        let again = Resources::read(&bytes, 0x5000).unwrap();
        assert_eq!(one.0, again.0);
        assert!(Resources::read(&bytes[..40], 0x5000).is_none());
    }

    fn old() -> Resources {
        let mut old = Resources::default();
        old.set(ICON, 9, vec![9; 3]);
        old.set(99, 1, vec![5; 3]);
        old
    }

    #[test]
    fn versions_of_files_can_be_read() {
        assert_eq!(file_version(&program(&old())), None);
        assert_eq!(file_version(b"text"), None);
        let app = App::new("A", "org.example.a", "3.0.65535");
        let mut new = Resources::default();
        new.set_only(VERSION, version(&app));
        // Without the last part, which has the language.
        let mut short = version(&app);
        short.truncate(short.len() - 32);
        let whole = program(&new);
        assert_eq!(file_version(&whole), Some(("3.0.65535.0".into(), 1033)));
        for end in 0..whole.len() {
            file_version(&whole[..end]);
        }
        new.set_only(VERSION, short);
        assert_eq!(
            file_version(&program(&new)),
            Some(("3.0.65535.0".into(), 0))
        );
    }

    /// A program with only headers and three sections: code, resources and moves.
    fn program(old: &Resources) -> Vec<u8> {
        let mut data = vec![0; 0x400];
        data[..2].copy_from_slice(b"MZ");
        put32(&mut data, 0x3c, 0x40);
        data[0x40..0x44].copy_from_slice(b"PE\0\0");
        data[0x44..0x48].copy_from_slice(&[0x64, 0x86, 3, 0]);
        data[0x54] = 240;
        let optional = 0x58;
        data[optional..optional + 2].copy_from_slice(&[0x0b, 2]);
        for (at, v) in [(32, 0x1000), (36, 0x200), (60, 0x400), (108, 16)] {
            put32(&mut data, optional + at, v);
        }
        let old = old.write(0x2000);
        put32(&mut data, optional + 128, 0x2000);
        put32(&mut data, optional + 128 + 24, 0x3000);
        for (i, (memory, name)) in [(0x10, b'c'), (old.len() as u32, b'r'), (0x10, b'm')]
            .iter()
            .enumerate()
        {
            let line = optional + 240 + i * 40;
            data[line] = *name;
            let i = i as u32;
            for (at, v) in [
                (8, *memory),
                (12, 0x1000 * (i + 1)),
                (16, 0x600),
                (20, 0x400 + i * 0x600),
            ] {
                put32(&mut data, line + at, v);
            }
        }
        assert!(old.len() <= 0x600);
        for bytes in [&[1; 0x10][..], &old, &[3; 0x10]] {
            data.extend(bytes);
            let size = data.len() - 0x400;
            data.resize(0x400 + size.next_multiple_of(0x600), 0);
        }
        // Symbols behind everything.
        let end = data.len() as u32;
        put32(&mut data, 0x4c, end);
        data.extend(b"symbols");
        data
    }

    #[test]
    fn sections_behind_the_resources_move() {
        let change = |all: &mut Resources| {
            all.set(ICON, 1, vec![4; 0x1200]);
            Ok(())
        };
        let data = with_resources(&program(&old()), false, false, change).unwrap();
        let optional = 0x58;
        let word = |at| u32_at(&data, at).unwrap();
        assert_eq!(u16_at(&data, 0x46), Some(3));
        assert_eq!(
            (word(optional + 128), word(optional + 128 + 24)),
            (0x2000, 0x4000)
        );
        assert_eq!(word(optional + 56), 0x5000);
        assert_eq!(&data[word(0x4c) as usize..], b"symbols");
        let line = optional + 240 + 80;
        let moves = word(line + 20) as usize;
        assert_eq!(
            (data[line], &data[moves..moves + 0x10]),
            (b'm', &[3; 0x10][..])
        );
        let (start, size) = (word(line - 40 + 20) as usize, word(line - 40 + 16) as usize);
        let all = Resources::read(&data[start..start + size], 0x2000).unwrap();
        assert_eq!(all.0.len(), 2);
        assert_eq!(all.0[&Name::Number(ICON)].len(), 2);
        assert_eq!(all.0[&Name::Number(99)].len(), 1);
    }

    #[test]
    fn icons_and_data_of_the_program_stay() {
        let picture = |v: u8| vec![(16, vec![v; 40])];
        let mut all = Resources::default();
        // Group 1 and group 5 share picture 2, and only group 1 has picture 1.
        all.set(ICON, 1, vec![1; 40]);
        all.set(ICON, 2, vec![2; 40]);
        let two = [picture(1), picture(2)].concat();
        all.set(GROUP_ICON, 1, directory(&two, Some(&[1, 2])));
        all.set(GROUP_ICON, 5, directory(&picture(2), Some(&[2])));
        all.set_icon([picture(7), picture(8)].concat()).unwrap();
        let groups = &all.0[&Name::Number(GROUP_ICON)];
        assert_eq!(
            groups.keys().collect::<Vec<_>>(),
            [&Name::Number(1), &Name::Number(5)]
        );
        let mut shown = Vec::new();
        for group in groups.values() {
            for entry in group[&LANGUAGE][6..].chunks(14) {
                let number = Name::Number(u16_at(entry, 12).unwrap().into());
                shown.push(all.0[&Name::Number(ICON)][&number][&LANGUAGE][0]);
            }
        }
        assert_eq!(shown, [7, 8, 2]);
        assert_eq!(all.0[&Name::Number(ICON)].len(), 3);

        all.set(GROUP_ICON, 0, Vec::new());
        assert!(all.set_icon(picture(7)).is_err());
        all.names(GROUP_ICON).remove(&Name::Number(0));
        all.set_named(GROUP_ICON, "MAINICON", Vec::new());
        assert!(all.set_icon(picture(7)).is_err());

        all.set_named(DATA, "MYDATA", vec![1]);
        all.set_named(DATA, "LICENSES", vec![2]);
        assert_eq!(all.0[&Name::Number(DATA)].len(), 2);
    }

    #[test]
    fn a_program_keeps_its_rights() {
        let rights = |text: &str| {
            let mut all = Resources::default();
            all.set_only(MANIFEST, text.into());
            let one = all.rights();
            let units = text.encode_utf16().flat_map(u16::to_le_bytes);
            all.set_only(MANIFEST, [0xff, 0xfe].into_iter().chain(units).collect());
            assert_eq!(all.rights(), one);
            one
        };
        let usual = Some(["asInvoker", "false"]);
        assert_eq!(Resources::default().rights(), usual);
        assert_eq!(rights("<assembly/>"), usual);
        let level =
            "<a:requestedExecutionLevel\n level = 'requireAdministrator' uiAccess=\"true\"/>";
        assert_eq!(rights(level), Some(["requireAdministrator", "true"]));
        assert_eq!(rights(&format!("a<!--{level}-->b")), usual);
        assert_eq!(rights("<requestedExecutionLevel level=\"all\"/>"), None);
        let app = App::new("A", "org.example.a", "1");
        let ours = manifest(&app, Arch::X86_64, ["highestAvailable", "false"]);
        assert_eq!(rights(&ours), Some(["highestAvailable", "false"]));
    }

    #[test]
    fn damaged_programs_are_no_reason_to_panic() {
        let whole = program(&old());
        for end in 0..whole.len() {
            let _ = with_resources(&whole[..end], true, true, |_| Ok(()));
        }
    }
}
