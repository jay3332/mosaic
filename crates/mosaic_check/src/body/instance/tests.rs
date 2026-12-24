//! Code in a component, whose members are made by hand.

use mosaic_base::Symbol;
use mosaic_ir::{Ty, print};
use mosaic_syntax::ast;

use super::*;
use crate::decl::ParamSig;
use crate::project::Project;

/// The names that the code can use. `add` is a function of the component, and `reset` one of the module.
const AROUND: &str = "
export struct Track { title: string, plays: int }
service store {
  func size() -> int
  async func load(id: int) -> List<Track>
}
async func add(n: int) { count += n  changed(count) }
func reset() -> int = 0
const code = ";

/// What checking gives: the code as text, what it does, and the diagnostics.
fn checked(code: &str, kind: InstanceCode) -> (String, Vec<String>, Vec<String>) {
    let project = Project::single("main.mos", format!("{AROUND}{code}\n"));
    let mut c = Checker::new(&project);
    c.take_syntax();
    c.collect();
    c.signatures();
    c.declarations();
    c.prepare_facts();
    c.diagnostics.clear();

    let find = |c: &Checker<'_>, name: &str| {
        let found = c
            .program
            .funcs
            .iter_enumerated()
            .rfind(|(_, f)| f.name == name);
        found.expect("a function with this name").0
    };
    let add = find(&c, "add");
    let owner = (CompId(0), BlockId(0));
    c.program.funcs[add].owner = Some(owner);
    let store = c
        .services
        .iter_enumerated()
        .find(|(_, s)| s.place.ast.name.name == "store")
        .expect("a service")
        .0;
    let track = c
        .program
        .structs
        .iter_enumerated()
        .find(|(_, s)| s.name == "Track")
        .expect("a struct")
        .0;
    let track = c.ty(Ty::Struct(track, Vec::new()));
    let tracks = c.list(track);

    let mut members = Map::default();
    let mut add_member = |c: &mut Checker<'_>, name: &str, kind: InstanceKind| {
        let name = Symbol::new(name);
        let def = c.index.define(
            name,
            crate::index::DefinitionKind::Cell,
            Span::default(),
            None,
            None,
        );
        members.insert(name, InstanceName { def, kind });
    };
    let cell = |i: u32, ty: TyId, change: Change| InstanceKind::Cell(CellId(i), ty, change);
    add_member(&mut c, "count", cell(0, TypeTable::INT, Change::Assigned));
    add_member(&mut c, "tracks", cell(1, tracks, Change::Assigned));
    add_member(&mut c, "step", cell(2, TypeTable::INT, Change::Derived));
    let chosen = c.optional(track);
    add_member(&mut c, "chosen", cell(3, chosen, Change::Assigned));
    add_member(&mut c, "add", InstanceKind::Func(add));
    let sig = Sig {
        name: Symbol::new("changed"),
        generics: Vec::new(),
        params: vec![ParamSig {
            name: Symbol::new("value"),
            ty: TypeTable::INT,
            has_default: false,
            span: Span::default(),
        }],
        this: None,
        ret: TypeTable::VOID,
        is_async: false,
    };
    add_member(&mut c, "changed", InstanceKind::Event(0, Rc::new(sig)));
    let instance = Rc::new(Instance {
        owner,
        name: Symbol::new("Player"),
        members,
        consumed: vec![(Symbol::new("store"), Needed::Service(store))],
        used: RefCell::default(),
    });
    c.funcs[add].instance = Some(instance.clone());

    let global = c
        .globals
        .iter()
        .find(|g| g.ast.name.name == "code")
        .expect("a constant");
    let (module, value) = (global.module, &global.ast.value);
    let ast::ExprKind::Lambda(lambda) = &value.kind else {
        panic!("the code is in a lambda");
    };
    let given: Vec<_> = lambda
        .params
        .iter()
        .map(|p| (p.name, TypeTable::INT))
        .collect();
    let place = Inside {
        env: Env::module(module),
        names: TypeParams::from([]),
        instance,
    };
    c.function_body(add);
    let found = c.instance_code(&lambda.body, None, kind, &given, place);
    let text = print::expr(&c.program, None, &found.code.locals, &found.code.expr);
    let effects = found
        .effects
        .iter()
        .map(|e| format!("{:?}", e.kind))
        .collect();
    let said = c.diagnostics.iter().map(|d| {
        let fixes = d.fixes.iter().map(|f| format!(" [{}]", f.title));
        format!(
            "{} `{}`: {}{}",
            d.code,
            c.text(d.span),
            d.message,
            fixes.collect::<String>()
        )
    });
    (text, effects, said.collect())
}

