//! Folders of texts, in real folders.

use super::*;

const MAIN: &str = "import markdown\nstruct Post { order: int = 0 }\nexport const posts = markdown.files<Post>(\"posts\")\n";

/// The files that the program has read out of a folder, in their order.
#[track_caller]
fn read(checked: &Checked) -> Vec<&'static str> {
    assert_eq!(problems(checked), Vec::<String>::new());
    let mut globals = checked.program.globals.iter();
    let posts = globals.find(|global| global.name.as_str().ends_with("posts"));
    let ExprKind::Call(_, _, args) = &posts.expect("it is there").value.expr.kind else {
        panic!("no function gets the texts");
    };
    let ExprKind::List(texts) = &args[0].kind else {
        panic!("the texts aren't known");
    };
    let files = texts.iter().map(|text| match &text.kind {
        ExprKind::Struct(parts) => match &parts[0].kind {
            ExprKind::Const(Const::Str(file)) => file.as_str(),
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    });
    files.collect()
}

#[test]
fn a_new_text_is_noticed() {
    let package = Package::new("texts", MAIN);
    package.write("posts/b.md", "---\norder: 1\n---\n![A pot](pot.jpg)\n");
    package.write("posts/a.md", "");
    package.write("posts/2026/c.MD", "");
    // Neither is a text.
    package.write("posts/notes.txt", "");
    package.write("posts/.md", "");
    let changed = |checked: &Checked| checked.seen.iter().any(crate::Seen::has_changed);

    // A picture that is missing matters when it comes.
    let checked = package.check();
    assert_eq!(
        problems(&checked),
        ["asset.missing: the package has no file `posts/pot.jpg`"]
    );
    assert!(checked.diagnostics.iter().all(|d| !d.is_error()));
    assert!(!changed(&checked));
    package.write("posts/pot.jpg", "a pot");
    assert!(changed(&checked));

    let checked = package.check();
    assert_eq!(read(&checked), ["posts/2026/c.MD", "posts/a.md", "posts/b.md"]);
    let shipped: Vec<_> = checked.assets.iter().map(|a| a.path.as_str()).collect();
    assert_eq!(shipped, ["posts/pot.jpg"]);
    package.write("posts/2026/d.md", "");
    assert!(changed(&checked));
    let checked = package.check();
    assert_eq!(read(&checked).len(), 4);
    package.write("posts/a.md", "---\norder: first\n---\n");
    assert!(changed(&checked));
    assert_eq!(
        problems(&package.check()),
        ["asset.content: this is a text, and `order` is an `int`"]
    );
}

/// The folder of the package itself.
#[test]
fn all_texts_of_a_package() {
    let package = Package::new("texts-all", &MAIN.replace("(\"posts\")", "(\"\")"));
    package.write("README.md", "");
    package.write("docs/start.md", "");
    assert_eq!(read(&package.check()), ["README.md", "docs/start.md"]);
}

#[test]
fn files_that_are_no_text() {
    let package = Package::new("texts-binary", MAIN);
    package.write("posts/a.md", [0xff, 0xfe, 0x00]);
    package.write("posts/b.md", "a".repeat(1_100_000));
    let found = problems(&package.check());
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found.iter().all(|p| p.starts_with("asset.unreadable: ")),
        "{found:?}"
    );
}
