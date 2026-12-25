//! Writes the project for iOS into a folder in which people keep things too: archives, finished apps, settings of Xcode.

use crate::hash::sha256;
use crate::tree::{Node, Tree};
use crate::{Error, out};
use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::path::{Component, Path};

/// The list of the files that were made, each with its hash. It is one of them.
const LIST: &str = ".mosaic-bundle";

type Hashes = BTreeSet<(String, String)>;

fn hash(data: &[u8]) -> String {
    sha256(data).iter().map(|b| format!("{b:02x}")).collect()
}

fn text(hashes: &Hashes) -> Vec<u8> {
    let lines = hashes
        .iter()
        .map(|(path, hash)| format!("{hash}  {path}\n"));
    lines.collect::<String>().into_bytes()
}

/// Nothing outside of the folder, whatever somebody has written into the list.
fn read(text: &str) -> Hashes {
    let entry = |line: &str| {
        let (hash, path) = line.split_once("  ")?;
        let mut parts = Path::new(path).components();
        let is_inside = parts.all(|p| matches!(p, Component::Normal(_)));
        is_inside.then(|| (path.to_owned(), hash.to_owned()))
    };
    text.lines().filter_map(entry).collect()
}

fn refuse(path: &Path, why: &str) -> Error {
    Error::file(path, std::io::Error::new(ErrorKind::AlreadyExists, why))
}

