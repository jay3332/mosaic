//! Which themes there can be around the components of a program, and what tokens are there.

mod common;

use std::fmt::Write;

use common::{check_all, project};
use mosaic_base::Severity;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::evaluate::Evaluator;
use mosaic_ir::stacks::{PileId, Places, Stacks, Window};
use mosaic_ir::{Program, ThemeId};

const LIGHT_AND_DARK: [Window; 2] = [Window::new(false, false), Window::new(false, true)];

/// With all of the library too.
fn program(source: &str) -> Program {
    let options = MonoOptions {
        keep_all: true,
        ..MonoOptions::app()
    };
    mono_with(checked(source), &options).unwrap()
}

/// With all of its own components, and what they need of the library, whose tests have themes of their own.
fn own(source: &str) -> Program {
    let checked = checked(source);
    let module = |path: &str| path.rsplit_once('.').map(|(module, _)| module.to_owned());
    // `A` is always one of them.
    let main = checked.comps.iter().find(|c| c.name.as_str() == "A");
    let main = main.and_then(|c| module(c.path.as_str()));
    let own = (checked.comps.iter()).filter(|c| module(c.path.as_str()) == main);
    let options = MonoOptions {
        roots: own.map(|c| c.path).collect(),
        ..MonoOptions::app()
    };
    mono_with(checked, &options).unwrap()
}

/// As the checker leaves it.
fn checked(source: &str) -> Program {
    let project = project(source);
    let checked = check_all(&project);
    let errors = checked.diagnostics.iter();
    let shown: Vec<String> = errors
        .filter(|d| d.severity == Severity::Error)
        .map(|d| mosaic_base::render::text(project.sources(), d, false))
        .collect();
    assert!(shown.is_empty(), "{}", shown.concat());
    checked.program
}

/// The piles around each component of the program whose name has one letter and a number or less, as in `A` or `A2`.
fn around(program: &Program) -> String {
    let stacks = Stacks::of(program);
    let places = Places::of(program, &stacks, &LIGHT_AND_DARK);
    let shown = |piles: &mut dyn Iterator<Item = PileId>| {
        let names: Vec<String> = piles.map(|pile| stacks.name(program, pile)).collect();
        names.join(", ")
    };
    let mut out = String::new();
    for (id, comp) in program.comps.iter_enumerated() {
        if comp.name.as_str().len() <= 2 {
            let piles = shown(&mut places.around(id));
            writeln!(out, "{}: {piles}", comp.name).unwrap();
        }
    }
    writeln!(out, "all: {}", shown(&mut places.all())).unwrap();
    out
}

const THEMES: &str = "theme Night: Base { look { dark = true } }\n\
    theme Small: Base { look { density = 0.8 } }\n\
    theme Round: Base { look { density = 1.2 } }\n\
    component A { Text(\"a\") }\n\
    component B { Text(\"b\") }\n\
    component C { Text(\"c\") }\n\
    component D { Text(\"d\") }\n";

#[track_caller]
fn assert_around(source: &str, expected: &str) {
    let found = around(&own(&format!(
        "{THEMES}{source}\napp Main {{ window Main {{ Page() }} }}\n"
    )));
    assert_eq!(found.trim_end(), expected.trim(), "\n{found}");
}

#[test]
fn a_view_with_a_theme_has_it_for_all_inside() {
    assert_around(
        "component Page { Column { A(); Column(theme: Small) { Row { B() }; Column(theme: Night) { C() } }; D(theme: Night) } }",
        "\
A: Base, BaseDark
B: Small
C: Night
D: Night
all: Base, BaseDark, Night, Small",
    );
}

#[test]
fn none_leaves_what_is_around() {
    assert_around(
        "component Page {\n  \
           state small = false\n  \
           computed chosen = if small { Small } else { none }\n  \
           Column(theme: Night) {\n    \
             Column(theme: chosen) { A() }\n    \
             Column(theme: if small { Small } else { Round }) { B() }\n    \
             Column(theme: none) { C() }\n  \
             Button(on click => small = true) { \"Small\" }\n  \
           }\n\
         }\n\
         component Rest { D() }",
        "\
A: Night, Small
B: Small, Round
C: Night
D: Base, BaseDark
all: Base, BaseDark, Night, Small, Round",
    );
}

