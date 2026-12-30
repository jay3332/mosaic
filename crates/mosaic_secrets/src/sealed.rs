//! All secrets of a program in one file, for systems that encrypt and leave the keeping to others.
//!
//! The file is written beside and gets its name when it is whole, so a change that fails leaves the old one. It is read for each call, because
//! the same program may run twice, and changed under a lock.

use std::collections::BTreeMap;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::hash::{BuildHasher, Hasher, RandomState};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::{Ask, Told};

/// Why something can't be encrypted or decrypted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Somebody would have to be asked.
    Locked,
    /// Anything else.
    Failed(String),
}

impl From<Problem> for Told {
    fn from(problem: Problem) -> Self {
        match problem {
            Problem::Locked => Self::Locked,
            Problem::Failed(why) => Self::Failed(why),
        }
    }
}

/// The encryption of a system. Nothing here has any of its own.
pub trait Seal {
    /// Encrypts.
    ///
    /// # Errors
    /// Says why the system doesn't.
    fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, Problem>;

    /// Decrypts.
    ///
    /// # Errors
    /// Says why the system doesn't, for example because its key is gone.
    fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, Problem>;
}

/// What the file begins with, before what is encrypted.
const MAGIC: &[u8; 8] = b"secrets1";

type Texts = BTreeMap<String, String>;

/// What reading has found.
enum Found {
    Texts(Texts),
    /// There is a file, but the system can't decrypt it, or something else came out.
    Unreadable(Problem),
}

/// See the module.
#[derive(Debug)]
pub struct SealedFile<S> {
    path: PathBuf,
    seal: S,
}

impl<S: Seal> SealedFile<S> {
    /// The file in the folder of a program. Neither has to be there.
    pub fn new(folder: &Path, seal: S) -> Self {
        Self {
            path: folder.join("secrets"),
            seal,
        }
    }

    /// Does what was asked for.
    pub fn ask(&self, name: &str, ask: Ask) -> Told {
        let done = match ask {
            Ask::Get => self.read().map(|found| match found {
                Found::Texts(mut texts) => texts.remove(name).map_or(Told::Nothing, Told::Text),
                Found::Unreadable(why) => why.into(),
            }),
            Ask::Set(text) => self.set(name, text),
            Ask::Remove => self.remove(name),
        };
        done.unwrap_or_else(|why| Told::Failed(why.to_string()))
    }

    fn set(&self, name: &str, text: String) -> io::Result<Told> {
        if let Some(folder) = self.path.parent() {
            make_folder(folder)?;
        }
        let _lock = self.lock()?;
        let (mut texts, is_readable) = match self.read()? {
            Found::Texts(texts) => (texts, true),
            // The key can be gone for good, as after a new password that somebody else has set. Then a new file begins.
            Found::Unreadable(Problem::Failed(_)) => (Texts::new(), false),
            Found::Unreadable(why) => return Ok(why.into()),
        };
        texts.insert(name.to_owned(), text);
        self.write(&texts, !is_readable)
    }

    fn remove(&self, name: &str) -> io::Result<Told> {
        if !self.path.exists() {
            return Ok(Told::Done);
        }
        let _lock = self.lock()?;
        match self.read()? {
            Found::Texts(mut texts) => match texts.remove(name) {
                Some(_) => self.write(&texts, false),
                None => Ok(Told::Done),
            },
            Found::Unreadable(why) => Ok(why.into()),
        }
    }

    /// Held until it is dropped. The system lets go of it when the program ends.
    fn lock(&self) -> io::Result<File> {
        let path = self.path.with_extension("lock");
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(path)?;
        file.lock()?;
        Ok(file)
    }

