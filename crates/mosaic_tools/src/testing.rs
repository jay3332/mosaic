//! Folders with files for tests.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use mosaic_package::canonical;

/// A folder that is there as long as this value.
pub struct TestFolder(PathBuf);

impl TestFolder {
    /// Makes a folder with these files.
    pub fn new(files: &[(&str, &str)]) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("mosaic tools é {} {number}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("a folder for temporary files");
        // As packages are found. The form that Windows gives is another one, which Git can't read.
        let folder = Self(canonical(&folder).expect("it was just made"));
        for (path, text) in files {
            folder.write(path, text);
        }
        folder
    }

    /// A small package with one module.
    pub fn package(main: &str) -> Self {
        let manifest = "name = \"small\"\nversion = \"1.0.0\"\n";
        Self::new(&[("mosaic.toml", manifest), ("src/main.mos", main)])
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn join(&self, path: &str) -> PathBuf {
        self.0.join(path)
    }

    pub fn write(&self, path: &str, text: impl AsRef<[u8]>) {
        let place = self.0.join(path);
        fs::create_dir_all(place.parent().expect("it is in the folder")).expect("a folder");
        fs::write(place, text).expect("a file");
    }

    pub fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).expect("a file")
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