/// Replaces what an earlier run has made and leaves everything else. The list goes into the tree too.
pub(super) fn write(to: &Path, tree: &mut Tree) -> Result<(), Error> {
    let files = |tree: &Tree| -> Hashes {
        let hashes = tree.0.iter().filter_map(|(path, node)| match node {
            Node::File { data, .. } => Some((path.clone(), hash(data))),
            Node::Link(_) => None,
        });
        hashes.collect()
    };
    let new = files(tree);
    tree.file(LIST, text(&new));
    if !to.exists() && !to.is_symlink() {
        let nothing = |path: &Path| match path.exists() {
            true => Err(refuse(path, "was just made by somebody else")),
            false => Ok(()),
        };
        return out::folder(to, tree, nothing);
    }

    let list = to.join(LIST);
    let old = match std::fs::read(&list) {
        Ok(data) => read(&String::from_utf8_lossy(&data)),
        Err(_) => {
            let why = "is there already, and Mosaic hasn't made it, so it is not touched. Delete it, or choose another folder for the result";
            return Err(refuse(to, why));
        }
    };
    let both: Hashes = old.union(&new).cloned().collect();
    let paths =
        |hashes: &Hashes| -> BTreeSet<String> { hashes.iter().map(|h| h.0.clone()).collect() };
    // On some disks, two names that differ in upper and lower case are one file.
    let known: Hashes = both
        .iter()
        .map(|(p, h)| (p.to_lowercase(), h.clone()))
        .collect();
    for path in paths(&both) {
        let place = to.join(&path);
        let found = match std::fs::read(&place) {
            Ok(data) => hash(&data),
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(_) if place.is_dir() => continue,
            Err(e) => return Err(Error::file(&place, e)),
        };
        if !known.contains(&(path.to_lowercase(), found)) {
            let why = "was changed, and it would be lost. Delete it to get a new one. A team for signing can stand in the command instead: \
                       `xcodebuild … DEVELOPMENT_TEAM=…`";
            return Err(refuse(&place, why));
        }
    }

    // When this is stopped in the middle, the next run still knows all files as its own.
    out::file(&list, &text(&both), false)?;
    // First, because one of them can be the same file as a new one.
    for path in paths(&old).difference(&paths(&new)) {
        let place = to.join(path);
        match std::fs::remove_file(&place) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(Error::file(&place, e)),
            _ => {}
        }
        // Folders in which nothing is left.
        for folder in place.ancestors().skip(1).take_while(|f| *f != to) {
            if std::fs::remove_dir(folder).is_err() {
                break;
            }
        }
    }
    for (path, node) in &tree.0 {
        let Node::File { data, is_program } = node else {
            continue;
        };
        let place = to.join(path);
        if path == LIST {
            continue;
        }
        if let Some(folder) = place.parent() {
            std::fs::create_dir_all(folder).map_err(|e| Error::file(folder, e))?;
        }
        out::file(&place, data, *is_program)?;
    }
    out::file(&list, &text(&new), false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tool::Folder;

    const PROJECT: &str = "A.xcodeproj/project.pbxproj";

    fn tree(files: &[(&str, &str)]) -> Tree {
        let mut tree = Tree::default();
        for (path, data) in files {
            tree.file(*path, *data);
        }
        tree
    }

    #[test]
    fn what_others_have_put_there_stays() {
        let outer = Folder::new().unwrap();
        let to = outer.path().join("A-ios");
        let has = |path: &str| std::fs::read_to_string(to.join(path)).ok();
        let make = |files: &[(&str, &str)]| write(&to, &mut tree(files));
        let own = |path: &str, data: &str| {
            let path = to.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, data).unwrap();
        };

        // A folder that has nothing to do with this.
        own("Info.plist", "mine");
        own("Sources/main.swift", "mine");
        let why = make(&[(PROJECT, "1")]).unwrap_err().to_string();
        assert!(why.contains("Delete it"), "{why}");
        assert_eq!(has("Info.plist").as_deref(), Some("mine"));
        std::fs::remove_dir_all(&to).unwrap();

        make(&[(PROJECT, "1"), ("Files/Old/a", "1"), ("Files/B", "1")]).unwrap();
        own("App.xcarchive/dSYMs/a", "mine");
        own("A.ipa", "mine");
        own("A.xcodeproj/xcuserdata/a", "mine");
        let second = [(PROJECT, "2"), ("Files/Old", "2"), ("Files/b", "2")];
        make(&second).unwrap();
        for path in ["App.xcarchive/dSYMs/a", "A.ipa", "A.xcodeproj/xcuserdata/a"] {
            assert_eq!(has(path).as_deref(), Some("mine"), "{path}");
        }
        for (path, data) in second {
            assert_eq!(has(path).as_deref(), Some(data), "{path}");
        }
        let list = has(LIST).unwrap();
        assert_eq!(list.lines().count(), 3);
        make(&second).unwrap();
        assert_eq!(has(LIST).unwrap(), list);

        // Nothing changes when something would be lost.
        own(PROJECT, "with a team");
        own("Files/c", "mine");
        let third = |project| [(project, "3"), ("Files/b", "3")];
        let why = make(&third(PROJECT)).unwrap_err().to_string();
        assert!(
            why.contains("project.pbxproj") && why.contains("DEVELOPMENT_TEAM"),
            "{why}"
        );
        std::fs::remove_file(to.join(PROJECT)).unwrap();
        let why = make(&third("Files/c")).unwrap_err().to_string();
        assert!(why.contains("Files/c"), "{why}");
        assert_eq!(has("Files/b").as_deref(), Some("2"));
        assert_eq!(has("Files/c").as_deref(), Some("mine"));
        make(&third(PROJECT)).unwrap();
        assert_eq!(
            (has("Files/b").as_deref(), has("Files/Old")),
            (Some("3"), None)
        );
    }

    #[test]
    fn the_list_cannot_lead_out_of_the_folder() {
        let outer = Folder::new().unwrap();
        let (to, other) = (outer.path().join("A-ios"), outer.path().join("other"));
        std::fs::write(&other, "1").unwrap();
        write(&to, &mut tree(&[("a", "1")])).unwrap();
        let line = |path: &str| format!("{}  {path}\n", hash(b"1"));
        let list = line("a") + &line("../other") + &line(other.to_str().unwrap());
        std::fs::write(to.join(LIST), list).unwrap();
        write(&to, &mut tree(&[("b", "1")])).unwrap();
        assert!(other.exists() && !to.join("a").exists() && to.join("b").exists());
    }
}
