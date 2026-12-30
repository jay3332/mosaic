//! What the functions of `files` do on a disk, for finished programs and for those that run in the interpreter: `mosaic_tools` has this file as
//! a module too. So it uses nothing but the standard library.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs::{self, DirBuilder, File, Metadata, OpenOptions};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Why something didn't work: the cases of `FileError`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Problem {
    NotFound,
    Denied,
    Failed(String),
    AlreadyExists,
}

impl From<io::Error> for Problem {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            ErrorKind::NotFound => Self::NotFound,
            ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => Self::Denied,
            ErrorKind::AlreadyExists => Self::AlreadyExists,
            _ => Self::Failed(error.to_string()),
        }
    }
}

fn failed(why: &str) -> Problem {
    Problem::Failed(why.to_owned())
}

const A_FOLDER: &str = "this is a folder";
const NO_FILE: &str = "this is neither a file nor a folder";
const NO_FOLDER: &str = "this isn't a folder";
const IN_A_FILE: &str = "only a folder can have files in it";
pub(crate) const LARGER: &str = "The file is larger than 2 GB";
const TOO_LARGE: &str = "a part of a file can have 2 GB at most";
/// So many bytes can be in a list.
pub(crate) const MOST: u64 = i32::MAX as u64;

/// A `File` of the library.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub path: String,
    pub name: String,
    pub size: u64,
    /// In ms since 1970.
    pub changed: Option<f64>,
    pub is_folder: bool,
}

// Names

/// The real paths of files whose names aren't Unicode, by the paths that programs have for them.
static ODD_NAMES: Mutex<Option<HashMap<PathBuf, PathBuf>>> = Mutex::new(None);

fn odd_names() -> MutexGuard<'static, Option<HashMap<PathBuf, PathBuf>>> {
    ODD_NAMES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `./a` is `a`.
fn key(path: &Path) -> &Path {
    path.strip_prefix(".").unwrap_or(path)
}

/// The name of a file in a folder as text. One that isn't Unicode has U+FFFD in it, and [`real`] finds the file by that.
fn text_of(folder: &Path, name: &OsStr) -> String {
    if let Some(name) = name.to_str() {
        return name.to_owned();
    }
    let (mut text, real) = (name.to_string_lossy().into_owned(), folder.join(name));
    let mut odd = odd_names();
    let odd = odd.get_or_insert_default();
    loop {
        let shown = folder.join(&text);
        match odd.get(key(&shown)) {
            Some(known) if *known == real => return text,
            // Another file is called like this.
            Some(_) => {}
            None if fs::symlink_metadata(&shown).is_ok() => {}
            None => {
                odd.insert(key(&shown).to_owned(), real);
                return text;
            }
        }
        text.push(char::REPLACEMENT_CHARACTER);
    }
}

/// The path that a program gets for one of the system, such as one that somebody has chosen.
#[allow(dead_code)]
pub(crate) fn shown(path: &Path) -> String {
    if let Some(path) = path.to_str() {
        return path.to_owned();
    }
    let (mut real, mut shown) = (PathBuf::new(), PathBuf::new());
    for part in path.components() {
        match part {
            Component::Normal(name) => shown.push(text_of(&real, name)),
            other => shown.push(other),
        }
        real.push(part);
    }
    shown.to_string_lossy().into_owned()
}

/// The path on the disk for one that a program has.
pub(crate) fn real(path: PathBuf) -> PathBuf {
    let is_odd = |name: &OsStr| {
        let mut chars = name.to_str().unwrap_or_default().chars();
        chars.any(|c| c == char::REPLACEMENT_CHARACTER)
    };
    if !is_odd(path.as_os_str()) {
        return path;
    }
    let odd = odd_names();
    let mut real = PathBuf::new();
    for part in path.components() {
        real.push(part);
        if is_odd(part.as_os_str())
            && let Some(other) = odd.as_ref().and_then(|odd| odd.get(key(&real)))
        {
            real.clone_from(other);
        }
    }
    real
}

