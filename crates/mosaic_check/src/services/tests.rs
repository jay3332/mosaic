use mosaic_ir::{CompId, Component, ContextId, ServiceId};

use super::{Need, Needs, Start};
use crate::{Project, check};

const SERVICES: &str = "
service log { func write(line: string) { print(line) } }
service store { func save(text: string) }
service pay { func charge(cents: int) }
service FileStore for store { consume log; func save(text: string) { log.write(text) } }
service PaidStore for store { consume pay; func save(text: string) { pay.charge(text.count) } }
service DoubleStore for store { consume store; func save(text: string) { store.save(text + text) } }
service OldPay for pay { func charge(cents: int) { } }
context day: int
component Today { consume day; Text(\"$day\") }
component Week { property children: View; provide day = 1 { Column { children } } }
component Save { consume store; Box(on click => store.save(\"a\"), label: \"Save\") }
component Card { property children: View; Column { children } }
component Safe { property children: View; Column { provide store = FileStore() { Card { children } } } }
component Half { property children: View; property more: View; Column { provide store = FileStore() { children }; more } }
";

/// What is missing for `component Page`, as `service in component`. `provided` is what the app provides.
fn missing(page: &str, provided: &[&str]) -> Vec<String> {
    let project = Project::single("main.mos", format!("{SERVICES}\n{page}"));
    let checked = check(&project);
    let errors: Vec<_> = checked
        .diagnostics
        .iter()
        .map(|d| (d.code, &d.message))
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    let program = &checked.program;
    // The library has a component `Page` too.
    let is_own = |c: &Component| !project.is_std(c.span.file);
    let mut comps = program.comps.iter();
    let page = comps.position(|c| c.name == "Page" && is_own(c));
    let service = |name: &str| program.services.iter().position(|s| s.name == name);
    let context = |name: &str| program.contexts.iter().position(|c| c.name == name);
    let need = |name: &&str| match service(name) {
        Some(id) => Need::Service(ServiceId(id as u32)),
        None => Need::Context(ContextId(context(name).unwrap() as u32)),
    };
    let provided: Vec<Need> = provided.iter().map(need).collect();
    let required = context("day").map(|id| ContextId(id as u32));
    let start = Start {
        comp: CompId(page.unwrap() as u32),
        props: None,
        provided,
        own: None,
    };
    let mut found: Vec<String> = Needs::new(program, required.into_iter().collect())
        .missing(&start)
        .iter()
        .map(|m| {
            let name = match m.what {
                Need::Service(id) => program.services[id].name,
                Need::Context(id) => program.contexts[id].name,
            };
            format!("{name} in {}", program.comps[m.user].name)
        })
        .collect();
    found.sort();
    found
}

#[test]
fn a_service_with_a_default_is_there() {
    assert!(
        missing(
            "component Page { consume log; Box(on click => log.write(\"a\"), label: \"a\") }",
            &[]
        )
        .is_empty()
    );
}

#[test]
fn every_view_is_followed() {
    let needs = ["store in Save"];
    assert_eq!(missing("component Page { Save() }", &[]), needs);
    assert_eq!(
        missing(
            "component Page { Row { if 1 > 2 { Card { Save() } } } }\nimport std.ui.{Card}",
            &[]
        ),
        needs
    );
    assert_eq!(
        missing(
            "component Page { Row { for _ in 1..3 { let v: View = Save(); v } } }",
            &[]
        ),
        needs
    );
    assert_eq!(
        missing(
            "func view() -> View = Card(children: Save())\ncomponent Page { view() }\nimport std.ui.{Card}",
            &[]
        ),
        needs
    );
    assert!(missing("component Page { Save() }", &["store"]).is_empty());
}

#[test]
fn providing_helps_inside() {
    assert!(
        missing(
            "component Page { provide store = FileStore() { Card { Save() } } }\nimport std.ui.{Card}",
            &[]
        )
        .is_empty()
    );
    let next_to_it = "component Page { Column { provide store = FileStore() { \"a\" }; Save() } }";
    assert_eq!(missing(next_to_it, &[]), ["store in Save"]);
}

#[test]
fn slots_see_what_is_provided_around_them() {
    assert!(missing("component Page { Safe { Save() } }", &[]).is_empty());
    assert!(
        missing(
            "component Page { Safe { Card { Save() } } }\nimport std.ui.{Card}",
            &[]
        )
        .is_empty()
    );
    // One of the two slots isn't in the `provide`.
    assert_eq!(
        missing("component Page { Half(more: Save()) { \"a\" } }", &[]),
        ["store in Save"]
    );
}

#[test]
fn a_view_counts_where_it_is_shown() {
    let both = "component Both { property a: View; property b: View = a; Column { a; provide store = FileStore() { b } } }";
    for page in [
        "component Page { Half(more: \"a\") { Save() } }",
        "component Page { let row = Save(); Safe { row } }",
        "component Page { computed row = Save(); provide store = FileStore() { Column { row } } }",
        "component Page { let frame: (View) -> View = v => Safe { v }; Column { frame(Save()) } }",
        "func framed(v: View) -> View = Safe { v }\ncomponent Page { framed(Save()) }",
        &format!("{both}\ncomponent Page {{ Both(a: \"a\", b: Save()) }}"),
    ] {
        assert!(missing(page, &[]).is_empty(), "{page}");
    }
}

#[test]
fn a_view_is_followed_through_values() {
    let both = "component Both { property a: View; property b: View = a; Column { b; provide store = FileStore() { a } } }";
    let shown = "trait Shown { func shown() -> View }
extend int: Shown { func shown() -> View = Save() }
extend string: Shown { func shown() -> View = \"a\" }
component Show<T: Shown> { property x: T; Column { x.shown() } }";
    for page in [
        "component Page { let row = Save(); let same = row; Column { same } }",
        "component Slots { property first: View; Column { let shown = first; shown } }\ncomponent Page { Slots(Save()) }",
        "func framed(v: View) -> View = Card { v }\ncomponent Page { framed(Save()) }\nimport std.ui.{Card}",
        "func pick(a: bool) -> View { if a { Save() } else { \"b\" } }\ncomponent Page { Column { pick(1 > 2) } }",
        "component Page { let frame = (v: View) => Card { v }; Column { frame(Save()) } }\nimport std.ui.{Card}",
        "component Wrap { property frame: (View) -> View; Column { frame(Save()) } }\ncomponent Page { Wrap(frame: v => Card { v }) }\nimport std.ui.{Card}",
        "component Page { state row: () -> View = () => Save(); Column { row() } }",
        "component Page { state row: () -> View = () => \"a\"; Column { row(); Button(\"b\", on click => row = () => Save()) } }\nimport std.ui.{Button}",
        "component Page { state rows: List<() -> View> = []; Column { for (i, row) in rows.enumerated() key i { row() }; Button(\"b\", on click => rows.push(() => Save())) } }\nimport std.ui.{Button}",
        "component Page { Column { for (i, v) in [1, 2].map(_ => Save()).enumerated() key i { v } } }",
        "component Page { Column { for (i, tab) in [(\"a\", Save())].enumerated() key i { tab.1 } } }",
        "const rows: List<() -> View> = [() => Save()]\ncomponent Page { Column { for (i, row) in rows.enumerated() key i { row() } } }",
        "func rows(a: bool) -> List<() -> View> { if a { return [() => Save()] }; return [] }\ncomponent Page { Column { for (i, row) in rows(1 > 2).enumerated() key i { row() } } }",
        "struct Tab { name: string, view: () -> View }\ncomponent Tabs { property tabs: List<Tab>; Column { for (i, tab) in tabs.enumerated() key i { tab.view() } } }\ncomponent Page { Tabs([Tab(\"a\", () => Save())]) }",
        &format!("{both}\ncomponent Page {{ Both(a: Save()) }}"),
        &format!("{shown}\ncomponent Page {{ Show(1) }}"),
    ] {
        assert_eq!(missing(page, &[]), ["store in Save"], "{page}");
    }
    let other = format!("{shown}\ncomponent Page {{ Show(\"a\") }}");
    assert!(missing(&other, &[]).is_empty());
}

#[test]
fn implementations_have_needs_too() {
    let paid = "component Page { provide store = PaidStore() { Save() } }";
    assert_eq!(missing(paid, &[]), ["pay in PaidStore"]);
    assert!(missing(paid, &["pay"]).is_empty());
    let twice =
        "component Page { provide pay = OldPay() { provide store = PaidStore() { Save() } } }";
    assert!(missing(twice, &[]).is_empty());
    // It uses the one around it.
    let double = "component Page { provide store = DoubleStore() { Save() } }";
    assert_eq!(missing(double, &[]), ["store in DoubleStore"]);
    assert!(missing(double, &["store"]).is_empty());
}

#[test]
fn a_tree_that_shows_itself_ends() {
    let tree = "component Tree { property n: int; Column { if n > 0 { Tree(n - 1) } else { Save() } } }\ncomponent Page { Tree(3) }";
    assert_eq!(missing(tree, &[]), ["store in Save"]);
}

#[test]
fn what_is_taken_over_from_the_library_stays_its_own() {
    let project = Project::single(
        "main.mos",
        "service Notes for clipboard { async func write_text(text: string) -> bool { print(text); return true } }",
    );
    let checked = check(&project);
    assert!(checked.is_ok(), "{:?}", checked.diagnostics);
    let mut comps = checked.program.comps.iter();
    let notes = comps.find(|c| c.name == "Notes").expect("it is there");
    let methods = &notes.implements.as_ref().expect("a service").methods;
    let taken: Vec<_> = (methods.iter())
        .filter_map(|func| match &checked.program.funcs[*func].body {
            mosaic_ir::FuncBody::Intrinsic(name) => Some(name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(taken, ["clipboard.read_text"]);
}

#[test]
fn contexts_without_a_value_are_followed_like_services() {
    let needs = ["day in Today"];
    assert_eq!(
        missing(
            "component Page { Card { Today() } }\nimport std.ui.{Card}",
            &[]
        ),
        needs
    );
    assert!(
        missing(
            "component Page { Week { Card { Today() } } }\nimport std.ui.{Card}",
            &[]
        )
        .is_empty()
    );
    assert!(missing("component Page { Today() }", &["day"]).is_empty());
    assert_eq!(
        missing("component Page { Column { Week { \"a\" }; Today() } }", &[]),
        needs
    );
    // What it provides itself isn't there for its own code.
    assert_eq!(
        missing(
            "component Page { consume day; provide day = day + 1 { Today() } }",
            &[]
        ),
        ["day in Page"]
    );
}
