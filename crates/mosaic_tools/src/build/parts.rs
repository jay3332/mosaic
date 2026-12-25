//! What takes the space in a program: `mosaic build --explain-size`.
//!
//! Linkers write a list of everything that they put into a program, and scripts have a map to their source. The names in there say what each
//! piece belongs to: names of Rust have the crate, and those of the C generator begin with the component.

use std::collections::{BTreeMap, HashMap, HashSet};

use mosaic_base::json::Json;
use mosaic_check::Project;
use mosaic_ir::Program;

use super::native_fonts::{Files, LIST};

/// How many names of a group people see. All are in the JSON.
const SHOWN: usize = 4;

const PROGRAM: &str = "The program";
const STANDARD: &str = "Controls";
const CORE: &str = "Core of Mosaic";
const OTHERS: &str = "Others";

/// Something that takes space, with what it consists of. The largest come first.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Part {
    /// For people: `Text`.
    pub name: &'static str,
    /// In bytes.
    pub size: u64,
    /// Crates, components or files, with their sizes.
    pub of: Vec<(String, u64)>,
}

impl Part {
    /// `harfrust 388.3 kB, read_fonts 228.2 kB`
    pub fn largest(&self) -> String {
        let of = self.of.iter().take(SHOWN);
        let of = of.map(|(name, bytes)| format!("{name} {}", super::size(*bytes)));
        of.collect::<Vec<_>>().join(", ")
    }
}

#[derive(Default)]
struct Sum(BTreeMap<&'static str, BTreeMap<String, u64>>);

impl Sum {
    fn add(&mut self, part: &'static str, name: &str, size: u64) {
        let names = self.0.entry(part).or_default();
        *names.entry(name.to_owned()).or_default() += size;
    }

    fn parts(self) -> Vec<Part> {
        let parts = self.0.into_iter().map(|(name, of)| {
            let mut of: Vec<_> = of.into_iter().filter(|(_, size)| *size > 0).collect();
            of.sort_by_key(|(_, size)| std::cmp::Reverse(*size));
            let size = of.iter().map(|(_, size)| size).sum();
            Part { name, size, of }
        });
        let mut parts: Vec<Part> = parts.filter(|part| part.size > 0).collect();
        parts.sort_by_key(|part| std::cmp::Reverse(part.size));
        parts
    }
}

/// The same with the files that a program takes along. Fonts have the names of their families.
pub fn with_files(mut parts: Vec<Part>, files: &Files) -> Vec<Part> {
    let mut sum = Sum::default();
    for file in &files.all {
        let size = std::fs::metadata(&file.path).map_or(0, |info| info.len());
        match files.families.get(&file.name) {
            Some(families) => sum.add("Fonts", families, size),
            None if file.name == LIST => sum.add("Fonts", &file.name, size),
            None => sum.add("Files", &file.name, size),
        }
    }
    parts.extend(sum.parts());
    parts.sort_by_key(|part| std::cmp::Reverse(part.size));
    parts
}

/// One entry in the list of a linker.
#[derive(Debug, PartialEq, Eq)]
struct Piece<'a> {
    file: &'a str,
    symbol: &'a str,
    size: u64,
}

/// What is in a native program, by the list of the linker. Nothing for a list of a form that isn't known.
pub fn of_program(list: &str, program: &Program, project: &Project) -> Vec<Part> {
    let pieces = if list.contains("# Symbols:") {
        of_apple(list)
    } else if let Some((_, list)) = list.split_once("Linker script and memory map") {
        of_gnu(list)
    } else {
        of_lld(list)
    };
    let is_standard: HashMap<&str, bool> = program
        .comps
        .iter()
        .map(|comp| (comp.name.as_str(), project.is_std(comp.span.file)))
        .collect();
    let having = |is: &dyn Fn(&str) -> bool| -> HashSet<&str> {
        let found = pieces.iter().filter(|piece| is(piece.symbol));
        found.map(|piece| piece.file).collect()
    };
    let rust = having(&|symbol| crate_of(symbol).is_some());
    let core = having(&|symbol| symbol.starts_with("mos_"));
    let own = having(&|symbol| symbol == "main" || is_standard.contains_key(owner(symbol)));
    let mut sum = Sum::default();
    for Piece { file, symbol, size } in pieces {
        if let Some(name) = crate_of(symbol) {
            sum.add(part_of_crate(name), name, size);
        } else if rust.contains(file) {
            sum.add("Texts and tables", "of libraries", size);
        } else if core.contains(file) {
            sum.add(CORE, "values, lists and views", size);
        } else if own.contains(file) {
            match is_standard.get(owner(symbol)) {
                Some(true) => sum.add(STANDARD, owner(symbol), size),
                Some(false) => sum.add(PROGRAM, owner(symbol), size),
                None => sum.add(PROGRAM, "functions and values", size),
            }
        } else {
            sum.add(
                OTHERS,
                file.rsplit(['/', '\\']).next().unwrap_or(file),
                size,
            );
        }
    }
    sum.parts()
}

