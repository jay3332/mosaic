//! What is said about a file stays small, whatever is in it: a page in a browser and an editor have to show it.

mod common;

use common::{check_invariants, parse_text};

/// What the lexer found in a tag is gone once the tag is read as one.
#[test]
fn escapes_in_a_tag_in_parameters() {
    for text in [
        "component A({ a }: P, a: int = <B c=\"\\q\\q\\q\"/>) {}",
        "component A(a: int = <B c=\"\\q\\q\\q\"/>) {}",
        "struct A(a: int = <B c=\"\\q\\q\\q\"/>)",
    ] {
        check_invariants(text, &parse_text(text)).unwrap();
    }
}
