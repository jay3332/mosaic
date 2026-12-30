//! Which files of a repository a version has, and which repositories can't be used.
//!
//! A repository can come from anybody. Nothing in it may lead out of its folder, fill the disk, or mean something else on
//! another system: then the same version would have other files there.

use std::collections::HashMap;

use mosaic_base::decompose;

/// The most files that a version can have.
pub(crate) const MOST_FILES: usize = 20_000;
/// The most files and folders that a commit can have, with everything that is left out.
pub(crate) const MOST_ENTRIES: usize = 80_000;
/// The most bytes that the files of a version can have together.
pub(crate) const MOST_BYTES: u64 = 256 << 20;
/// The most bytes in the path of a file. Some programs on Windows can't open paths with more than 260 characters, and
/// the folder of the cache needs some of them.
pub(crate) const LONGEST_PATH: usize = 160;

/// A file in a commit.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Entry {
    /// From the root of the repository, with `/`.
    pub path: String,
    /// The name of its content for `git`.
    pub object: String,
    pub size: u64,
}

/// The files of a commit, while they are listed.
#[derive(Default)]
pub(crate) struct Tree {
    pub files: Vec<Entry>,
    /// How many lines there were.
    entries: usize,
    bytes: u64,
    /// How each path and each folder on the way is written, by the [`form`] in which some systems compare them.
    spellings: HashMap<String, String>,
}

impl Tree {
    /// What the files need on a disk, or a little more: each file and folder takes some room of its own.
    pub fn size(&self) -> u64 {
        self.bytes + self.entries as u64 * 4096
    }

    /// Adds a line of `git ls-tree -r -t -l -z`, or says why the version can't be used.
    pub fn add(&mut self, line: &[u8]) -> Result<(), String> {
        // Listing takes time even for what nobody gets, and a small repository can have it a billion times.
        self.entries += 1;
        if self.entries > MOST_ENTRIES {
            return Err(format!("it has more than {MOST_ENTRIES} files and folders"));
        }
        let unreadable = || "`git` lists its files in a way that can't be read".to_owned();
        let tab = line.iter().position(|byte| *byte == b'\t');
        let (about, path) = line.split_at(tab.ok_or_else(unreadable)?);
        let about = std::str::from_utf8(about).map_err(|_| unreadable())?;
        let mut about = about.split_ascii_whitespace();
        let (mode, object, size) = match (about.next(), about.next(), about.next(), about.next()) {
            (Some(mode), Some(_), Some(object), Some(size)) => (mode, object, size),
            _ => return Err(unreadable()),
        };
        let Ok(path) = std::str::from_utf8(&path[1..]) else {
            let shown = String::from_utf8_lossy(&path[1..]);
            return Err(format!(
                "the name of its file {} isn't Unicode",
                show(&shown)
            ));
        };
        // Links could lead anywhere, and other repositories inside of it aren't fetched. Hidden files are settings for
        // tools, which nobody should get by using a package.
        if !mode.starts_with("100") || path.split('/').any(|part| part.starts_with('.')) {
            return Ok(());
        }
        let size: u64 = size.parse().map_err(|_| unreadable())?;
        self.add_file(path, object, size)
    }

    /// Adds a file of an archive, which has nothing but the files of a version.
    pub fn add_packed(&mut self, path: &str, size: u64) -> Result<(), String> {
        let shown = show(path);
        // Whoever unpacks `/etc/x` or `../x` writes somewhere else.
        if path.split('/').any(|part| matches!(part, "" | "." | "..")) {
            return Err(format!("the path {shown} in its archive leads elsewhere"));
        }
        if path.split('/').any(|part| part.starts_with('.')) {
            return Err(format!("its archive has the hidden file {shown}"));
        }
        self.entries += 1;
        self.add_file(path, "", size)
    }

    fn add_file(&mut self, path: &str, object: &str, size: u64) -> Result<(), String> {
        check_name(path)?;
        self.check_spelling(path)?;
        self.bytes = self.bytes.saturating_add(size);
        if self.files.len() == MOST_FILES {
            return Err(format!("it has more than {MOST_FILES} files"));
        }
        if self.bytes > MOST_BYTES {
            return Err(format!("its files have more than {} MB", MOST_BYTES >> 20));
        }
        self.files.push(Entry {
            path: path.to_owned(),
            object: object.to_owned(),
            size,
        });
        Ok(())
    }