/// `Button` in `Button_set_icon`
fn owner(symbol: &str) -> &str {
    symbol.split(['_', '.']).next().unwrap_or(symbol)
}

/// The crate in a name of Rust: `mosaic_text` in `_RNvNtCsjC9_11mosaic_text4line`, and in the older form `_ZN11mosaic_text4line17h0123E`.
fn crate_of(symbol: &str) -> Option<&str> {
    let numbered = |text: &'_ str| -> Option<(usize, usize)> {
        let digits = text.bytes().take_while(u8::is_ascii_digit).count();
        Some((digits, text[..digits].parse().ok()?))
    };
    if let Some(at) = symbol.find("_R") {
        let rest = &symbol[at + 2..];
        // `Cs`, a number that keeps crates of one name apart, `_`, and the length of the name.
        let mut from = 0;
        while let Some(at) = rest[from..].find("Cs") {
            from += at + 2;
            let Some(end) = rest[from..].find('_') else {
                break;
            };
            let after = &rest[from + end + 1..];
            let is_number = rest[from..from + end]
                .bytes()
                .all(|b| b.is_ascii_alphanumeric());
            if let Some((digits, length)) = numbered(after).filter(|_| is_number) {
                let name = &after[digits..];
                let name = name.strip_prefix('_').unwrap_or(name);
                return name.get(..length).filter(|name| !name.is_empty());
            }
        }
    }
    let rest = &symbol[symbol.find("_ZN")? + 3..];
    let (digits, length) = numbered(rest)?;
    let first = rest[digits..].get(..length)?;
    // An `impl`: `_$LT$alloc..string..String$u20$as$u20$…`
    let first = first.trim_start_matches('_');
    let first = first.strip_prefix("$LT$").unwrap_or(first);
    let name = first.split("..").next().unwrap_or(first);
    let name = name.rsplit('$').next().unwrap_or(name);
    (!name.is_empty()).then_some(name)
}

/// What people know a crate for.
fn part_of_crate(name: &str) -> &'static str {
    let begins = |all: &[&str]| all.iter().any(|begin| name.starts_with(begin));
    if begins(&[
        "harfrust",
        "read_fonts",
        "skrifa",
        "font",
        "mosaic_text",
        "yoke",
        "zerovec",
        "icu_",
        "unicode",
    ]) {
        "Text"
    } else if begins(&["mosaic_locale"]) {
        "Languages"
    } else if begins(&["mosaic_scene", "mosaic_layout", "mosaic_rt"]) {
        "Views and layout"
    } else if begins(&["mosaic_gpu"]) {
        "Graphics card"
    } else if begins(&["mosaic_paint", "mosaic_3d", "mosaic_shader"]) {
        "Painting"
    } else if begins(&["mosaic_image"]) {
        "Pictures"
    } else if begins(&["mosaic_media"]) {
        "Sound and video"
    } else if begins(&["mosaic_tui"]) {
        "Terminal"
    } else if begins(&["accesskit"]) {
        "Screen readers"
    } else if begins(&[
        "mosaic_shell",
        "objc2",
        "block2",
        "dispatch2",
        "x11",
        "wayland",
        "windows",
        "zbus",
        "zvariant",
    ]) {
        "Windows and the system"
    } else if begins(&["rustls", "ring", "ureq", "webpki", "http"]) {
        "Network"
    } else if [
        "core",
        "alloc",
        "std",
        "compiler_builtins",
        "panic_abort",
        "panic_unwind",
        "hashbrown",
        "gimli",
        "addr2line",
        "object",
        "rustc_demangle",
        "miniz_oxide",
        "memchr",
        "unwind",
    ]
    .contains(&name)
    {
        "Library of Rust"
    } else {
        OTHERS
    }
}

