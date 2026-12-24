//! Finished programs, and what their headers say about them.

use crate::Error;
use std::fmt;
use std::path::{Path, PathBuf};

/// A system that programs are made for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub enum System {
    MacOs,
    Windows,
    Linux,
    Android,
    Ios,
    /// The simulators of Xcode, whose programs are different ones.
    IosSimulator,
}

impl fmt::Display for System {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            System::MacOs => "macOS",
            System::Windows => "Windows",
            System::Linux => "Linux",
            System::Android => "Android",
            System::Ios => "iOS",
            System::IosSimulator => "the simulators of iOS",
        })
    }
}

/// A kind of processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[allow(missing_docs)]
pub enum Arch {
    X86,
    X86_64,
    Arm,
    Arm64,
}

/// A program for one system and one kind of processor. On Android, a library with the program in it.
#[derive(Clone, Debug)]
pub struct Program {
    /// The file.
    pub path: PathBuf,
    /// What it runs on.
    pub system: System,
    /// What it runs on.
    pub arch: Arch,
    /// The oldest version of macOS or iOS on which it starts.
    pub(crate) oldest: Option<(u32, u32)>,
    pub(crate) data: Vec<u8>,
}

impl Program {
    /// Reads a program and finds out from its header what it is for.
    pub fn read(path: &Path) -> Result<Program, Error> {
        let data = std::fs::read(path).map_err(|e| Error::file(path, e))?;
        let wrong = |why: &str| Error::program(path, why);
        let (system, arch, oldest) = match data.get(..4) {
            Some([0xcf, 0xfa, 0xed, 0xfe]) => mach_o(&data),
            Some([0xca, 0xfe, 0xba, 0xbe | 0xbf]) => {
                let why = "holds programs for several processors. Give each of them as a file of its own: they are put together here";
                return Err(wrong(why));
            }
            Some([0x7f, b'E', b'L', b'F']) => elf(&data).map(|(s, a)| (s, a, None)),
            Some([b'M', b'Z', ..]) => pe(&data).map(|a| (System::Windows, a, None)),
            _ => return Err(wrong("isn't a program that I know")),
        }
        .ok_or_else(|| wrong("is a kind of program or library that can't be packed"))?;
        // A linker that was stopped leaves this.
        let end = match system {
            System::Windows => pe_end(&data),
            System::Linux | System::Android => Elf::new(&data).map(|e| e.end),
            _ => mach_o_end(&data),
        };
        let end = end.ok_or_else(|| wrong("is damaged"))?;
        if end > data.len() as u64 {
            let has = data.len();
            let why = format!("is cut off: it says that it has {end} bytes, and has {has}");
            return Err(wrong(&why));
        }
        // Static programs can have neither mark, and libraries for Android have this one.
        if (system, arch) == (System::Linux, Arch::Arm)
            && u32_at(&data, 36).is_some_and(|flags| flags & 0x200 != 0)
        {
            let why = "is for ARM without hardware floating point. Packages for Linux are for `armhf`, which has it";
            return Err(wrong(why));
        }
        Ok(Program {
            path: path.to_owned(),
            system,
            arch,
            oldest,
            data,
        })
    }
}

/// The programs for a system in a fixed order. For iOS, those for its simulators come with them.
pub(crate) fn choose(programs: &[Program], system: System) -> Result<Vec<&Program>, Error> {
    let fits = |p: &&Program| {
        p.system == system || system == System::Ios && p.system == System::IosSimulator
    };
    let mut chosen: Vec<&Program> = programs.iter().filter(fits).collect();
    if chosen.is_empty() {
        return Err(Error::NoProgram(system));
    }
    chosen.sort_by_key(|p| (p.system == System::IosSimulator, p.arch));
    if let Some(two) = chosen
        .windows(2)
        .find(|two| (two[0].system, two[0].arch) == (two[1].system, two[1].arch))
    {
        let why = format!(
            "is for the same system and processor as {}",
            two[0].path.display()
        );
        return Err(Error::program(&two[1].path, why));
    }
    Ok(chosen)
}

pub(crate) fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    let bytes = data.get(at..at.checked_add(2)?)?;
    Some(u16::from_le_bytes(bytes.try_into().ok()?))
}

pub(crate) fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    let bytes = data.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes(bytes.try_into().ok()?))
}

pub(crate) fn u64_at(data: &[u8], at: usize) -> Option<u64> {
    let bytes = data.get(at..at.checked_add(8)?)?;
    Some(u64::from_le_bytes(bytes.try_into().ok()?))
}

type Oldest = Option<(u32, u32)>;

