//! Declarations that somebody wrote by hand, as the ones that this crate should come near to.

mod common;

#[test]
fn accepted() {
    let mut count = 0;
    for file in std::fs::read_dir(common::path("by_hand")).unwrap() {
        let path = file.unwrap().path();
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&path)
            .unwrap()
            .replace("\r\n", "\n");
        common::accepted(&name, &text);
        assert_eq!(
            mosaic_syntax::format(&text).unwrap(),
            text,
            "{name}: the formatter changes it"
        );
        count += 1;
    }
    assert!(count >= 5, "only {count} files");
}
