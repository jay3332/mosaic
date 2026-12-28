//! `mosaic prove`.

use mosaic_base::json::Json;

use crate::common::Folder;

const TAG: &str = "\
component Tag {
  property label: string

  Row(gap: 8px, pad_x: 12px) {
    Box(size: 10px)
    Text(label, fill: true, overflow: .ellipsis)
  }

  spec {
    given self.width in 100px..400px
    assert forall a, b in self.children where b.index == a.index + 1 { a.right + 8px <= b.left }
    assert forall t in self.texts { t.width >= t.natural_width }
  }
}

component Dot {
  Box(size: 10px)
  spec { assert forall v in self.children { v.width == 10px } }
}
";

#[test]
fn each_statement_has_an_answer() {
    let folder = Folder::package(TAG);
    let text = folder.run(&["prove"]).ended(1);
    for part in [
        "error[spec.refuted]: ",
        "--> src/main.mos:12:",
        "\nTag: 1 proved, 1 refuted\nDot: 1 proved\n2 proved, 1 refuted in small, 1 file, ",
    ] {
        assert!(text.contains(part), "{part:?} is missing in\n{text}");
    }
    let json = folder.run(&["prove", "--json"]).json(1);
    let number = |name: &str| json.at(name).and_then(Json::as_i64);
    assert_eq!((number("proved"), number("refuted")), (Some(2), Some(1)));
    let count = |name: &str| json.at(name).and_then(Json::as_arr).map(<[_]>::len);
    assert_eq!((count("parts"), count("diagnostics")), (Some(2), Some(1)));
}

#[test]
fn what_is_right_has_a_line() {
    let folder = Folder::package("export const a = 1\n");
    folder.write("src/dot.mos", &TAG[TAG.find("component Dot").unwrap()..]);
    for place in ["src/dot.mos", "src", "."] {
        let text = folder.run(&["prove", place]).ended(0);
        assert!(
            text.starts_with("Dot: 1 proved\n1 proved in small, "),
            "{text}"
        );
    }
    let text = folder.run(&["prove", "src/main.mos"]).ended(0);
    assert!(
        text.starts_with("no statements in small, 1 file, "),
        "{text}"
    );
    folder.write("src/main.mos", "export const a = b\n");
    assert_eq!(
        folder.run(&["prove"]).ended(1),
        folder.run(&["check"]).ended(1)
    );
}

#[test]
fn kernels_too() {
    let kernel = |portable: &str| {
        format!(
            "kernel twice(a: uint8) -> int {{\n  reference = int(a) * 2\n  impl portable = {portable}\n  verify exhaustive\n}}\n"
        )
    };
    let folder = Folder::package(&kernel("int(a) << 1"));
    let text = folder.run(&["prove"]).ended(0);
    assert!(text.starts_with("twice: 1 proved\n"), "{text}");
    folder.write("src/main.mos", kernel("int(a) << 2"));
    let text = folder.run(&["prove"]).ended(1);
    assert!(text.contains("error[kernel.refuted]"), "{text}");
}