fn hex(text: &str) -> Option<u64> {
    u64::from_str_radix(text.strip_prefix("0x").unwrap_or(text), 16).ok()
}

/// The list of Apple's linker: a table of files, one of sections, and one of symbols.
fn of_apple(list: &str) -> Vec<Piece<'_>> {
    let mut files: HashMap<&str, &str> = HashMap::new();
    // They only take space once the program runs.
    let mut empty = Vec::new();
    let mut table = "";
    let mut pieces = Vec::new();
    for line in list.lines() {
        if let Some(title) = line.strip_prefix("# ") {
            if let Some(title) = title.strip_suffix(':') {
                table = title;
            }
            continue;
        }
        let numbered = |text: &'_ str| {
            let (number, name) = text.strip_prefix('[')?.split_once("] ")?;
            Some((number.trim().to_owned(), name.len()))
        };
        match table {
            "Object files" => {
                if let Some((number, name)) =
                    line.strip_prefix('[').and_then(|l| l.split_once("] "))
                {
                    files.insert(number.trim(), name);
                }
            }
            "Sections" => {
                let all: Vec<&str> = line.split_whitespace().collect();
                if let [at, size, _, "__bss" | "__thread_bss" | "__common"] = all[..]
                    && let (Some(at), Some(size)) = (hex(at), hex(size))
                {
                    empty.push(at..at + size);
                }
            }
            "Symbols" => {
                let mut all = line.splitn(3, '\t');
                let (Some(at), Some(size), Some(rest)) = (all.next(), all.next(), all.next())
                else {
                    continue;
                };
                let (Some(at), Some(size), Some((number, name))) =
                    (hex(at.trim()), hex(size.trim()), numbered(rest))
                else {
                    continue;
                };
                if empty.iter().any(|range| range.contains(&at)) {
                    continue;
                }
                let name = &rest[rest.len() - name..];
                pieces.push(Piece {
                    file: files.get(&*number).copied().unwrap_or_default(),
                    symbol: name.strip_prefix('_').unwrap_or(name),
                    size,
                });
            }
            _ => {}
        }
    }
    pieces
}

/// The function or value that a section is for: `.text.App_show` and `.rdata$App_show`. Nothing for a section that doesn't take space in the file.
fn symbol_of(section: &str) -> Option<&str> {
    let section = section.strip_prefix('.')?;
    let begins = [
        "bss", "tbss", "debug", "comment", "note", "symtab", "strtab", "shstrtab",
    ];
    if begins.iter().any(|begin| section.starts_with(begin)) {
        return None;
    }
    let kinds = [
        "text.unlikely",
        "text.startup",
        "text.exit",
        "text.hot",
        "text",
        "data.rel.ro.local",
        "data.rel.ro",
        "data.rel",
        "data",
        "rodata",
        "rdata",
        "gcc_except_table",
        "tdata",
        "xdata",
        "pdata",
    ];
    for kind in kinds {
        if let Some(rest) = section.strip_prefix(kind) {
            if rest.is_empty() {
                return Some("");
            }
            if let Some(name) = rest.strip_prefix(['.', '$']) {
                return Some(name);
            }
        }
    }
    Some("")
}

