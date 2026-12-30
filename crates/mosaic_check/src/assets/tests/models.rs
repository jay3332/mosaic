//! `asset("chair.glb")`

use mosaic_ir::{Const, Expr, ExprKind};

use super::{Package, problems};
use crate::Checked;

const CHAIR: &[u8] = include_bytes!("../../../../mosaic_3d/tests/chair.glb");

/// All texts and numbers in a constant, in their order.
fn values(checked: &Checked, name: &str) -> String {
    fn walk(expr: &Expr, out: &mut Vec<String>) {
        match &expr.kind {
            ExprKind::Const(Const::Str(text)) => out.push(text.to_string()),
            ExprKind::Const(Const::Int(number)) => out.push(number.to_string()),
            ExprKind::Const(Const::Float(number)) => out.push(number.to_string()),
            ExprKind::Struct(parts) | ExprKind::List(parts) | ExprKind::Call(_, _, parts) => {
                parts.iter().for_each(|part| walk(part, out));
            }
            ExprKind::Map(pairs) => pairs.iter().for_each(|(key, value)| {
                walk(key, out);
                walk(value, out);
            }),
            other => panic!("{other:?}"),
        }
    }
    assert_eq!(problems(checked), Vec::<String>::new());
    let mut globals = checked.program.globals.iter();
    let global = globals.find(|global| global.name.as_str().rsplit('.').next() == Some(name));
    let mut out = Vec::new();
    walk(&global.expect("it is there").value.expr, &mut out);
    out.join(" ")
}

#[test]
fn a_model_has_what_is_in_its_file() {
    let main = r#"export const chair = asset("models/chair.glb")"#;
    let package = Package::new("model", main);
    package.write("models/chair.glb", CHAIR);
    let checked = package.check();
    // Its movements in ms, materials, parts, triangles, the corners of its box, and the file.
    assert_eq!(
        values(&checked, "chair"),
        "Lean 1000 Hop 2000 Slide 1000 Fabric Wood Chair Seat Leg Back 36 -0.5 0 -0.5 0.5 2 0.5 models/chair.glb"
    );
    let assets: Vec<_> = checked.assets.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(assets, ["models/chair.glb"]);
}

#[test]
fn a_model_that_was_changed_is_read_again() {
    let main = "export const chair = asset(\"chair.glb\")\n";
    let package = Package::new("model-again", main);
    package.write("chair.glb", CHAIR);
    assert!(values(&package.check(), "chair").starts_with("Lean"));
    package.write("chair.glb", &CHAIR[..CHAIR.len() - 40]);
    let found = problems(&package.check());
    assert!(
        found.len() == 1 && found[0].starts_with("asset.model: `chair.glb` is damaged: "),
        "{found:?}"
    );
}

#[test]
fn models_can_be_chosen_by_name() {
    let package = Package::new(
        "model-names",
        r#"
import std.scene3d.{ModelData}
const names = ["chair", "stool"]
const all: List<ModelData> = names.map(name => asset("models/$name.glb"))
export func count() -> int = all.count
"#,
    );
    package.write("models/chair.glb", CHAIR);
    assert_eq!(
        problems(&package.check()),
        ["asset.missing: the package has no file `models/stool.glb`"]
    );
    package.write("models/stool.glb", CHAIR);
    let checked = package.check();
    assert_eq!(problems(&checked), Vec::<String>::new());
    assert_eq!(checked.assets.len(), 2);
}

#[test]
fn what_is_no_model() {
    let said = |main: &str| {
        let package = Package::new("no-model", main);
        package.write("chair.glb", CHAIR);
        package.write("chair.obj", "v 0 0 0");
        package.write("text.glb", "a text");
        problems(&package.check())
    };
    assert_eq!(
        said("export const chair = asset(\"chair.obj\")\n"),
        ["asset.kind: no kind of asset has the ending `.obj`"]
    );
    let text = said("export const chair = asset(\"text.glb\").triangles\n");
    assert!(text[0].starts_with("asset.model: `text.glb` "), "{text:?}");
    // A model is no picture, and a picture is no model.
    let picture = said("export const chair: image = asset(\"chair.glb\")\n");
    assert!(picture[0].starts_with("type."), "{picture:?}");
}

/// Names are compared with the file, wherever they are written.
#[test]
fn names_that_a_model_does_not_have() {
    let main = r#"
import std.scene3d.{Group, Material, Model, ModelData, ModelPart, Scene3D}
const chair: ModelData = asset("chair.glb")
const poses = ["Lean": 0.5, "Fall": 1.0]
component Shop {
  property walks: bool
  property name: string
  property other: ModelData
  Scene3D("Chairs") {
    Model(chair, clip: if walks { "Slied" } else { none }, colors: ["Fabric": #ff0000, "Gold": #ffff00]) {
      Group { ModelPart("Seat") { ModelPart("Bak") } }
    }
    Model(asset("chair.glb"), clip: name, poses: poses, materials: ["Wood": Material.glass()])
    Model(other, clip: "Walk") { ModelPart("Wheel") }
  }
}
"#;
    let package = Package::new("model-names-wrong", main);
    package.write("chair.glb", CHAIR);
    let checked = package.check();
    assert_eq!(
        problems(&checked),
        [
            "space.name: `chair.glb` has no clip `Slied`",
            "space.name: `chair.glb` has no material `Gold`",
            "space.name: `chair.glb` has no part `Bak`",
            "space.name: `chair.glb` has no clip `Fall`",
        ]
    );
    let fixes = checked.diagnostics.iter().flat_map(|d| &d.fixes);
    let titles: Vec<_> = fixes.map(|fix| fix.title.as_str()).collect();
    assert_eq!(titles, ["write `Slide`", "write `Back`"]);
}