    /// Two names can be one file on Windows and macOS.
    fn check_spelling(&mut self, path: &str) -> Result<(), String> {
        let ends = path.match_indices('/').map(|(at, _)| at);
        for end in ends.chain([path.len()]) {
            let part = &path[..end];
            let known = self
                .spellings
                .entry(form(part))
                .or_insert_with(|| part.to_owned());
            if known != part {
                let why = if known.to_lowercase() == part.to_lowercase() {
                    "differ only in upper and lower case"
                } else if fold(known) == fold(part) {
                    "are the same in upper case"
                } else {
                    "differ only in how Unicode writes an accent"
                };
                return Err(format!(
                    "{} and {} {why}, so they are the same on some systems",
                    show(known),
                    show(part)
                ));
            }
        }
        Ok(())
    }
}

/// Upper and lower case as one. `ß` is `ss`, because both are `SS`, as on macOS. Only the Turkish `ı` stays another letter than
/// `i`.
fn fold(path: &str) -> String {
    let upper = path.chars().flat_map(|c| {
        let kept = (c == 'ı').then_some(c);
        kept.into_iter()
            .chain(c.to_uppercase().filter(move |_| kept.is_none()))
    });
    upper.flat_map(char::to_lowercase).collect()
}

/// What two paths have in common that are the same on some systems: upper and lower case are one on Windows and macOS, and
/// `é` is the same as `e` with an accent behind it on macOS.
fn form(path: &str) -> String {
    if path.is_ascii() {
        return path.to_ascii_lowercase();
    }
    let mut letters: Vec<char> = decompose(&fold(path)).chars().collect();
    // One accent above and one below can come in any order.
    let is_accent = |c: &char| ('\u{300}'..='\u{36f}').contains(c);
    for accents in letters.chunk_by_mut(|a, b| is_accent(a) && is_accent(b)) {
        accents.sort_unstable();
    }
    letters.into_iter().collect()
}

/// Whether a path means the same file on every system.
pub(crate) fn check_name(path: &str) -> Result<(), String> {
    let refuse = |why: &str| Err(format!("the name of its file {} {why}", show(path)));
    if path.len() > LONGEST_PATH {
        return refuse(&format!("has more than {LONGEST_PATH} bytes"));
    }
    for part in path.split('/') {
        // `:` opens another stream of a file on Windows, and `\` is what `/` is.
        let is_special = |c: char| c.is_control() || r#"\:*?"<>|"#.contains(c);
        if part.is_empty() || part.contains(is_special) || part.ends_with([' ', '.']) {
            return refuse("doesn't work on Windows");
        }
        // With any ending: `aux.c` is the device, too.
        let stem = part.split('.').next().unwrap_or(part).trim_end();
        let stem = stem.to_ascii_uppercase();
        let is_port = |name: &str| {
            let number = stem.strip_prefix(name);
            number.is_some_and(|rest| {
                let mut rest = rest.chars();
                rest.next()
                    .is_some_and(|c| c.is_ascii_digit() || "¹²³".contains(c))
                    && rest.next().is_none()
            })
        };
        let devices = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];
        if devices.contains(&&*stem) || is_port("COM") || is_port("LPT") {
            return refuse("is the one of a device on Windows");
        }
    }
    Ok(())
}

/// Something from a repository in a message, without what terminals would obey.
pub(crate) fn show(text: &str) -> String {
    let mut shown = String::new();
    for (at, c) in text.chars().enumerate() {
        match c {
            _ if at == 80 => {
                shown.push('…');
                break;
            }
            '\\' | '\'' | '"' => shown.push(c),
            _ => shown.extend(c.escape_debug()),
        }
    }
    format!("`{shown}`")
}

/// The same for a sentence with names or messages of others in it: nobody reads more than this.
pub(crate) fn brief(text: &str) -> String {
    let mut plain = text.chars().filter(|c| !c.is_control());
    let mut shown: String = plain.by_ref().take(400).collect();
    if plain.next().is_some() {
        shown.push('…');
    }
    shown
}
