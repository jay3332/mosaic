//! What isn't asked, and how it is counted. The tests of the program `mosaic` have the rest.

use super::*;

#[test]
fn what_nothing_uses_is_said() {
    let mut workspace = Workspace::in_memory("app");
    let code = "component Shown<T: Equatable> {\n  property value: T\n  Box(size: 10px)\n  spec { assert forall v in self.children { v.width == 10px } }\n}\n";
    workspace.set_modules(&[("a.mos", code)]);
    assert!(!workspace.diagnostics().any(Diagnostic::is_error));
    let proven = prove(&workspace, None).unwrap();
    assert_eq!(proven.parts[0].counts.unused, 1);
    assert_eq!(proven.exit(), Exit::Fine);
}

#[test]
fn counts_in_words() {
    let counts = Counts {
        proved: 2,
        unknown: 1,
        ..Counts::default()
    };
    assert_eq!(counts.text(), "2 proved, 1 unknown");
    assert!(!counts.is_right());
    assert!(Counts::default().is_right());
}