/// The list of GNU's linker: ` .text.name  0x1139  0x10 file.o`, where a long name has a line of its own.
fn of_gnu(list: &str) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    let mut long = None;
    for line in list.lines() {
        let own_line = long.take();
        let Some(line) = line.strip_prefix(' ') else {
            continue;
        };
        let (section, rest) = match own_line {
            Some(section) if line.starts_with(' ') => (section, line.trim_start()),
            _ if line.starts_with('.') => match line.split_once(' ') {
                Some((section, rest)) => (section, rest.trim_start()),
                None => {
                    long = Some(line.trim_end());
                    continue;
                }
            },
            _ => continue,
        };
        let mut all = rest.splitn(2, ' ');
        let (Some(at), Some(rest)) = (all.next().and_then(hex), all.next()) else {
            continue;
        };
        let Some((size, file)) = rest.trim_start().split_once(' ') else {
            continue;
        };
        // What isn't loaded has no address.
        if let (true, Some(size), Some(symbol)) = (at > 0, hex(size), symbol_of(section)) {
            let file = file.trim();
            pieces.push(Piece { file, symbol, size });
        }
    }
    pieces
}

/// The list of LLVM's linker, and of mold: address, address in the file, size, alignment, and `file.o:(.text.name)`.
fn of_lld(list: &str) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    for line in list.lines() {
        let Some((front, section)) = line.strip_suffix(')').and_then(|l| l.rsplit_once(":("))
        else {
            continue;
        };
        let mut rest = front;
        let mut numbers = [""; 4];
        for number in &mut numbers {
            rest = rest.trim_start();
            let end = rest.find(' ').unwrap_or(rest.len());
            (*number, rest) = rest.split_at(end);
        }
        if let (Some(1..), Some(size), Some(symbol)) =
            (hex(numbers[0]), hex(numbers[2]), symbol_of(section))
        {
            let file = rest.trim();
            pieces.push(Piece { file, symbol, size });
        }
    }
    pieces
}

/// What is in a script, by its map.
pub fn of_script(script: &str, map: &str) -> Vec<Part> {
    let Ok(map) = Json::parse(map) else {
        return Vec::new();
    };
    let sources: Vec<&str> = match map.get("sources") {
        Some(Json::Arr(all)) => all.iter().filter_map(Json::as_str).collect(),
        _ => Vec::new(),
    };
    let mappings = map.get("mappings").and_then(Json::as_str).unwrap_or("");
    let mut sum = Sum::default();
    let mut add = |source: Option<i64>, size: u64| {
        let source = source.and_then(|at| sources.get(usize::try_from(at).ok()?));
        match source {
            Some(source) if source.starts_with("std/") => sum.add(STANDARD, source, size),
            Some(source) => sum.add(PROGRAM, source, size),
            None => sum.add(CORE, "what all programs have", size),
        }
    };
    let mut source = 0;
    let mut mapped = mappings.split(';');
    for line in script.split_inclusive('\n') {
        let length = line.encode_utf16().count() as i64;
        let (mut column, mut now) = (0, None);
        for segment in mapped.next().unwrap_or("").split(',') {
            let values = numbers(segment);
            let Some(step) = values.first() else { continue };
            let next = (column + step).min(length);
            add(now, (next - column).max(0) as u64);
            column = next;
            now = values.get(1).map(|step| {
                source += step;
                source
            });
        }
        add(now, (length - column).max(0) as u64);
    }
    sum.parts()
}

/// Adds the scripts that aren't Mosaic, by their package.
pub fn with_scripts(parts: Vec<Part>, files: &[(String, Vec<u8>)]) -> Vec<Part> {
    let mut sum = Sum::default();
    for part in parts {
        for (name, size) in part.of {
            sum.add(part.name, &name, size);
        }
    }
    let is_script = |path: &str| {
        [".js", ".mjs", ".json"]
            .iter()
            .any(|end| path.ends_with(end))
    };
    for (path, bytes) in files.iter().filter(|(path, _)| is_script(path)) {
        let mut parts = path.splitn(4, '/').skip(1);
        let name = match (parts.next(), parts.next()) {
            (Some(scope), Some(name)) if scope.starts_with('@') => format!("{scope}/{name}"),
            (Some(name), _) if path.starts_with("packages/") => name.to_owned(),
            _ => path.clone(),
        };
        sum.add("Packages and scripts", &name, bytes.len() as u64);
    }
    sum.parts()
}