    fn read(&self) -> io::Result<Found> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(why) if why.kind() == ErrorKind::NotFound => {
                return Ok(Found::Texts(Texts::new()));
            }
            Err(why) => return Err(why),
        };
        let broken = || Problem::Failed("the file with the secrets is broken".to_owned());
        let Some(sealed) = bytes.strip_prefix(MAGIC) else {
            return Ok(Found::Unreadable(broken()));
        };
        Ok(match self.seal.open(sealed) {
            Ok(plain) => match unpacked(&plain) {
                Some(texts) => Found::Texts(texts),
                None => Found::Unreadable(broken()),
            },
            Err(why) => Found::Unreadable(why),
        })
    }

    fn write(&self, texts: &Texts, keeps_old: bool) -> io::Result<Told> {
        let sealed = match self.seal.seal(&packed(texts)) {
            Ok(sealed) => sealed,
            Err(why) => return Ok(why.into()),
        };
        let number = RandomState::new().build_hasher().finish();
        let new = self.path.with_extension(format!("{number:016x}.new"));
        let fill = || {
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            let mut file = options.open(&new)?;
            file.write_all(MAGIC)?;
            file.write_all(&sealed)?;
            file.sync_all()?;
            drop(file);
            if keeps_old {
                // Whoever gets the key back still has it.
                fs::rename(&self.path, self.path.with_extension("old"))?;
            }
            fs::rename(&new, &self.path)
        };
        fill().inspect_err(|_| {
            let _ = fs::remove_file(&new);
        })?;
        Ok(Told::Done)
    }
}

/// Nobody else can look into a new one.
fn make_folder(folder: &Path) -> io::Result<()> {
    let mut builder = DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(folder)
}

/// FNV-1a. The system notices that somebody has changed the file, and this that something else has come out, which can be on Windows.
fn checksum(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5, |sum, byte| {
        (sum ^ u32::from(*byte)).wrapping_mul(0x0100_0193)
    })
}

/// A checksum, and each name and text after its length.
fn packed(texts: &Texts) -> Vec<u8> {
    let mut out = vec![0; 4];
    for part in texts.iter().flat_map(|(name, text)| [name, text]) {
        out.extend((part.len() as u64).to_le_bytes());
        out.extend(part.as_bytes());
    }
    let sum = checksum(&out[4..]);
    out[..4].copy_from_slice(&sum.to_le_bytes());
    out
}