fn mach_o(data: &[u8]) -> Option<(System, Arch, Oldest)> {
    let arch = match u32_at(data, 4)? {
        0x0100_0007 => Arch::X86_64,
        0x0100_000c => Arch::Arm64,
        _ => return None,
    };
    // Only programs, no libraries.
    if u32_at(data, 12)? != 2 {
        return None;
    }
    for (kind, at) in commands(data)? {
        let (platform, version) = match kind {
            0x32 => (u32_at(data, at + 8)?, u32_at(data, at + 12)?),
            // Older ways to say it.
            0x24 => (1, u32_at(data, at + 8)?),
            0x25 if arch == Arch::X86_64 => (7, u32_at(data, at + 8)?),
            0x25 => (2, u32_at(data, at + 8)?),
            _ => continue,
        };
        let system = match platform {
            1 => System::MacOs,
            2 => System::Ios,
            7 => System::IosSimulator,
            _ => return None,
        };
        return Some((system, arch, Some((version >> 16, version >> 8 & 255))));
    }
    Some((System::MacOs, arch, None))
}

pub(crate) const SEGMENT: u32 = 0x19;
pub(crate) const SIGNATURE: u32 = 0x1d;

/// The kinds of the lines in the header of a program for Apple's systems, and where they are. All of them are inside of the file.
pub(crate) fn commands(data: &[u8]) -> Option<Vec<(u32, usize)>> {
    let mut all = Vec::new();
    let mut at = 32usize;
    for _ in 0..u32_at(data, 16)? {
        let (kind, size) = (u32_at(data, at)?, u32_at(data, at + 4)? as usize);
        let least = match kind {
            SEGMENT => 72,
            SIGNATURE => 16,
            _ => 8,
        };
        if size < least || size > data.len() - at {
            return None;
        }
        all.push((kind, at));
        at += size;
    }
    Some(all)
}

/// Where the last thing in the file ends.
fn mach_o_end(data: &[u8]) -> Option<u64> {
    let mut end = 0;
    for (kind, at) in commands(data)? {
        end = end.max(match kind {
            SEGMENT => u64_at(data, at + 40)?.checked_add(u64_at(data, at + 48)?)?,
            SIGNATURE => u64::from(u32_at(data, at + 8)?) + u64::from(u32_at(data, at + 12)?),
            _ => 0,
        });
    }
    Some(end)
}

fn pe_end(data: &[u8]) -> Option<u64> {
    let at = u32_at(data, 0x3c)? as usize;
    let table = at + 24 + usize::from(u16_at(data, at + 20)?);
    let mut end = 0;
    for i in 0..usize::from(u16_at(data, at + 6)?) {
        let line = table + i * 40;
        let (size, start) = (u32_at(data, line + 16)?, u32_at(data, line + 20)?);
        if size > 0 {
            end = end.max(u64::from(start) + u64::from(size));
        }
    }
    Some(end)
}

fn pe(data: &[u8]) -> Option<Arch> {
    let at = u32_at(data, 0x3c)? as usize;
    if data.get(at..at + 4)? != b"PE\0\0" || u16_at(data, at + 22)? & 0x2000 != 0 {
        return None;
    }
    match u16_at(data, at + 4)? {
        0x14c => Some(Arch::X86),
        0x8664 => Some(Arch::X86_64),
        0xaa64 => Some(Arch::Arm64),
        _ => None,
    }
}

fn elf(data: &[u8]) -> Option<(System, Arch)> {
    let elf = Elf::new(data)?;
    let arch = elf.arch?;
    if elf.is_android() {
        // A program for its command line can't be an app.
        let is_library = u16_at(data, 16)? == 3 && !elf.has_starter();
        return is_library.then_some((System::Android, arch));
    }
    elf.is_program().then_some((System::Linux, arch))
}

/// The parts of an ELF file that matter for packages.
pub(crate) struct Elf<'a> {
    data: &'a [u8],
    is_64: bool,
    pub arch: Option<Arch>,
    entry: u64,
    segments: Vec<Segment>,
    /// Where the last thing in the file ends that is loaded, or the table of sections.
    end: u64,
}

struct Segment {
    kind: u32,
    offset: u64,
    address: u64,
    size: u64,
    align: u64,
}

/// What a program for Linux needs from the system.
#[derive(Debug, Default, PartialEq)]
pub(crate) struct Needs {
    /// The names of its libraries.
    pub libraries: Vec<String>,
    /// The versions that these have to have, each with the library.
    pub versions: Vec<(String, String)>,
    /// Folders in which it looks for its libraries first.
    pub search: Vec<String>,
    /// The program that loads it. Libraries and static programs have none.
    pub starter: Option<String>,
}

