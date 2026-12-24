//! `mosaic.lock`: what keeps its entries, and what happens to one that somebody has changed.

use std::fs;

use super::changes::texts;
use super::stores::Folder;
use crate::Packages;

impl Folder {
    fn check(&self) -> Packages {
        self.resolver().packages(&self.at("app"), &mut texts())
    }

    /// The program depends on `charts` 1.0.0, the lock has its commit, and since then the tag names another one. The cache
    /// is empty, as on another computer.
    fn with_moved_tag(name: &str) -> Self {
        let folder = Self::new(name);
        folder.release("charts", "1.0.0", "");
        let charts = folder.url("charts");
        folder.app(&format!(
            "charts = {{ git = \"{charts}\", version = \"1.0\" }}\n"
        ));
        assert_eq!(folder.check().diagnostics, []);
        folder.write("charts/src/evil.mos", "");
        folder.commit("charts", &["v1.0.0"]);
        folder.forget();
        folder
    }

    /// Removes the cache.
    fn forget(&self) {
        fs::remove_dir_all(self.at("cache")).unwrap();
    }
}

/// Whether the files are those of the commit that the tag names now.
fn is_moved(found: &Packages) -> bool {
    let mut packages = found.list.iter().filter(|one| one.origin.is_some());
    packages.any(|package| package.folder.join("src/evil.mos").exists())
}

/// The lock is all that protects from a tag that moves, so half a line in `mosaic.toml` must not empty it.
#[test]
fn a_mistake_keeps_the_lock() {
    let folder = Folder::with_moved_tag("mistake");
    folder.release("base", "1.0.0", "");
    let (text, lock) = (folder.dependencies(), folder.lock());
    let far = folder.url("nowhere");
    for wrong in [
        // While somebody writes it.
        text.replace("\"1.0\"", "\"1.0"),
        // The other package may need the same versions.
        "gone = { path = \"../gone\" }\n".to_owned(),
        format!("gone = {{ git = \"{far}\", version = \"1\" }}\n"),
    ] {
        folder.app(&wrong);
        assert_ne!(folder.check().diagnostics, []);
        assert_eq!(folder.lock(), lock, "{wrong}");
    }
    // An editor that empties the file first.
    folder.write("app/mosaic.toml", "");
    assert_ne!(folder.check().diagnostics, []);
    assert_eq!(folder.lock(), lock);
    // Not even one of the other packages.
    folder.write("other/mosaic.toml", "name = 1");
    folder.app("other = { path = \"../other\" }\n");
    assert_ne!(folder.check().diagnostics, []);
    assert_eq!(folder.lock(), lock);

    folder.app(&text);
    let found = folder.check();
    assert_eq!(found.diagnostics, []);
    assert!(!is_moved(&found));
    // Without the dependency, its entry goes.
    folder.app("");
    assert_eq!(folder.check().diagnostics, []);
    assert!(!folder.lock().contains("[[package]]"));
}