fn handler(code: &str) -> (String, Vec<String>) {
    let (text, effects, said) = checked(code, InstanceCode::Handler);
    assert_eq!(said, Vec::<String>::new(), "in {code}");
    (text, effects)
}

fn said(code: &str, kind: InstanceCode) -> Vec<String> {
    checked(code, kind).2
}

#[test]
fn reads_and_writes_cells() {
    let (_, effects) = handler("n => { count += n * step }");
    assert_eq!(effects, ["Read(`count`)", "Read(`step`)", "Write(`count`)"]);
    let (_, effects) = handler("() => { count = 1 }");
    assert_eq!(effects, ["Read(`count`)", "Write(`count`)"]);
    handler("() => { tracks[0].plays += 1  tracks.push(Track(\"a\", 0)) }");
    handler("() => { self.count = self.step }");
}

#[test]
fn calls_functions_events_and_services() {
    let (_, effects) = handler("() => { changed(count)  changed(value: 3) }");
    assert_eq!(
        effects,
        ["Read(`count`)", "Emit(`changed`)", "Emit(`changed`)"]
    );
    // Starts a task in a handler, and can be waited for in an `async` one.
    let (_, effects) = handler("() => { add(1) }");
    assert!(effects.contains(&"Start".to_string()), "{effects:?}");
    let waits = checked(
        "() => { tracks = await store.load(1)  count = store.size() }",
        InstanceCode::AsyncHandler,
    );
    assert_eq!(waits.2, Vec::<String>::new());
    assert!(waits.1.contains(&"Wait".to_string()), "{:?}", waits.1);
}

#[test]
fn mistakes_in_handlers() {
    assert_eq!(
        said("() => { step = 1 }", InstanceCode::Handler),
        [
            "assign.target `step`: this is `step`, which isn't a `state`, so nothing can be assigned to it"
        ]
    );
    assert_eq!(
        said("() => { changed(\"a\") }", InstanceCode::Handler),
        ["type.mismatch `\"a\"`: this is a `string`, and a `int` is expected"]
    );
    assert_eq!(
        said("() => { self.cont = 1 }", InstanceCode::Handler),
        ["type.unknown_member `cont`: `Player` has no member `cont` [use `count`]"]
    );
    assert_eq!(
        said("() => { cuont = 1 }", InstanceCode::Handler),
        ["name.unknown `cuont`: there is no name `cuont` here [use `count`]"]
    );
    assert_eq!(
        said("() => { add(1) }", InstanceCode::AsyncHandler),
        [
            "async.forgotten `add(1)`: `add` is `async`, and nothing says whether to wait for it \
          [wait until it has ended] [let it run on its own]"
        ]
    );
}

#[test]
fn values_have_their_type_and_dependencies() {
    let (text, effects, said) = checked(
        "() => tracks.filter(t => t.plays > count).count",
        InstanceCode::Value,
    );
    assert_eq!(said, Vec::<String>::new());
    assert!(
        text.starts_with("List.count") && text.contains("(@%1, "),
        "{text}"
    );
    assert!(
        effects.contains(&"Read(`tracks`)".to_string()),
        "{effects:?}"
    );
}

#[test]
fn a_test_of_a_cell_says_nothing_after_a_call_that_may_change_it() {
    // `chosen` is known to be there in the branch, until the component's own function runs.
    let name = checked(
        "() => { if let track = chosen { print(track.title) } }",
        InstanceCode::Handler,
    );
    assert_eq!(name.2, Vec::<String>::new());
    assert_eq!(
        said("() => { print(chosen.title) }", InstanceCode::Handler).len(),
        1
    );
}

#[test]
fn names_inside_hide_members() {
    let (_, effects) = handler("n => { let count = n  print(\"$count\") }");
    assert!(!effects.iter().any(|e| e.contains("count")), "{effects:?}");
}
