//! Texts by key that stay when the program has ended.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

use mosaic_base::json::Json;
use mosaic_interp::platform::StorageProblem;

/// The texts of a program, in one file that people can read.
#[derive(Debug, Default)]
pub(super) struct Storage {
    all: BTreeMap<String, String>,
    /// Nothing if they are only kept while the program runs.
    path: Option<PathBuf>,
    /// Why the last change isn't in the file.
    pub problem: Option<StorageProblem>,
}

impl Storage {
    /// Reads what is there.
    ///
    /// # Errors
    /// When there is something that can't be read. It isn't written over then.
    pub fn load(path: PathBuf) -> Result<Self, String> {
        let wrong = |why: String| format!("{} can't be read: {why}", path.display());
        let all = match fs::read_to_string(&path) {
            Ok(text) => match Json::parse(&text) {
                Ok(Json::Obj(entries)) => entries
                    .into_iter()
                    .filter_map(|(key, value)| Some((key, value.as_str()?.to_owned())))
                    .collect(),
                Ok(_) => return Err(wrong("it has something else".to_owned())),
                Err(why) => return Err(wrong(why)),
            },
            Err(why) if why.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(why) => return Err(wrong(why.to_string())),
        };
        Ok(Self {
            all,
            path: Some(path),
            problem: None,
        })
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.all.get(key).map(String::as_str)
    }

    /// Changes one, or removes it.
    ///
    /// # Errors
    /// When it can't be written. It counts until the program ends then, or not at all if there is no room.
    pub fn set(&mut self, key: &str, value: Option<&str>) -> Result<(), String> {
        // Something that is there already can still show that writing works again.
        if self.problem.is_none() && self.get(key) == value {
            return Ok(());
        }
        let put = |all: &mut BTreeMap<String, String>, value: Option<String>| match value {
            Some(value) => all.insert(key.to_owned(), value),
            None => all.remove(key),
        };
        let before = put(&mut self.all, value.map(str::to_owned));
        let Some(path) = &self.path else {
            self.problem = Some(StorageProblem::Refused);
            return Ok(());
        };
        let entries = self.all.iter();
        let entries = entries.map(|(key, value)| (key.clone(), Json::from(value.as_str())));
        let text = Json::Obj(entries.collect()).pretty();
        let written = write(path, text.as_bytes());
        self.problem = written.as_ref().err().map(StorageProblem::of);
        if self.problem == Some(StorageProblem::Full) {
            put(&mut self.all, before);
        }
        written.map_err(|why| format!("{} can't be written: {why}", path.display()))
    }
}

/// Makes a folder of the program with all around it that isn't there yet. Other users of the computer can't look into new ones.
pub(super) fn make_folder(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.recursive(true).create(path)
}

/// Writes a file in one step: whoever reads it finds the old content or the new one.
pub(super) fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(folder) = path.parent() {
        make_folder(folder)?;
    }
    // A link stays one, and so do the permissions of the file that it leads to.
    let path = &fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(format!(".{}.new", std::process::id()));
    let new = path.with_file_name(name);
    let write = || {
        fs::write(&new, bytes)?;
        if let Ok(old) = fs::metadata(path) {
            // Where that isn't allowed, a file with the usual ones is better than none.
            let _ = fs::set_permissions(&new, old.permissions());
        }
        fs::rename(&new, path)
    };
    write().inspect_err(|_| {
        let _ = fs::remove_file(&new);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::TestFolder;

    #[test]
    fn texts_are_there_the_next_time() {
        let folder = TestFolder::new(&[]);
        let path = folder.join("deep/storage.json");
        let mut storage = Storage::load(path.clone()).unwrap();
        assert_eq!(storage.get("a"), None);
        for (key, value) in [
            ("a", Some("1")),
            ("ключ", Some("\"\\\n🦀")),
            ("b", Some("")),
        ] {
            storage.set(key, value).unwrap();
        }
        storage.set("a", None).unwrap();
        let again = Storage::load(path.clone()).unwrap();
        assert_eq!(again.all, storage.all);
        assert_eq!(
            (again.get("ключ"), again.get("b")),
            (Some("\"\\\n🦀"), Some(""))
        );
        // Something else is never written over.
        fs::write(&path, "not ours").unwrap();
        assert!(Storage::load(path.clone()).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "not ours");
    }
}
