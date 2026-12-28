use super::*;
use crate::answer::Exit;
use crate::testing::TestFolder;

fn words(folder: &TestFolder, line: &str) -> Vec<String> {
    let line = line.split_whitespace();
    // Paths begin with `@`, because the tests share the current folder.
    line.map(|word| match word.strip_prefix('@') {
        Some(path) => folder.path().join(path).display().to_string(),
        None => word.to_owned(),
    })
    .collect()
}

#[test]
fn ways_from_a_folder() {
    for (file, folder, wanted) in [
        ("/a/b/tiny.h", "/a/b", "tiny.h"),
        ("/a/b/native/tiny.h", "/a/b", "native/tiny.h"),
        ("/a/vendor/tiny.h", "/a/src", "../vendor/tiny.h"),
        ("/a/./b/../tiny.h", "/a/src/../src", "../tiny.h"),
        ("/../tiny.h", "/", "tiny.h"),
    ] {
        let way = relative(Path::new(file), Path::new(folder));
        assert_eq!(way.as_deref(), Some(wanted), "{file} from {folder}");
    }
}

#[test]
fn what_makes_no_sense() {
    let folder = TestFolder::new(&[("a.mos/x", "")]);
    for (line, wanted) in [
        ("", "which library?"),
        ("zlib.h --out zlib.rs", "`zlib.rs` isn't a file for Mosaic"),
        (
            "zlib.h --docs much",
            "`--docs` is `none`, `short` or `full`, not `much`",
        ),
    ] {
        let failure = bind(words(&folder, line)).unwrap_err();
        assert_eq!((&*failure.message, failure.exit), (wanted, Exit::Usage));
    }
    let failure = bind(words(&folder, "zlib.h --out @a.mos")).unwrap_err();
    assert!(failure.message.ends_with("` is a folder"), "{failure:?}");
}

#[test]
fn the_import_that_they_need() {
    let of =
        |ty: &str| format!("//! Few.\n\nexport extern c \"a.h\" {{\n  func read(it: {ty})\n}}\n");
    assert_eq!(with_imports(of("string")), of("string"));
    let wanted = of("Bytes").replacen("\n\n", "\n\nimport std.binary.{Bytes}\n\n", 1);
    assert_eq!(with_imports(of("Bytes")), wanted);
}

#[test]
fn files_that_are_there_stay() {
    let folder = TestFolder::new(&[("a.mos", "// mine\n")]);
    let place = folder.path().join("a.mos");
    write(&place, "// mine\n").unwrap();
    let failure = write(&place, "// new\n").unwrap_err();
    assert_eq!(failure.exit, Exit::Usage);
    assert_eq!(fs::read_to_string(&place).unwrap(), "// mine\n");
    let new = folder.path().join("in/a/folder.mos");
    write(&new, "// new\n").unwrap();
    assert_eq!(fs::read_to_string(&new).unwrap(), "// new\n");
}