/// What the names of unfinished files begin and end with.
const UNFINISHED: (&str, &str) = (".mosaic-", ".new");

/// A name for something unfinished, in the same folder. Nobody can guess it, and it says nothing of the other name, which may be as long as names
/// can be.
pub(crate) fn beside(path: &Path) -> PathBuf {
    let number = RandomState::new().build_hasher().finish();
    let (start, end) = UNFINISHED;
    path.with_file_name(format!("{start}{number:016x}{end}"))
}

/// Makes something new beside a path, and gives its name too. `make` fails when the name is taken, also by a link.
fn make_beside<T>(path: &Path, make: impl Fn(&Path) -> io::Result<T>) -> io::Result<(PathBuf, T)> {
    let mut tries = 0..10;
    loop {
        let new = beside(path);
        match make(&new) {
            Err(why) if why.kind() == ErrorKind::AlreadyExists && tries.next().is_some() => {}
            made => return Ok((new, made?)),
        }
    }
}

/// Makes a file that isn't there yet, and doesn't follow a link. Nobody else can open a private one until it gets other permissions.
pub(super) fn new_file(place: &Path, is_private: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if is_private {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    #[cfg(not(unix))]
    let _ = is_private;
    options.open(place)
}

/// Makes a folder that isn't there yet. Only its owner can look into it.
fn new_folder(place: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(false).create(place)
}

// Looking

/// Whether a path is the folder where paths begin.
fn is_top(path: &str) -> bool {
    let mut parts = Path::new(path).components();
    parts.all(|part| part == Component::CurDir)
}

/// Whole ones stay whole.
fn in_ms(time: Duration) -> f64 {
    time.as_secs() as f64 * 1e3 + f64::from(time.subsec_nanos()) / 1e6
}

/// How large it is for a program, and when it was changed.
pub(crate) fn size_and_time(about: &Metadata) -> (u64, Option<f64>) {
    let ms = |time: SystemTime| match time.duration_since(UNIX_EPOCH) {
        Ok(after) => in_ms(after),
        Err(before) => -in_ms(before.duration()),
    };
    let size = if about.is_dir() { 0 } else { about.len() };
    (size, about.modified().ok().map(ms))
}

fn entry_of(path: String, name: String, about: &Metadata) -> Entry {
    let (size, changed) = size_and_time(about);
    Entry {
        path,
        name,
        size,
        changed,
        is_folder: about.is_dir(),
    }
}

/// `files.entry`: what is at `place`, which the program calls `path`.
pub(crate) fn entry(place: &Path, path: &str) -> Result<Entry, Problem> {
    let name = Path::new(path).file_name().unwrap_or_default();
    let (path, name) = (path.to_owned(), name.to_string_lossy().into_owned());
    match fs::metadata(place) {
        Ok(about) => Ok(entry_of(path, name, &about)),
        // The folder of the program is there from the start.
        Err(why) if why.kind() == ErrorKind::NotFound && is_top(&path) => Ok(Entry {
            path,
            name,
            size: 0,
            changed: None,
            is_folder: true,
        }),
        // What seems to be in a file isn't there.
        Err(why) if why.kind() == ErrorKind::NotADirectory => Err(Problem::NotFound),
        Err(why) => Err(why.into()),
    }
}

/// `files.entries`
pub(crate) fn entries(place: &Path, path: &str) -> Result<Vec<Entry>, Problem> {
    let found = match fs::read_dir(place) {
        Err(why) if why.kind() == ErrorKind::NotFound && is_top(path) => return Ok(Vec::new()),
        Err(_) if fs::metadata(place).is_ok_and(|about| !about.is_dir()) => {
            return Err(failed(NO_FOLDER));
        }
        other => other?,
    };
    let mut all = Vec::new();
    for file in found {
        let file = file?;
        let name = text_of(place, &file.file_name());
        // A program that was stopped in the middle leaves them behind.
        if name.starts_with(UNFINISHED.0) && name.ends_with(UNFINISHED.1) {
            continue;
        }
        // A link is what it leads to, unless that is gone. A file can go meanwhile too.
        let about = fs::metadata(file.path()).or_else(|_| fs::symlink_metadata(file.path()));
        let Ok(about) = about else {
            continue;
        };
        let path = if is_top(path) {
            name.clone()
        } else if path.ends_with(std::path::is_separator) {
            format!("{path}{name}")
        } else {
            format!("{path}/{name}")
        };
        all.push(entry_of(path, name, &about));
    }
    all.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(all)
}

// Reading

/// Whether Windows can take a name for a device in every folder, such as `con` and `nul.txt`. Newer versions do that less often, but a file with
/// such a name would stop a program elsewhere: whoever reads `con` waits for the keyboard.
pub(super) fn is_device(name: &str) -> bool {
    let name = name.split(['.', ':']).next().unwrap_or_default();
    let name = name.trim_end_matches(' ').to_ascii_lowercase();
    if matches!(&*name, "con" | "prn" | "aux" | "nul" | "conin$" | "conout$") {
        return true;
    }
    let number = name.strip_prefix("com").or(name.strip_prefix("lpt"));
    let mut number = number.unwrap_or_default().chars();
    matches!(
        (number.next(), number.next()),
        (Some('0'..='9' | '¹' | '²' | '³'), None)
    )
}

/// Refuses the names of devices, on Windows only.
fn check_name(place: &Path) -> Result<(), Problem> {
    let name = place.file_name().unwrap_or_default();
    match cfg!(windows) && is_device(&name.to_string_lossy()) {
        true => Err(failed(NO_FILE)),
        false => Ok(()),
    }
}

/// Whether what is at a place can be used like a file, if there is something. Whoever opens a pipe waits until somebody else does, and all other
/// work with files would wait too.
fn check(place: &Path) -> Result<(), Problem> {
    check_name(place)?;
    match fs::metadata(place) {
        Ok(about) if about.is_dir() => Err(failed(A_FOLDER)),
        Ok(about) if !about.is_file() => Err(failed(NO_FILE)),
        _ => Ok(()),
    }
}

/// Opens a file for reading.
pub(crate) fn open(place: &Path) -> Result<File, Problem> {
    check(place)?;
    Ok(File::open(place)?)
}

/// Whether there is something that gives bytes and is no file, such as a pipe.
pub(crate) fn is_stream(place: &Path) -> bool {
    fs::metadata(place).is_ok_and(|about| !about.is_dir() && !about.is_file())
}

/// All that comes out of it, which can take as long as the program runs.
pub(crate) fn stream(place: &Path) -> Result<Vec<u8>, Problem> {
    let mut bytes = Vec::new();
    File::open(place)?.take(MOST + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MOST {
        return Err(failed(LARGER));
    }
    Ok(bytes)
}

/// `files.read_part`: what is there at this moment, also in a file that grows.
pub(crate) fn part(
    place: &Path,
    from: i64,
    to: i64,
    whole_lines: bool,
) -> Result<Vec<u8>, Problem> {
    let mut file = open(place)?;
    let size = file.metadata()?.len();
    part_of(&mut file, size, from, to, whole_lines)
}

/// The same for what is open already, or in memory. A wrong `size` only costs time.
pub(crate) fn part_of(
    file: &mut (impl Read + Seek),
    size: u64,
    from: i64,
    to: i64,
    whole_lines: bool,
) -> Result<Vec<u8>, Problem> {
    let (from, to) = (from.max(0).cast_unsigned(), to.max(0).cast_unsigned());
    let count = to.saturating_sub(from);
    if count > MOST {
        return Err(failed(TOO_LARGE));
    }
    let mut part = Vec::new();
    if count == 0 {
        return Ok(part);
    }
    // Some that aren't on a disk say that they are empty.
    let there = size.saturating_sub(from).min(count);
    let there = usize::try_from(there).unwrap_or(usize::MAX);
    part.try_reserve_exact(there)
        .map_err(|_| io::Error::from(ErrorKind::OutOfMemory))?;
    match file.seek(SeekFrom::Start(from)) {
        // So far no file can go.
        Err(why) if why.kind() == ErrorKind::InvalidInput => return Ok(part),
        other => other?,
    };
    file.by_ref().take(count).read_to_end(&mut part)?;
    if whole_lines {
        end_with_line(file, &mut part, count)?;
    }
    Ok(part)
}

/// Leaves out what is behind the last line break. If there is none, it reads on to the next one or to the end.
fn end_with_line(file: &mut impl Read, part: &mut Vec<u8>, count: u64) -> Result<(), Problem> {
    let is_break = |byte: &u8| *byte == b'\n';
    if let Some(last) = part.iter().rposition(is_break) {
        part.truncate(last + 1);
        return Ok(());
    }
    if (part.len() as u64) < count {
        return Ok(());
    }
    let mut more = vec![0; 64 << 10];
    loop {
        let count = match file.read(&mut more) {
            Ok(count) => count,
            Err(why) if why.kind() == ErrorKind::Interrupted => continue,
            Err(why) => return Err(why.into()),
        };
        let end = more[..count].iter().position(is_break);
        part.extend_from_slice(&more[..end.map_or(count, |at| at + 1)]);
        if part.len() as u64 > MOST {
            return Err(failed(TOO_LARGE));
        }
        if count == 0 || end.is_some() {
            return Ok(());
        }
    }
}

// Changing

/// How folders are made that something needs.
pub(crate) type Make = fn(&Path) -> io::Result<()>;

/// Why there can't be a folder with something in it.
fn no_folder(why: io::Error) -> Problem {
    match why.kind() {
        ErrorKind::AlreadyExists | ErrorKind::NotADirectory => failed(IN_A_FILE),
        _ => why.into(),
    }
}

/// Makes the folder that something is to be in.
pub(crate) fn make_above(place: &Path, make: Make) -> Result<(), Problem> {
    match place.parent() {
        Some(folder) if !folder.as_os_str().is_empty() => make(folder).map_err(no_folder),
        _ => Ok(()),
    }
}

/// `files.whole_path`: a path that means the same to every program.
pub(crate) fn whole_path(place: &Path, make: Make) -> Result<String, Problem> {
    let place = std::path::absolute(place)?;
    make_above(&place, make)?;
    let path = place.to_str();
    path.map(str::to_owned)
        .ok_or_else(|| failed("its name isn't Unicode"))
}

/// `files.append`. Gives how the file is then.
pub(crate) fn append(place: &Path, bytes: &[u8], make: Make) -> Result<Metadata, Problem> {
    make_above(place, make)?;
    check(place)?;
    let mut file = OpenOptions::new().append(true).create(true).open(place)?;
    file.write_all(bytes)?;
    Ok(file.metadata()?)
}

/// `files.write`, when its folder is there. Gives how the file is then.
pub(crate) fn write(place: &Path, bytes: &[u8], overwrite: bool) -> Result<Metadata, Problem> {
    if !overwrite {
        check_name(place)?;
        return Ok(create(place, bytes)?);
    }
    check(place)?;
    Ok(replace(place, bytes, true)?)
}

/// Writes a file in one step: whoever reads it finds the old content or the new one. One that is `lasting` is there also when the computer stops
/// right afterwards.
pub(crate) fn replace(path: &Path, bytes: &[u8], lasting: bool) -> io::Result<Metadata> {
    // A link to a file stays one, and so do the permissions of the file.
    let path = &fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let old = fs::metadata(path).ok();
    let (new, mut file) = make_beside(path, |new| new_file(new, old.is_some()))?;
    let fill = move || {
        file.write_all(bytes)?;
        if let Some(old) = old {
            // Where that isn't allowed, a file for its owner alone is better than none.
            let _ = file.set_permissions(old.permissions());
        }
        if lasting {
            file.sync_all()?;
        }
        file.metadata()
    };
    fill()
        .and_then(|about| fs::rename(&new, path).map(|()| about))
        .inspect_err(|_| {
            let _ = fs::remove_file(&new);
        })
}

/// Writes a file that isn't there yet, also in one step. Of several programs that try it at the same time, one succeeds.
fn create(path: &Path, bytes: &[u8]) -> io::Result<Metadata> {
    let fill = |mut file: File| {
        file.write_all(bytes)?;
        file.sync_all()?;
        file.metadata()
    };
    let (new, file) = make_beside(path, |new| new_file(new, false))?;
    // A second name for the same file is only given when nobody has it.
    let linked = fill(file).and_then(|about| fs::hard_link(&new, path).map(|()| about));
    let _ = fs::remove_file(&new);
    match linked {
        // Some disks have no second names. There, others can see the file while it is written.
        Err(why) if why.kind() != ErrorKind::AlreadyExists => fill(new_file(path, false)?)
            .inspect_err(|_| {
                let _ = fs::remove_file(path);
            }),
        other => other,
    }
}

/// `files.remove`. Of a link, it isn't what the link leads to.
pub(crate) fn remove(place: &Path) -> Result<(), Problem> {
    if fs::symlink_metadata(place).is_ok_and(|about| about.is_dir()) {
        return Err(failed(A_FOLDER));
    }
    Ok(fs::remove_file(place)?)
}

/// `files.make_folder`
pub(crate) fn make_folder(place: &Path, make: Make) -> Result<(), Problem> {
    match make(place) {
        Err(_) if place.is_dir() => Ok(()),
        Err(_) if fs::symlink_metadata(place).is_ok() => Err(Problem::AlreadyExists),
        Err(why) => Err(no_folder(why)),
        Ok(()) => Ok(()),
    }
}

/// Whether something would be in a folder, or be that folder, once it is at `place`.
fn is_inside(place: &Path, folder: &Path) -> bool {
    let Ok(folder) = fs::canonicalize(folder) else {
        return false;
    };
    // What isn't there yet is in the first one above it that is.
    let mut above = place.ancestors().map(|at| {
        let is_here = at.as_os_str().is_empty();
        fs::canonicalize(if is_here { Path::new(".") } else { at })
    });
    above
        .find_map(Result::ok)
        .is_some_and(|above| above.starts_with(folder))
}

/// Makes the folder in which something from elsewhere is to be. A folder can't be in itself, and `new/../folder/x` only tells that it would be when
/// `new` is there too.
fn make_room(
    from: &Path,
    to: &Path,
    is_folder: bool,
    done: &str,
    make: Make,
) -> Result<(), Problem> {
    let check = || match is_folder && is_inside(to, from) {
        true => Err(failed(&format!("a folder can't be {done} into itself"))),
        false => Ok(()),
    };
    check_name(to)?;
    check()?;
    make_above(to, make)?;
    check()
}

/// Whether two paths are one file whose name is only written in another way, on a disk that doesn't tell small letters from capital ones.
fn is_same_name(from: &Path, to: &Path) -> bool {
    let name = |path: &Path| {
        path.file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
    };
    from != to
        && name(from) == name(to)
        && matches!((fs::canonicalize(from), fs::canonicalize(to)), (Ok(a), Ok(b)) if a == b)
}

/// Gives something another name on the same disk, unless there is something with that name.
fn put(from: &Path, to: &Path, is_folder: bool) -> io::Result<()> {
    if !is_folder {
        // A second name is only given when nobody has it. In between it has both, so it is never gone.
        match fs::hard_link(from, to) {
            Ok(()) => {
                return fs::remove_file(from).inspect_err(|_| {
                    let _ = fs::remove_file(to);
                });
            }
            Err(why) if why.kind() == ErrorKind::AlreadyExists => return Err(why),
            // Some disks have no second names.
            Err(_) => {}
        }
    }
    if fs::symlink_metadata(to).is_ok() {
        return Err(ErrorKind::AlreadyExists.into());
    }
    fs::rename(from, to)
}

/// `files.move`
pub(crate) fn rename(from: &Path, to: &Path, make: Make) -> Result<(), Problem> {
    let about = fs::symlink_metadata(from)?;
    if fs::symlink_metadata(to).is_ok() {
        if about.is_symlink() || !is_same_name(from, to) {
            return Err(Problem::AlreadyExists);
        }
        return Ok(fs::rename(from, to)?);
    }
    let is_folder = about.is_dir();
    make_room(from, to, is_folder, "moved", make)?;
    match put(from, to, is_folder) {
        // Another disk.
        Err(why) if why.kind() == ErrorKind::CrossesDevices => move_by_copy(from, to, is_folder),
        other => Ok(other?),
    }
}

/// `files.move` with `overwrite`: a file takes the place of another one in one step. A link to a file stays one.
pub(crate) fn move_over(from: &Path, to: &Path, make: Make) -> Result<(), Problem> {
    let is_folder = fs::symlink_metadata(from)?.is_dir();
    let Ok(there) = fs::metadata(to) else {
        return rename(from, to, make);
    };
    if is_folder || !there.is_file() {
        return Err(Problem::AlreadyExists);
    }
    if is_same_name(from, to) {
        return Ok(fs::rename(from, to)?);
    }
    let to = &fs::canonicalize(to)?;
    if fs::canonicalize(from).is_ok_and(|from| from == *to) {
        return Ok(());
    }
    match fs::rename(from, to) {
        // From another disk, it comes beside its place first.
        Err(why) if why.kind() == ErrorKind::CrossesDevices => {
            let new = beside(to);
            move_by_copy(from, &new, false)?;
            Ok(fs::rename(&new, to).inspect_err(|_| {
                let _ = fs::remove_file(&new);
            })?)
        }
        other => Ok(other?),
    }
}

/// The old one goes only when the new one is complete.
pub(super) fn move_by_copy(from: &Path, to: &Path, is_folder: bool) -> Result<(), Problem> {
    copy_to(from, to, true)?;
    if is_folder {
        return fs::remove_dir_all(from).map_err(|why| {
            Problem::Failed(format!(
                "the folder was copied, but the old one can't be removed: {why}"
            ))
        });
    }
    Ok(fs::remove_file(from).inspect_err(|_| {
        let _ = fs::remove_file(to);
    })?)
}

/// `files.copy`
pub(crate) fn copy(from: &Path, to: &Path, make: Make) -> Result<(), Problem> {
    let about = fs::metadata(from)?;
    if fs::symlink_metadata(to).is_ok() {
        return Err(Problem::AlreadyExists);
    }
    make_room(from, to, about.is_dir(), "copied", make)?;
    // A link is copied as what it leads to.
    copy_to(&fs::canonicalize(from)?, to, false)
}

/// Copies to another place first, so nobody finds half of it at the right one. That place is in a folder of its own beside it, where nobody else can
/// put a link, and has a name that nobody else can find out.
fn copy_to(from: &Path, to: &Path, is_move: bool) -> Result<(), Problem> {
    let about = fs::symlink_metadata(from)?;
    let is_folder = about.is_dir();
    let (around, ()) = make_beside(to, new_folder)?;
    let new = beside(&around.join("new"));
    let copied = copy_all(from, &new, &about, is_move).and_then(|()| {
        // Windows doesn't open folders, and has neither such permissions nor a time that has to be kept for them.
        let folder = is_folder.then(|| File::open(&new).ok()).flatten();
        put(&new, to, is_folder)?;
        // One that is only for reading can't be put elsewhere.
        if let Some(folder) = folder {
            if is_move {
                keep_time(&folder, Some(&about));
            }
            // Where that isn't allowed, a folder for its owner alone is better than none.
            let _ = folder.set_permissions(about.permissions());
        }
        Ok(())
    });
    if copied.is_err() {
        remove_all(&new);
    }
    // When it isn't empty, something in it is somebody else's.
    let _ = fs::remove_dir(&around);
    Ok(copied?)
}

/// Removes what was copied, also folders that are only for reading already.
fn remove_all(place: &Path) {
    let is_folder = |place: &Path| fs::symlink_metadata(place).is_ok_and(|about| about.is_dir());
    if !is_folder(place) {
        let _ = fs::remove_file(place);
        return;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut left = vec![place.to_owned()];
        while let Some(folder) = left.pop() {
            let _ = fs::set_permissions(&folder, fs::Permissions::from_mode(0o700));
            let inside = fs::read_dir(&folder).into_iter().flatten().flatten();
            left.extend(
                inside
                    .map(|file| file.path())
                    .filter(|path| is_folder(path)),
            );
        }
    }
    let _ = fs::remove_dir_all(place);
}

/// Copies a file, a link, or a folder with what is in it. The folder itself doesn't get the permissions of the old one yet.
fn copy_all(from: &Path, to: &Path, about: &Metadata, is_move: bool) -> io::Result<()> {
    copy_one(from, to, about, is_move)?;
    let mut left = Vec::new();
    if about.is_dir() {
        left.push((from.to_owned(), to.to_owned()));
    }
    let mut inner = Vec::new();
    while let Some((from, to)) = left.pop() {
        for file in fs::read_dir(&from)? {
            let name = file?.file_name();
            let (from, to) = (from.join(&name), to.join(&name));
            let about = fs::symlink_metadata(&from)?;
            copy_one(&from, &to, &about, is_move)?;
            if about.is_dir() {
                inner.push((to.clone(), about));
                left.push((from, to));
            }
        }
    }
    // Only now, because nothing can be put into a folder that is only for reading. What is in another one comes first.
    for (to, about) in inner.into_iter().rev() {
        if is_move && let Ok(folder) = open_for_time(&to) {
            keep_time(&folder, Some(&about));
        }
        fs::set_permissions(&to, about.permissions())?;
    }
    Ok(())
}

/// Copies a link, a file, or a folder without what is in it.
fn copy_one(from: &Path, to: &Path, about: &Metadata, is_move: bool) -> io::Result<()> {
    if fs::symlink_metadata(to).is_ok() {
        // `a` and `A` can be two files on one disk and one on the other.
        return Err(io::Error::other(
            "two names in the folder are the same on the other disk",
        ));
    }
    if about.is_symlink() {
        return copy_link(from, to);
    }
    if about.is_dir() {
        return new_folder(to);
    }
    if !about.is_file() {
        return Err(io::Error::other(NO_FILE));
    }
    fs::copy(from, to)?;
    // One that is only for reading can't be opened for this on Windows.
    if let Ok(file) = open_for_time(to) {
        keep_time(&file, is_move.then_some(about));
        if is_move {
            file.sync_all()?;
        }
    }
    Ok(())
}

fn open_for_time(place: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(cfg!(windows)).open(place)
}

/// Something that was moved has its old time, and a copy that of now. Where a disk doesn't let anybody say so, that is no reason to fail.
fn keep_time(file: &File, about: Option<&Metadata>) {
    let time = about.map_or_else(|| Some(SystemTime::now()), |about| about.modified().ok());
    if let Some(time) = time {
        let _ = file.set_modified(time);
    }
}

#[cfg(unix)]
fn copy_link(from: &Path, to: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(fs::read_link(from)?, to)
}

#[cfg(windows)]
fn copy_link(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::fs::{symlink_dir, symlink_file};
    let link = if from.is_dir() {
        symlink_dir
    } else {
        symlink_file
    };
    link(fs::read_link(from)?, to)
}

#[cfg(not(any(unix, windows)))]
fn copy_link(_: &Path, _: &Path) -> io::Result<()> {
    Err(ErrorKind::Unsupported.into())
}

/// Says when a file was changed last, in ms since 1970: in a test that is the time of its clock.
#[allow(dead_code)]
pub(crate) fn set_time(place: &Path, ms: f64) {
    if ms < 0.0 {
        return;
    }
    let rest = Duration::from_nanos((ms.fract() * 1e6).round() as u64);
    let time = UNIX_EPOCH + Duration::from_millis(ms as u64) + rest;
    if let Ok(file) = open_for_time(place) {
        let _ = file.set_modified(time);
    }
}
