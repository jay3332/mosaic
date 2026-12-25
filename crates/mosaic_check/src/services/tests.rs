use super::*;
use crate::{Project, check};

const SERVICES: &str = "
service log { func write(line: string) { print(line) } }
service store { func save(text: string) }
service pay { func charge(cents: int) }
service FileStore for store { consume log; func save(text: string) { log.write(text) } }
service PaidStore for store { consume pay; func save(text: string) { pay.charge(text.count) } }
service DoubleStore for store { consume store; func save(text: string) { store.save(text + text) } }
service OldPay for pay { func charge(cents: int) { } }
component Save { consume store; Box(on click => store.save(\"a\"), label: \"Save\") }
component Card { property children: View; Column { children } }
component Safe { property children: View; Column { provide store = FileStore() { Card { children } } } }
component Half { property children: View; property more: View; Column { provide store = FileStore() { children }; more } }
";

/// What is missing for `component Page`, as `service in component`. `provided` are services of the app.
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
    let provided: Vec<ServiceId> = provided
        .iter()
        .map(|name| ServiceId(service(name).unwrap() as u32))
        .collect();
    let root = CompId(page.unwrap() as u32);
    let text = &project.sources().file(program.comps[root].span.file).text;
    let mut found: Vec<String> = missing_services(program, root, &provided)
        .iter()
        .map(|m| {
            let (service, user) = (&program.services[m.service], &program.comps[m.user]);
            let at = &text[m.span.start as usize..m.span.end as usize];
            let at = at.split(['(', ' ']).next().unwrap();
            format!("{} in {} at {at}", service.name, user.name)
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
    let needs = ["store in Save at Save"];
    assert_eq!(missing("component Page { Save() }", &[]), needs);
    assert_eq!(
        missing(
            "component Page { Row { if 1 > 2 { Card { Save() } } } }",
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
            "func view() -> View = Card(children: Save())\ncomponent Page { view() }",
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
            "component Page { provide store = FileStore() { Card { Save() } } }",
            &[]
        )
        .is_empty()
    );
    let next_to_it = "component Page { Column { provide store = FileStore() { \"a\" }; Save() } }";
    assert_eq!(missing(next_to_it, &[]), ["store in Save at Save"]);
}

#[test]
fn slots_see_what_is_provided_around_them() {
    assert!(missing("component Page { Safe { Save() } }", &[]).is_empty());
    assert!(missing("component Page { Safe { Card { Save() } } }", &[]).is_empty());
    // One of the two slots isn't in the `provide`.
    assert_eq!(
        missing("component Page { Half(more: Save()) { \"a\" } }", &[]),
        ["store in Save at Save"]
    );
}

#[test]
fn implementations_have_needs_too() {
    let paid = "component Page { provide store = PaidStore() { Save() } }";
    assert_eq!(missing(paid, &[]), ["pay in PaidStore at Page"]);
    assert!(missing(paid, &["pay"]).is_empty());
    let twice =
        "component Page { provide pay = OldPay() { provide store = PaidStore() { Save() } } }";
    assert!(missing(twice, &[]).is_empty());
    // It uses the one around it.
    let double = "component Page { provide store = DoubleStore() { Save() } }";
    assert_eq!(missing(double, &[]), ["store in DoubleStore at Page"]);
    assert!(missing(double, &["store"]).is_empty());
}

#[test]
fn a_tree_that_shows_itself_ends() {
    let tree = "component Tree { property n: int; Column { if n > 0 { Tree(n - 1) } else { Save() } } }\ncomponent Page { Tree(3) }";
    assert_eq!(missing(tree, &[]), ["store in Save at Save"]);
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
