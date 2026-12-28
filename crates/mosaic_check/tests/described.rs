//! Every enum of the library says what it is for, and what each of its cases does.

use mosaic_check::Project;
use mosaic_syntax::Parsed;
use mosaic_syntax::ast::ItemKind;

/// Enums whose cases say all that the comment of the enum leaves open.
const PLAIN: [&str; 4] = ["Direction", "Ink", "Measure", "Weekday"];
/// The same for some cases of others.
const PLAIN_CASES: [(&str, &[&str]); 1] = [(
    "NamedKey",
    &[
        "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12",
    ],
)];

/// The exported enums of a file and their cases that have no comment, and how many enums there are.
fn undescribed(file: &Parsed) -> (Vec<String>, usize) {
    let (mut missing, mut count) = (Vec::new(), 0);
    for item in file.module.items.iter().filter(|item| item.exported) {
        let ItemKind::Enum(decl) = &item.kind else {
            continue;
        };
        count += 1;
        let name = decl.name.name.as_str();
        let docs = item.docs.as_deref().unwrap_or_default();
        // A word for those who work on the library.
        let said = docs
            .strip_suffix("(abi)")
            .or(docs.strip_suffix("abi"))
            .unwrap_or(docs);
        if said.trim().is_empty() {
            missing.push(name.to_owned());
        }
        let plain = PLAIN_CASES.iter().find(|(of, _)| *of == name);
        let is_plain = |case| PLAIN.contains(&name) || plain.is_some_and(|p| p.1.contains(&case));
        for case in &decl.cases {
            let (case, docs) = (case.name.name.as_str(), case.docs.as_deref());
            if docs.unwrap_or_default().trim().is_empty() && !is_plain(case) {
                missing.push(format!("{name}.{case}"));
            }
        }
    }
    (missing, count)
}

#[test]
fn enums_are_described() {
    let project = Project::new();
    let (mut missing, mut count) = (Vec::new(), 0);
    for file in project.files() {
        let (more, enums) = undescribed(project.parsed(file));
        missing.extend(more);
        count += enums;
    }
    assert!(count > 40, "only {count} enums");
    assert!(missing.is_empty(), "without a comment: {missing:?}");
}

#[test]
fn what_is_missing_is_found() {
    let source = "/// abi
export enum Align {
  /// At the start.
  case start
  case end
}
/// Which day it is. (abi)
export enum Weekday { case monday }
export enum NamedKey { case f1, case up }
enum Inside { case a }
";
    let file = mosaic_syntax::parse(mosaic_base::FileId(0), source);
    let (missing, count) = undescribed(&file);
    assert_eq!(missing, ["Align", "Align.end", "NamedKey", "NamedKey.up"]);
    assert_eq!(count, 3);
}
