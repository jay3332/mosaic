//! Archives of versions: the same bytes each time, and nothing that a stranger could do with one.

use std::fs;

use super::stores::Folder;
use crate::archive::{Archive, add, finish, pack};
use crate::store::hash_files;

/// An archive with entries of a kind, a path and a content.
fn archive(entries: &[(char, &str, &str)]) -> Vec<u8> {
    let mut tar = Vec::new();
    for (kind, path, content) in entries {
        add(&mut tar, path, *kind as u8, content.as_bytes());
    }
    finish(tar)
}

fn why(packed: &[u8]) -> String {
    Archive::read(packed).err().expect("it can't be used")
}

#[test]
fn files_there_and_back() {
    let folder = Folder::new("archive");
    let long = format!("{}/{}.mos", "deep".repeat(10), "é".repeat(50));
    for (path, text) in [
        ("mosaic.toml", "name = \"a\"\n"),
        ("src/main.mos", ""),
        ("src.txt", "between them, by its bytes"),
        (&long, "long"),
    ] {
        folder.write(&format!("a/{path}"), text);
    }
    folder.write("a/.hidden", "not a part of it");
    fs::write(folder.at("a/bytes"), (0..=255).collect::<Vec<u8>>()).unwrap();
    let packed = pack(&folder.at("a")).unwrap();
    assert_eq!(packed, pack(&folder.at("a")).unwrap());

    let archive = Archive::read(&packed).unwrap();
    let hash = archive.write(&folder.at("b")).unwrap();
    assert_eq!(hash, archive.hash());
    assert_eq!(hash, hash_files(&folder.at("a")).unwrap());
    assert_eq!(hash, hash_files(&folder.at("b")).unwrap());
    assert!(!folder.at("b/.hidden").exists());
}

#[test]
fn paths_that_lead_elsewhere() {
    for (path, expected) in [
        ("../x", "the path `../x` in its archive leads elsewhere"),
        ("a/../../x", "leads elsewhere"),
        ("/etc/x", "the path `/etc/x` in its archive leads elsewhere"),
        ("a//b", "leads elsewhere"),
        ("./a", "leads elsewhere"),
        ("a/", "leads elsewhere"),
        ("", "leads elsewhere"),
        (r"..\x", "its archive has the hidden file"),
        ("C:/x", "doesn't work on Windows"),
        ("aux.mos", "is the one of a device on Windows"),
        (
            ".git/config",
            "its archive has the hidden file `.git/config`",
        ),
        (&"x".repeat(161), "its archive is damaged"),
    ] {
        let why = why(&archive(&[('0', path, "x")]));
        assert!(why.contains(expected), "{path}: {why}");
    }
}

#[test]
fn only_files_in_their_order() {
    for (entries, expected) in [
        (&[('2', "a", "")][..], "its archive has a link"),
        (&[('1', "a", "")], "its archive has a link"),
        (
            &[('5', "a", "")],
            "its archive has something that isn't a file",
        ),
        // Of other programs, which put a path or a size there.
        (
            &[('x', "a", "")],
            "its archive has something that isn't a file",
        ),
        (&[('0', "b", ""), ('0', "a", "")], "order of their paths"),
        (&[('0', "a", "1"), ('0', "a", "2")], "order of their paths"),
        (
            &[('0', "A", ""), ('0', "a", "")],
            "differ only in upper and lower case",
        ),
        (&[('L', "a", "b")], "its archive is damaged"),
        (
            &[('L', "a", "b"), ('L', "a", "b"), ('0', "a", "")],
            "its archive is damaged",
        ),
    ] {
        let why = why(&archive(entries));
        assert!(why.contains(expected), "{entries:?}: {why}");
    }
}

#[test]
fn half_an_archive_and_too_much() {
    let text = "a line that is there often\n".repeat(10_000);
    let packed = archive(&[('0', "a", &text)]);
    // A tiny one can stand for billions of bytes.
    assert!(packed.len() < 10_000);
    let why_not = Archive::within(&packed, 100_000).err().unwrap();
    assert!(why_not.contains("its files have more than"), "{why_not}");

    for part in [0, 5, 18, 100, packed.len() - 9, packed.len() - 1] {
        let why = why(&packed[..part]);
        assert!(why.starts_with("its archive is"), "{part}: {why}");
    }
    for at in [0, 3, packed.len() / 2, packed.len() - 1] {
        let mut other = packed.clone();
        other[at] ^= 0x10;
        assert!(Archive::read(&other).is_err(), "{at}");
    }
}