impl<'a> Elf<'a> {
    pub fn new(data: &'a [u8]) -> Option<Elf<'a>> {
        // Only the byte order that all of these processors use.
        if data.get(..4)? != b"\x7fELF" || data.get(5)? != &1 {
            return None;
        }
        let is_64 = data[4] == 2;
        // Processors with 64 bits can also have programs with 32, which need a system that is made for them.
        let arch = match (u16_at(data, 18)?, is_64) {
            (3, false) => Some(Arch::X86),
            (40, false) => Some(Arch::Arm),
            (62, true) => Some(Arch::X86_64),
            (183, true) => Some(Arch::Arm64),
            _ => None,
        };
        let word = |at64: usize, at32: usize| match is_64 {
            true => u64_at(data, at64),
            false => u32_at(data, at32).map(u64::from),
        };
        let half = |at64: usize, at32: usize| u16_at(data, if is_64 { at64 } else { at32 });
        let start = usize::try_from(word(32, 28)?).ok()?;
        let step = usize::from(half(54, 42)?);
        let mut segments = Vec::new();
        for i in 0..usize::from(half(56, 44)?) {
            let at = start.checked_add(i * step)?;
            let word = |at64: usize, at32: usize| match is_64 {
                true => u64_at(data, at + at64),
                false => u32_at(data, at + at32).map(u64::from),
            };
            segments.push(Segment {
                kind: u32_at(data, at)?,
                offset: word(8, 4)?,
                address: word(16, 8)?,
                size: word(32, 16)?,
                align: word(48, 28)?,
            });
        }
        let sections = u64::from(half(58, 46)?) * u64::from(half(60, 48)?);
        let mut end = word(40, 32)?.checked_add(sections)?;
        for s in segments.iter().filter(|s: &&Segment| s.kind == 1) {
            end = end.max(s.offset.checked_add(s.size)?);
        }
        Some(Elf {
            data,
            end,
            is_64,
            arch,
            entry: word(24, 24)?,
            segments,
        })
    }

    fn bytes(&self, segment: &Segment) -> Option<&'a [u8]> {
        let start = usize::try_from(segment.offset).ok()?;
        self.data
            .get(start..start.checked_add(usize::try_from(segment.size).ok()?)?)
    }

    fn has_starter(&self) -> bool {
        self.segments.iter().any(|s| s.kind == 3)
    }

    /// Whether it can be started, and isn't only a library.
    pub fn is_program(&self) -> bool {
        // Static programs have no starter either, but they do have a place where they begin.
        u16_at(self.data, 16) == Some(2) || self.has_starter() || self.entry != 0
    }

    /// A note in it says so.
    pub fn is_android(&self) -> bool {
        self.segments.iter().any(|s| {
            let bytes = || self.bytes(s).unwrap_or_default();
            s.kind == 4 && bytes().windows(8).any(|w| w == b"Android\0")
        })
    }

    /// The largest size of a page of memory with which the file can be loaded.
    pub fn page(&self) -> u64 {
        let loaded = self.segments.iter().filter(|s| s.kind == 1);
        loaded.map(|s| s.align).min().unwrap_or(1)
    }