#[test]
fn names_are_followed_and_everything_else_can_be_any_theme() {
    assert_around(
        "const quiet = Small\n\
         func fitting(width: px) -> Theme {\n  \
           if width < 400px { return quiet }\n  \
           let wide = Round\n  \
           return wide\n\
         }\n\
         component Page {\n  \
           state theme = Night\n  \
           Column {\n    \
             let other = quiet\n    \
             Column(theme: other) { A() }\n    \
             Column(theme: fitting(window.width)) { B() }\n    \
             Column(theme: theme, on click => theme = Small) { C() }\n    \
             Column(theme: [Night, Small][0]) { D() }\n  \
           }\n\
         }",
        "\
A: Small
B: Small, Round
C: Night, Small, Round
D: Night, Small, Round
all: Base, BaseDark, Night, Small, Round",
    );
}

#[test]
fn views_that_are_given_stand_where_they_are_shown() {
    assert_around(
        "component Framed {\n  \
           property children: View\n  \
           property foot: View?\n  \
           property item: (int) -> View\n  \
           Column(theme: Small) {\n    \
             children\n    \
             if let foot = foot { Row(theme: Night) { foot } }\n    \
             Inner { item(1) }\n  \
           }\n\
         }\n\
         component Inner {\n  property children: View\n  Column(theme: Round) { children }\n}\n\
         component Page {\n  \
           func foot() -> View { B() }\n  \
           Column { Framed(foot: foot(), item: (at) => C()) { A() }; D() }\n\
         }",
        "\
A: Small
B: Night
C: Round
D: Base, BaseDark
all: Base, BaseDark, Night, Small, Round",
    );
}

/// Things in space have a type of their own until `mono`, and the checker asks before that.
#[test]
fn things_in_space_stand_where_they_are_shown() {
    let source = format!(
        "import scene3d.{{Group, Mesh, ScenePart, Scene3D}}\n{THEMES}\
         component Page {{ Scene3D(\"towers\", theme: Small) {{ E {{ F() }} }} }}\n\
         component E {{\n  property children: ScenePart\n  Group {{ children }}\n}}\n\
         component F {{ Mesh(.box(1, 1, 1)) }}\n\
         app Main {{ window Main {{ Page() }} }}\n"
    );
    for program in [checked(&source), program(&source)] {
        let found = around(&program);
        assert!(found.contains("E: Small\nF: Small\n"), "{found}");
    }
}

#[test]
fn views_that_go_elsewhere_can_be_under_every_theme() {
    assert_around(
        "struct Tab { name: string, body: View }\n\
         component Page {\n  \
           Column(theme: Small) {\n    \
             let tabs = [Tab(\"a\", A())]\n    \
             for tab in tabs key tab.name { tab.body }\n    \
             B()\n  \
           }\n\
         }",
        "\
A: Base, BaseDark, Small
B: Small
C: Base, BaseDark
D: Base, BaseDark
all: Base, BaseDark, Small",
    );
}

#[test]
fn a_component_in_itself() {
    assert_around(
        "component Tree {\n  \
           property depth: int\n  \
           Column { A(); if depth > 0 { Tree(depth: depth - 1, theme: Small) } }\n\
         }\n\
         component Page { Tree(depth: 3) }\n\
         component Lost {\n  \
           property is_deep: bool\n  \
           Column(theme: Night) { B(); if is_deep { Lost(is_deep: false) } }\n\
         }",
        "\
A: Base, BaseDark, Small
B: Night
C: Base, BaseDark
D: Base, BaseDark
all: Base, BaseDark, Night, Small",
    );
}

#[test]
fn windows() {
    let names = |source: &str| {
        let program = program(source);
        let stacks = Stacks::of(&program);
        Window::ALL.map(|window| stacks.name(&program, stacks.window(window)))
    };
    let page = "component Page { Text(\"a\") }\n";
    let none = ["Base", "BaseDark", "TerminalTheme", "TerminalThemeDark"];
    assert_eq!(names(page), none);
    let app = "theme Sea: Base { look { hue = 220.0 } }\napp Main { theme = Sea; window Main { Page() } }\n";
    let [light, dark, ..] = names(&format!("{page}{app}"));
    assert_eq!([light, dark], ["Sea", "SeaDark"]);
}

/// The page of a route is wherever `Router()` is.
#[test]
fn routes() {
    let pages = |window: &str| {
        let found = around(&own(&format!(
            "{THEMES}component P {{\n  property id: string\n  Column {{ Text(id); Row(theme: Small) {{ B() }} }}\n}}\n\
             app Main {{\n  route \"/\" => A()\n  route \"/pages/:id\" => P(id: route.id)\n  \
             window Main {{ {window} }}\n}}\n"
        )));
        let lines = found.lines();
        let lines = lines.filter(|line| ["A: ", "B: ", "P: "].contains(&&line[..3]));
        lines.collect::<Vec<_>>().join("\n")
    };
    assert_eq!(
        pages("Column { Column(theme: Night) { Router() }; C() }"),
        "A: Night\nB: Small\nP: Night"
    );
    assert_eq!(
        pages("Column { Router() }"),
        "A: Base, BaseDark\nB: Small\nP: Base, BaseDark"
    );
}