fn unpacked(plain: &[u8]) -> Option<Texts> {
    let (sum, mut rest) = plain.split_first_chunk::<4>()?;
    if u32::from_le_bytes(*sum) != checksum(rest) {
        return None;
    }
    let mut part = || {
        let (length, after) = rest.split_first_chunk::<8>()?;
        let length = usize::try_from(u64::from_le_bytes(*length)).ok()?;
        let (text, after) = after.split_at_checked(length)?;
        rest = after;
        String::from_utf8(text.to_vec()).ok()
    };
    let mut texts = Texts::new();
    while let Some(name) = part() {
        texts.insert(name, part()?);
    }
    rest.is_empty().then_some(texts)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    /// Stands in for a system. It turns bits around, which is enough to see that nothing goes past it.
    #[derive(Default)]
    struct Fake {
        /// Another one can't open what this one has sealed.
        key: Cell<u8>,
        problem: Cell<Option<Problem>>,
    }

    impl Fake {
        fn problem(&self) -> Result<(), Problem> {
            let problem = self.problem.take();
            self.problem.set(problem.clone());
            problem.map_or(Ok(()), Err)
        }
    }

    impl Seal for Fake {
        fn seal(&self, plain: &[u8]) -> Result<Vec<u8>, Problem> {
            self.problem()?;
            let key = self.key.get();
            let bytes = plain.iter().map(|byte| byte ^ 0xff);
            Ok(std::iter::once(key).chain(bytes).collect())
        }

        fn open(&self, sealed: &[u8]) -> Result<Vec<u8>, Problem> {
            self.problem()?;
            match sealed.split_first() {
                Some((key, rest)) if *key == self.key.get() => {
                    Ok(rest.iter().map(|byte| byte ^ 0xff).collect())
                }
                _ => Err(Problem::Failed("another key".into())),
            }
        }
    }

    /// A file in a folder of its own, which is gone afterwards.
    struct Here(PathBuf, SealedFile<Fake>);

    impl Here {
        fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("mosaic-secrets-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            Self(folder.clone(), SealedFile::new(&folder, Fake::default()))
        }

        fn get(&self, name: &str) -> Told {
            self.1.ask(name, Ask::Get)
        }

        fn set(&self, name: &str, text: &str) -> Told {
            self.1.ask(name, Ask::Set(text.to_owned()))
        }
    }

    impl Drop for Here {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn text(text: &str) -> Told {
        Told::Text(text.to_owned())
    }

    #[test]
    fn texts_are_there_until_they_are_removed() {
        let here = Here::new("texts");
        assert!(here.get("a") == Told::Nothing);
        assert!(here.1.ask("a", Ask::Remove) == Told::Done);
        assert!(!here.0.exists(), "nothing was kept, so there is no folder");
        assert!(here.set("a", "tok_4f9a81") == Told::Done);
        assert!(here.set("ü", "") == Told::Done);
        assert!(here.set("a", "tok_new\n") == Told::Done);
        assert!(here.get("a") == text("tok_new\n") && here.get("ü") == text(""));
        assert!(here.1.ask("a", Ask::Remove) == Told::Done);
        assert!(here.get("a") == Told::Nothing && here.get("ü") == text(""));
        // Only the file and its lock.
        assert_eq!(fs::read_dir(&here.0).expect("a folder").count(), 2);
    }

    #[test]
    fn a_failure_leaves_the_old_text() {
        let here = Here::new("failure");
        assert!(here.set("a", "old") == Told::Done);
        let before = fs::read(here.0.join("secrets")).expect("a file");
        for problem in [Problem::Locked, Problem::Failed("no".into())] {
            here.1.seal.problem.set(Some(problem.clone()));
            assert!(here.set("a", "new") == Told::from(problem.clone()));
            assert!(here.get("a") == Told::from(problem));
            here.1.seal.problem.set(None);
            assert_eq!(fs::read(here.0.join("secrets")).expect("a file"), before);
            assert!(here.get("a") == text("old"));
        }
        assert_eq!(fs::read_dir(&here.0).expect("a folder").count(), 2);
    }

    /// The key of the system can be gone for good. Then a program must be able to keep something again.
    #[test]
    fn a_file_that_nobody_can_open_is_kept_beside() {
        let here = Here::new("key");
        assert!(here.set("a", "old") == Told::Done);
        let before = fs::read(here.0.join("secrets")).expect("a file");
        here.1.seal.key.set(1);
        assert!(matches!(here.get("a"), Told::Failed(_)));
        assert!(matches!(here.1.ask("a", Ask::Remove), Told::Failed(_)));
        assert!(here.set("a", "new") == Told::Done && here.get("a") == text("new"));
        assert_eq!(
            fs::read(here.0.join("secrets.old")).expect("a file"),
            before
        );
    }

    #[test]
    fn a_broken_file_is_no_text() {
        let here = Here::new("broken");
        assert!(here.set("a", "tok_4f9a81") == Told::Done);
        let path = here.0.join("secrets");
        let whole = fs::read(&path).expect("a file");
        for at in 0..whole.len() {
            let mut other = whole.clone();
            other[at] ^= 1;
            fs::write(&path, &other).expect("it is written");
            assert!(matches!(here.get("a"), Told::Failed(_)), "byte {at}");
            fs::write(&path, &whole[..at]).expect("it is written");
            assert!(matches!(here.get("a"), Told::Failed(_)), "{at} bytes");
        }
    }

    #[test]
    fn nobody_loses_what_others_keep() {
        let here = Here::new("both");
        std::thread::scope(|scope| {
            for one in 0..4 {
                let folder = here.0.clone();
                scope.spawn(move || {
                    let file = SealedFile::new(&folder, Fake::default());
                    for at in 0..10 {
                        let told = file.ask(&format!("{one}.{at}"), Ask::Set("x".into()));
                        assert!(told == Told::Done, "{told:?}");
                    }
                });
            }
        });
        for one in 0..4 {
            for at in 0..10 {
                assert!(here.get(&format!("{one}.{at}")) == text("x"));
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn others_cannot_read_the_file() {
        use std::os::unix::fs::PermissionsExt;
        let here = Here::new("others");
        assert!(here.set("a", "b") == Told::Done);
        let about = fs::metadata(here.0.join("secrets")).expect("a file");
        assert_eq!(about.permissions().mode() & 0o777, 0o600);
    }
}