    /// What the dynamic section and the versions of symbols say. Nothing for a static program.
    pub fn needs(&self) -> Option<Needs> {
        let mut needs = Needs::default();
        if let Some(starter) = self.segments.iter().find(|s| s.kind == 3) {
            let starter = String::from_utf8_lossy(self.bytes(starter)?);
            needs.starter = Some(starter.trim_end_matches('\0').to_owned());
        }
        let Some(dynamic) = self.segments.iter().find(|s| s.kind == 2) else {
            return Some(needs);
        };
        let dynamic = self.bytes(dynamic)?;
        let step = if self.is_64 { 16 } else { 8 };
        let entries: Vec<(u64, u64)> = dynamic
            .chunks_exact(step)
            .map_while(|e| match self.is_64 {
                true => Some((u64_at(e, 0)?, u64_at(e, 8)?)),
                false => Some((u32_at(e, 0)?.into(), u32_at(e, 4)?.into())),
            })
            .take_while(|(tag, _)| *tag != 0)
            .collect();
        let value = |wanted| entries.iter().find(|(tag, _)| *tag == wanted).map(|e| e.1);
        let Some(names) = value(5).and_then(|a| self.place(a)) else {
            return Some(needs);
        };
        let name = |offset: u64| {
            let rest = self.data.get(names.checked_add(offset as usize)?..)?;
            let end = rest.iter().position(|b| *b == 0)?;
            str::from_utf8(&rest[..end]).ok()
        };
        for (_, offset) in entries.iter().filter(|(tag, _)| *tag == 1) {
            needs.libraries.push(name(*offset)?.to_owned());
        }
        // The newer way to say it hides the older one.
        if let Some(list) = value(29).or_else(|| value(15)) {
            needs.search = name(list)?.split(':').map(str::to_owned).collect();
        }
        // The table of versions that it needs from others.
        if let (Some(at), Some(count)) = (value(0x6fff_fffe), value(0x6fff_ffff)) {
            let mut at = self.place(at)?;
            for _ in 0..count {
                let library = name(u32_at(self.data, at + 4)?.into())?;
                let mut one = at + u32_at(self.data, at + 8)? as usize;
                for _ in 0..u16_at(self.data, at + 2)? {
                    let version = name(u32_at(self.data, one + 8)?.into())?;
                    needs
                        .versions
                        .push((library.to_owned(), version.to_owned()));
                    match u32_at(self.data, one + 12)? as usize {
                        0 => break,
                        next => one += next,
                    }
                }
                match u32_at(self.data, at + 12)? as usize {
                    0 => break,
                    next => at += next,
                }
            }
        }
        Some(needs)
    }

    /// Where in the file an address is.
    fn place(&self, address: u64) -> Option<usize> {
        let inside =
            |s: &&Segment| s.kind == 1 && address >= s.address && address - s.address < s.size;
        let segment = self.segments.iter().find(inside)?;
        let place = (address - segment.address).checked_add(segment.offset)?;
        usize::try_from(place).ok().filter(|p| *p < self.data.len())
    }
}

/// Programs for tests, with nothing in them but what they say about themselves.
#[cfg(test)]
pub(crate) mod sample {
    /// A program for Linux with 64 bits.
    #[derive(Default)]
    pub struct Sample<'a> {
        pub libraries: &'a [&'a str],
        /// Libraries, each with the name of a version.
        pub versions: &'a [(&'a str, &'a str)],
        pub search: &'a str,
        /// The program that loads it, for a program that isn't static.
        pub starter: &'a str,
    }

    impl Sample<'_> {
        pub fn file(&self) -> Vec<u8> {
            let mut names = vec![0];
            let mut name = |text: &str| {
                let at = names.len() as u64;
                names.extend(text.as_bytes());
                names.push(0);
                at
            };
            let mut dynamic: Vec<(u64, u64)> =
                self.libraries.iter().map(|l| (1, name(l))).collect();
            if !self.search.is_empty() {
                dynamic.push((29, name(self.search)));
            }
            let starter = name(self.starter) as usize;
            let mut versions = Vec::new();
            for (library, version) in self.versions {
                let (library, version) = (name(library) as u32, name(version) as u32);
                for v in [1 | 1 << 16, library, 16, 32, 0, 0, version, 0] {
                    versions.extend(u32::to_le_bytes(v));
                }
            }
            // The header, three segments, then the versions, the names and the dynamic section.
            let start = 64 + 3 * 56;
            let table = start + versions.len();
            let end = table + names.len();
            dynamic.push((5, table as u64));
            if !self.versions.is_empty() {
                let count = self.versions.len() as u64;
                dynamic.extend([(0x6fff_fffe, start as u64), (0x6fff_ffff, count)]);
            }
            dynamic.push((0, 0));
            let size = end + dynamic.len() * 16;

            let mut out = b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0".to_vec();
            out.extend([2, 0, 62, 0, 1, 0, 0, 0]);
            for v in [start as u64, 64, 0] {
                out.extend(v.to_le_bytes());
            }
            for v in [0, 0, 64, 56, 3, 0, 0, 0] {
                out.extend(u16::to_le_bytes(v));
            }
            // The third one is nothing when nobody loads the program.
            let kind = if self.starter.is_empty() { 0 } else { 3 };
            let starter = (kind, table + starter, self.starter.len() + 1);
            for (kind, at, size) in [(1u32, 0, size), (2, end, size - end), starter] {
                out.extend(kind.to_le_bytes());
                out.extend([0; 4]);
                for v in [at, at, at, size, size, 1] {
                    out.extend((v as u64).to_le_bytes());
                }
            }
            out.extend(versions);
            out.extend(names);
            for (tag, value) in dynamic {
                out.extend(tag.to_le_bytes());
                out.extend(value.to_le_bytes());
            }
            out
        }
    }
}