/// The table of a pile has what the theme says itself, and a form that a running program makes is the one that the checker makes.
#[test]
fn tables() {
    let program = program(&format!(
        "{THEMES}component Page {{ Row {{ Column(theme: Small.dark) {{ A() }}; B(theme: Night) }} }}\n\
         app Main {{ window Main {{ Page() }} }}\n"
    ));
    let stacks = Stacks::of(&program);
    let window = stacks.window(Window::default());
    let mut evaluator = Evaluator::new(&program, 100_000);
    let tokens = || program.tokens.indices();
    for (theme, of) in program.themes.iter_enumerated() {
        let pile = stacks.on(window, theme, None);
        let table = stacks.table(&program, &mut evaluator, pile);
        let own = evaluator.tokens(|id| of.values.get(id));
        for id in tokens() {
            let found = [&table, &own].map(|values| (values.outcome(id).clone(), values.color(id)));
            assert_eq!(
                found[0], found[1],
                "{} in {}",
                program.tokens[id].name, of.name
            );
        }
    }
    let named = |name: &str| {
        let mut themes = program.themes.iter_enumerated();
        themes.find(|(_, theme)| theme.name == name).unwrap().0
    };
    let table = |theme: ThemeId, form| stacks.on(window, theme, form);
    let made = table(named("Small"), Some(true));
    let checked = table(named("SmallDark"), None);
    assert_eq!(stacks.layer(made), made);
    let mut colors = 0;
    let made = stacks.table(&program, &mut evaluator, made);
    let checked = stacks.table(&program, &mut evaluator, checked);
    for id in tokens() {
        assert_eq!(
            made.color(id),
            checked.color(id),
            "{}",
            program.tokens[id].name
        );
        colors += usize::from(made.color(id).is_some());
    }
    assert!(colors > 30, "{colors}");
}

/// The usual themes and the services that the compiler itself asks for are those of the library, whatever the program calls so.
#[test]
fn own_names_are_not_those_of_the_library() {
    let own = "theme Base { look { density = 0.5 } }\n\
        theme BaseDark { look { density = 0.6 } }\n\
        service router { state places = 0; func push(path: string) { places += 1 } }\n\
        component Page {\n  \
          consume router\n  \
          Column {\n    \
            Text(\"${router.places}\", theme: Base)\n    \
            Text(\"b\", theme: BaseDark, on click => router.push(\"/\"))\n  \
          }\n\
        }\n";
    let program = program(own);
    let named = |id: ThemeId| program.themes[id].name.as_str();
    let usual = program.usual;
    let names = [usual.light, usual.dark, usual.terminal, usual.terminal_dark].map(named);
    let expected = ["Base", "BaseDark", "TerminalTheme", "TerminalThemeDark"];
    assert_eq!(names, expected);
    // The library is first, and so are its themes.
    for (id, name) in [(usual.light, "Base"), (usual.dark, "BaseDark")] {
        let all = program.themes.iter_enumerated();
        let mut called = all.filter(|(_, theme)| theme.name == name);
        assert_eq!(called.next().map(|(first, _)| first), Some(id), "{name}");
        assert!(called.next().is_some(), "the own `{name}`");
    }
    let routers = program.services.iter().filter(|s| s.name == "router");
    let mut of_library: Vec<bool> = routers.map(|s| s.is_library).collect();
    of_library.sort_unstable();
    assert_eq!(of_library, [false, true]);
}

/// With the small prelude, a package without `Base` can have a token with a name of the library. Both are in the program.
#[test]
fn a_token_beside_that_of_the_library() {
    let own = "theme Ink { space { md: Ratio = 50% } }\n\
        component Page { Text(\"Hi\", opacity: space.md, theme: Ink) }\n";
    let mut project = project(own);
    project.use_small_prelude();
    let checked = check_all(&project);
    let messages: Vec<&str> = checked
        .diagnostics
        .iter()
        .map(|d| d.message.as_str())
        .collect();
    assert_eq!(messages, [""; 0]);
    let program = checked.program;
    let tokens = program.tokens.iter();
    let all: Vec<_> = tokens.filter(|t| t.written() == "space.md").collect();
    let [library, own] = all[..] else {
        panic!("{} tokens are called `space.md`", all.len());
    };
    assert_eq!(library.name, "space.md");
    assert!(own.name.as_str().ends_with("/space.md"), "{}", own.name);
    assert_ne!(library.ty, own.ty);
}