/// The numbers in a piece of `mappings`: digits with 5 bits, the first of which has the sign.
fn numbers(segment: &str) -> Vec<i64> {
    let mut all = Vec::new();
    let (mut value, mut shift) = (0_i64, 0);
    for c in segment.bytes() {
        let digit = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            _ => 63,
        };
        value |= i64::from(digit & 31) << shift;
        shift += 5;
        if digit & 32 == 0 {
            all.push(if value & 1 == 1 {
                -(value >> 1)
            } else {
                value >> 1
            });
            (value, shift) = (0, 0);
        } else if shift > 40 {
            break;
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::{Piece, crate_of, numbers, of_apple, of_gnu, of_lld, of_script};

    #[test]
    fn crates_in_names() {
        let name = "_RNvMNtCsjC9K09W4mbP_12mosaic_scene5frameNtB2_5Frame";
        assert_eq!(crate_of(name), Some("mosaic_scene"));
        // A name that begins with a digit or `_` has another one in front.
        assert_eq!(crate_of("_RNvCs1_4__ab1f"), Some("_ab1"));
        assert_eq!(
            crate_of("_ZN4core3fmt5write17h0123456789abcdefE"),
            Some("core")
        );
        let of_impl = "_ZN60_$LT$alloc..string..String$u20$as$u20$core..fmt..Display$GT$3fmt17hE";
        assert_eq!(crate_of(of_impl), Some("alloc"));
        assert_eq!(crate_of("Button_show"), None);
        assert_eq!(crate_of("mos_Rust"), None);
    }

    #[test]
    fn lists_of_linkers() {
        let of = |file, symbol, size| Piece { file, symbol, size };
        let apple = "# Object files:\n[  0] linker synthesized\n[ 12] /a b/x.o\n# Sections:\n# Address\tSize    \tSegment\tSection\n0x100\t0x20\t__TEXT\t__text\n0x200\t0x10\t__DATA\t__bss\n# Symbols:\n# Address\tSize    \tFile  Name\n0x100\t0x20\t[ 12] _App_show\n0x200\t0x10\t[ 12] _nothing\n# Dead Stripped Symbols:\n<<dead>>\t0x20\t[ 12] _gone\n";
        assert_eq!(of_apple(apple), [of("/a b/x.o", "App_show", 0x20)]);
        let gnu = "\n.text           0x0000000000401000      0x1f5\n .text          0x0000000000401000       0x2f /lib/crt1.o\n .text.App_show\n                0x0000000000401030       0x10 /a b/x.o\n                0x0000000000401030                App_show\n .rdata$App_x   0x0000000000402000        0x8 x.o\n .bss.big       0x0000000000404000     0x1000 x.o\n .debug_info    0x0000000000000000      0x100 x.o\n *fill*         0x0000000000401040        0x4 \n";
        let right = [
            of("/lib/crt1.o", "", 0x2f),
            of("/a b/x.o", "App_show", 0x10),
            of("x.o", "App_x", 8),
        ];
        assert_eq!(of_gnu(gnu), right);
        let lld = "             VMA              LMA     Size Align Out     In      Symbol\n          201000           201000       30    16 .text\n          201000           201000       2f    16         /a b/x.o:(.text.App_show)\n          201000           201000       2f     1                 App_show\n               0                0       10     1         x.o:(.debug_str)\n";
        assert_eq!(of_lld(lld), [of("/a b/x.o", "App_show", 0x2f)]);
    }

    #[test]
    fn maps_of_scripts() {
        assert_eq!(numbers("AAgBC"), [0, 0, 16, 1]);
        assert_eq!(numbers("D"), [-1]);
        // Two characters of nobody, three of the first file, and a line of the second.
        let map =
            r#"{"version":3,"sources":["main.mos","std/ui/buttons.mos"],"mappings":"EAAA;ACAA"}"#;
        let parts = of_script("ab123\nxyz", map);
        let all: Vec<(&str, u64)> = parts.iter().map(|part| (part.name, part.size)).collect();
        assert_eq!(
            all,
            [("The program", 4), ("Controls", 3), ("Core of Mosaic", 2)]
        );
    }
}
