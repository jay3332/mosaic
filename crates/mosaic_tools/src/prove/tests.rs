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

/// The row of the guide's chapter about promises, whose note has lost its `overflow`.
const ROW: &str = "\
export component BookRow {
  property title: string
  property note: string
  event open()

  Row(pad: space.md, gap: space.md) {
    Text(title, fill: true, overflow: .ellipsis)
    Text(note, color: color.text_muted)
    Button(min_width: 64px, on click => open()) { \"Open\" }
  }

  spec {
    given self.width in 320px..7680px
    assert forall v in self.children { v.left >= self.left && v.right <= self.right }
    assert forall a, b in self.children where b.index == a.index + 1 { a.right + 12px <= b.left }
    assert forall t in self.texts { t.width >= t.natural_width || t.overflow is .ellipsis }
  }
}
";

#[test]
fn what_is_offered_is_proved() {
    let mut workspace = Workspace::in_memory("app");
    workspace.set_modules(&[("a.mos", ROW)]);
    let proven = prove(&workspace, None).unwrap();
    let counts = proven.sum();
    assert_eq!((counts.proved, counts.refuted), (1, 2));
    let fixes = &proven.problems[0].fixes;
    let titles: Vec<_> = fixes.iter().map(|fix| fix.title.as_str()).collect();
    assert_eq!(
        titles,
        [
            "cut `note` with `overflow: .ellipsis`",
            "let long words of `note` break with `min_width: 0px`"
        ]
    );
    let [edit] = &fixes[0].edits[..] else {
        panic!("{:?}", fixes[0].edits)
    };
    let mut changed = ROW.to_owned();
    changed.replace_range(edit.span.start as usize..edit.span.end as usize, &edit.text);
    let mut workspace = Workspace::in_memory("app");
    workspace.set_modules(&[("a.mos", &changed)]);
    let proven = prove(&workspace, None).unwrap();
    assert_eq!(proven.sum().proved, 3, "{changed}");
    assert_eq!(proven.exit(), Exit::Fine);
}

/// Things in space change nothing around their scene. What their components do by themselves isn't followed, and that is said.
#[test]
fn a_scene_has_a_box_and_a_name() {
    let code = "\
import scene3d.{Camera, Mesh, Scene3D}

export component Towers {
  property zoom: float
  state wide = false

  Row(pad: 8px) {
    Scene3D(\"Three towers\", camera: Camera(zoom: zoom, shows: 2)) {
      for i in 0..<3 { Mesh(.box(1, 2, 1), at: float3(i * 2, 0, 0)) }
    }
    Button(on click => wide = !wide) { \"Wide\" }
  }

  spec {
    given self.width in 320px..1200px
    assert fits(self)
    assert self.height == 256px
    assert self.children[0].width <= 320px
    assert self.descendants.count == 3
    assert no_dead_ends(self)
  }
}
";
    let mut workspace = Workspace::in_memory("app");
    workspace.set_modules(&[("a.mos", code)]);
    assert!(!workspace.diagnostics().any(Diagnostic::is_error));
    let proven = prove(&workspace, None).unwrap();
    let counts = proven.sum();
    assert_eq!((counts.proved, counts.refuted, counts.unknown), (4, 0, 1));
    let [open] = &proven.problems[..] else {
        panic!("{:?}", proven.problems)
    };
    let [label] = &open.labels[..] else {
        panic!("{open:?}")
    };
    assert_eq!(label.message, "the prover doesn't follow things in space");
    assert!(code[label.span.start as usize..].starts_with("Scene3D(\"Three towers\""));
}
