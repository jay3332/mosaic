//! What editors ask while a program is written: `look`.

use std::sync::atomic::AtomicBool;

use mosaic_base::{FileId, Span};
use mosaic_check::{
    Checked, Choice, ChoiceKind, LOOK_STACK, Look, Looked, Origin, Project, check, first_look, look,
};
use mosaic_ir::print;

/// A package with these files.
fn package(files: &[(&str, &str)]) -> Project {
    let mut project = Project::new();
    let main = project.add_package("main", "");
    for (path, text) in files {
        project.add_file(main, path, *text);
    }
    project
}

/// Looks at the name between guillemets. It is a name of its own, or nothing.
fn at(text: &str) -> Looked {
    let start = text.find('«').expect("a place");
    let end = text.find('»').expect("a place") - '«'.len_utf8();
    let project = Project::single("a.mos", text.replace(['«', '»'], ""));
    let file = project.find("a.mos").expect("it was added");
    let looked = look(
        &project,
        &Look {
            files: Some(&[file]),
            at: Some(Span::new(file, start as u32, end as u32)),
            ..Look::default()
        },
    );
    looked.expect("nobody stops it")
}

/// The choices that aren't from the library, imported or not, as `name kind type`. Without groups of tokens, which are from the library but
/// come before the names of the module.
fn own(looked: &Looked) -> Vec<String> {
    let all = looked.here.choices.iter();
    let is_own = |c: &&Choice| {
        !matches!(c.origin, Origin::Library | Origin::Importable(_)) && c.kind != ChoiceKind::Group
    };
    let all = all.filter(is_own);
    all.map(|choice| show(looked, choice)).collect()
}

fn show(looked: &Looked, choice: &Choice) -> String {
    let kind = format!("{:?}", choice.kind).to_lowercase();
    match choice.ty {
        Some(ty) => format!(
            "{} {kind} {}",
            choice.name,
            print::ty(&looked.checked.program, ty)
        ),
        None => format!("{} {kind}", choice.name),
    }
}

fn wanted(looked: &Looked) -> Option<String> {
    let ty = looked.here.wanted?;
    Some(print::ty(&looked.checked.program, ty))
}

#[test]
fn values() {
    let looked = at("const most = 3\nfunc g() -> string = \"\"\n\
                     func f(count: int) -> float {\n  let half = count / 2\n  return «x»\n}");
    assert_eq!(wanted(&looked).as_deref(), Some("float"));
    let found = own(&looked);
    // The nearest first, then the module by name.
    assert!(found[0].starts_with("half variable "), "{found:?}");
    assert_eq!(
        found[1..],
        [
            "count variable int",
            "f func float",
            "g func string",
            "most const int"
        ]
    );
    let library = looked.here.choices.iter().find(|c| c.name == "min");
    assert_eq!(library.map(|c| c.kind), Some(ChoiceKind::Func));
    assert!(looked.here.call.is_none());
}

#[test]
fn members() {
    let text = "struct Song { title: string, parts: List<int> = []\n  computed size: int = parts.count\n  \
                func louder(by: float) -> Song = self }\nfunc f(song: Song?) {\n  let a = song?.«x»\n}";
    let found = own(&at(text));
    for one in [
        "title field string",
        "parts field List<int>",
        "size computed int",
        "louder func Song",
    ] {
        assert!(
            found.iter().any(|found| found == one),
            "no {one} in {found:?}"
        );
    }
    let looked = at("func f(all: List<string>) -> int = all.«x»");
    let found: Vec<&Choice> = looked.here.choices.iter().collect();
    assert!(found.iter().all(|c| c.origin == Origin::Member));
    let first = found
        .iter()
        .find(|c| c.name == "first")
        .expect("a list has it");
    assert_eq!(show(&looked, first), "first computed string?");
}

/// A member can have the name of a group of tokens. Then both can go on behind it, and the tokens come first.
#[test]
fn members_named_like_groups() {
    for typed in ["", "f"] {
        let looked = at(&format!(
            "component A {{\n  property color: Color\n  Text(\"x\", color: color.«{typed}»)\n}}"
        ));
        let kind = |name: &str| {
            let at = looked.here.choices.iter().position(|c| c.name == name);
            at.map(|at| (at, looked.here.choices[at].kind))
        };
        assert_eq!(kind("surface"), Some((0, ChoiceKind::Token)));
        let faded = kind("faded").expect("a color has it");
        assert_eq!(faded.1, ChoiceKind::Func);
    }
}

#[test]
fn ready_values() {
    let text = "enum Size { case small, case large(by: int)\n  static const usual: Size = .small }\n\
                func f() -> Size = «x»";
    let looked = at(text);
    let names: Vec<String> = looked
        .here
        .implied
        .iter()
        .map(|c| c.name.to_string())
        .collect();
    for name in ["small", "large", "usual"] {
        assert!(
            names.iter().any(|own| own == name),
            "no {name} in {names:?}"
        );
    }
    let large = looked.here.implied.iter().find(|c| c.name == "large");
    assert_eq!(
        large.map(|c| c.kind),
        Some(ChoiceKind::Case { payload: true })
    );
    // After the dot, only those.
    let looked = at("enum Size { case small, case large(by: int) }\nfunc f() -> Size = .«x»");
    assert_eq!(wanted(&looked).as_deref(), Some("Size"));
    assert!(
        looked
            .here
            .choices
            .iter()
            .all(|c| c.origin == Origin::Member)
    );
    let looked = at("import std.ui.{Base}\ncomponent A { Row(gap: «x») { } }");
    assert_eq!(wanted(&looked).as_deref(), Some("px"));
    let has = |group: &str, name: &str| {
        looked
            .here
            .tokens
            .iter()
            .any(|(own, token)| *own == group && token.name == name)
    };
    assert!(has("space", "md") && !has("color", "accent"));
}

#[test]
fn calls() {
    let text = "func area(width: int, height: int = 1) -> int = width * height\n\
                func f() -> int = area(height: 2, «x»)";
    let looked = at(text);
    let call = looked.here.call.expect("there is one around it");
    let params: Vec<_> = call
        .params
        .iter()
        .map(|p| (p.name.to_string(), p.is_optional, p.is_given))
        .collect();
    assert_eq!(params[1], ("height".into(), true, true));
    assert_eq!((params[0].0.as_str(), params[0].1), ("width", false));
    let text = "component Card {\n  property title: string\n  event open?()\n  Text(title)\n}\n\
                component Main { Card(title: \"a\", «x») }";
    let looked = at(text);
    let call = looked.here.call.as_ref().expect("there is one around it");
    let names = |all: &[mosaic_check::Parameter]| -> Vec<String> {
        all.iter().map(|p| p.name.to_string()).collect()
    };
    assert_eq!(names(&call.params[..call.own_params]), ["title"]);
    assert_eq!(names(&call.events[..call.own_events]), ["open"]);
    let every = names(&call.params[call.own_params..]);
    assert!(every.contains(&"pad".to_owned()), "{every:?}");
}

#[test]
fn types_and_items() {
    let found = own(&at("struct Song { a: int }\nfunc f<T>(song: «x») {}"));
    assert_eq!(found[0], "T type T");
    assert!(
        found.iter().any(|one| one.starts_with("Song type")),
        "{found:?}"
    );
    assert!(!found.iter().any(|one| one.starts_with("f ")), "{found:?}");
    let project = package(&[
        ("a.mos", "import b\nfunc f() { b.xx }"),
        ("b.mos", "export func one() {}\nfunc two() {}"),
    ]);
    let file = project.find("a.mos").expect("it was added");
    let at = Some(Span::new(file, 22, 24));
    let looked = look(
        &project,
        &Look {
            files: Some(&[file]),
            at,
            ..Look::default()
        },
    );
    assert_eq!(own(&looked.expect("nobody stops it")), ["one func void"]);
}

/// The library that is kept was declared when nobody asked about a place in it, so it can't answer.
#[test]
fn a_place_in_the_library() {
    let project = Project::single("a.mos", "const a = 1\n");
    let mut library = project.files().filter(|file| project.is_std(*file));
    let (file, start) = library
        .find_map(|file| {
            let text = &project.sources().file(file).text;
            let of = text.find("export struct File {")?;
            Some((file, of + text[of..].find("path: string")? + "path: ".len()))
        })
        .expect("`File` has a path");
    let at = Span::new(file, start as u32, (start + "string".len()) as u32);
    let choices = |is_kept| {
        let looked = look(
            &project,
            &Look {
                files: Some(&[file]),
                at: Some(at),
                is_kept,
                ..Look::default()
            },
        );
        looked.expect("nobody stops it").here.choices
    };
    let anew = choices(false);
    assert!(anew.iter().any(|choice| choice.name == "File"), "{anew:?}");
    assert_eq!(choices(true), anew);
}

/// The errors in `a.mos` of a package, each with the text it is about: those of the first look, and those of a check of everything.
fn early_and_late(files: &[(&str, &str)]) -> [Vec<String>; 2] {
    let project = package(files);
    let file = project.find("a.mos").expect("it was added");
    let said = |checked: &Checked| {
        let errors = checked.diagnostics.iter().filter(|d| d.is_error());
        let mut errors: Vec<_> = errors.filter(|d| d.span.file == file).collect();
        errors.sort_by_key(|d| d.span.start);
        let texts = errors
            .iter()
            .map(|d| format!("{} {}", d.code, project.sources().slice(d.span)));
        texts.collect::<Vec<_>>()
    };
    let never = AtomicBool::new(false);
    let early = std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(LOOK_STACK);
        let early = thread.spawn_scoped(scope, || first_look(&project, file, &never));
        early.expect("a thread").join().expect("it can look")
    });
    [
        said(&early.expect("nobody stops it")),
        said(&check(&project)),
    ]
}

/// One import cures all places with a name, so only the first one is told. That needs the file that has the name, which nobody has imported.
#[test]
fn early_errors_about_names_of_other_files() {
    let uses = "\
func first() { helper(1) }
func second() { helper(2) }
func third(one: Special) {}
func fourth(one: Special) {}
";
    let has = "export func helper(n: int) {}\nexport struct Special {}\n";
    let [early, late] = early_and_late(&[("a.mos", uses), ("b.mos", has)]);
    assert_eq!(late, ["name.unknown helper", "name.unknown Special"]);
    assert_eq!(early, late);
    // Without that file there are more, so leaving it out would show.
    let [_, alone] = early_and_late(&[("a.mos", uses)]);
    assert_eq!(alone.len(), 4, "{alone:?}");
}

/// The type of `left` is wrong, and not its use. The first look doesn't know the value, so it says nothing about the use.
#[test]
fn early_errors_with_a_reason_in_another_file() {
    let uses = "import b.{left}\nconst text = left.clock_text()\nconst wrong = nothing\n";
    let misfit = "export const left: float = 25min\n";
    let [early, late] = early_and_late(&[("a.mos", uses), ("b.mos", misfit)]);
    assert_eq!(late, ["name.unknown nothing"]);
    assert_eq!(early, late);
    // With a value that fits, the use is wrong.
    let [_, fits] = early_and_late(&[
        ("a.mos", uses),
        ("b.mos", "export const left: float = 2.5\n"),
    ]);
    assert_eq!(
        fits,
        ["type.unknown_member clock_text", "name.unknown nothing"]
    );
}

fn whole(file: FileId) -> Span {
    Span::new(file, 0, u32::MAX)
}

/// The definitions, references and types of one file or a part of it, without numbers that depend on what else was checked.
fn known(project: &Project, looked: &Checked, part: Span) -> Vec<String> {
    let is_in =
        |span: Span| span.file == part.file && part.start <= span.start && span.end <= part.end;
    let index = &looked.index;
    let place = |span: Span| {
        format!(
            "{}:{}..{}",
            project.sources().file(span.file).path,
            span.start,
            span.end
        )
    };
    let mut out = Vec::new();
    for (span, id) in index.references.iter().filter(|(span, _)| is_in(*span)) {
        let to = &index.definitions[*id];
        out.push(format!(
            "{} is {:?} {} at {}",
            place(*span),
            to.kind,
            to.name,
            place(to.span)
        ));
    }
    for (span, ty) in index.types.iter().filter(|(span, _)| is_in(*span)) {
        out.push(format!(
            "{} has {}",
            place(*span),
            print::ty(&looked.program, *ty)
        ));
    }
    for (span, id) in index.arguments.iter().filter(|(span, _)| is_in(*span)) {
        out.push(format!(
            "{} for {}",
            place(*span),
            index.definitions[*id].name
        ));
    }
    let problems = looked.diagnostics.iter().filter(|d| is_in(d.span));
    // Whether something is used can only be said by those who have seen everything.
    let problems = problems.filter(|d| !d.code.ends_with(".unused"));
    out.extend(problems.map(|d| format!("{} {} {}", place(d.span), d.code, d.message)));
    out
}

/// All examples as one package.
fn examples() -> Project {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples");
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .expect("the examples")
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|e| e == "mos"))
        .collect();
    files.sort();
    let texts: Vec<(String, String)> = files
        .iter()
        .map(|path| {
            let name = path
                .file_name()
                .expect("a name")
                .to_string_lossy()
                .into_owned();
            (name, std::fs::read_to_string(path).expect("an example"))
        })
        .collect();
    let texts: Vec<(&str, &str)> = texts
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    package(&texts)
}

/// Looking at one file says the same about it as checking everything.
#[test]
fn one_file_is_like_all_files() {
    let project = examples();
    let all_files = check(&project);
    // The tests of other packages are only checked for somebody who reads them.
    let files: Vec<_> = project.files().collect();
    let read = Look {
        files: Some(&files),
        ..Look::default()
    };
    let read = look(&project, &read).expect("nobody stops it").checked;
    let mut count = 0;
    for file in project.files() {
        let one = look(
            &project,
            &Look {
                files: Some(&[file]),
                ..Look::default()
            },
        );
        let one = known(
            &project,
            &one.expect("nobody stops it").checked,
            whole(file),
        );
        let all = match project.is_std(file) {
            true => &read,
            false => &all_files,
        };
        let expected = known(&project, all, whole(file));
        let path = &project.sources().file(file).path;
        for (one, expected) in one.iter().zip(&expected) {
            assert_eq!(one, expected, "{path}");
        }
        assert_eq!(one.len(), expected.len(), "{path}");
        count += one.len();
    }
    assert!(count > 20_000, "only {count}");
}

/// Looking at one declaration says the same about it as looking at its whole file.
#[test]
fn one_declaration_is_like_all_of_a_file() {
    let project = examples();
    let mut count = 0;
    for file in project.files().filter(|file| !project.is_std(*file)) {
        let files = [file];
        let all = Look {
            files: Some(&files),
            ..Look::default()
        };
        let all_code = look(&project, &all).expect("nobody stops it").checked;
        for item in &project.parsed(file).module.items {
            // In it, and at its end.
            for place in [item.span.start + item.span.len() / 2, item.span.end] {
                let one = Look {
                    code: Some(Span::new(file, place, place)),
                    ..all
                };
                let one = look(&project, &one).expect("nobody stops it").checked;
                let one = known(&project, &one, item.span);
                let path = &project.sources().file(file).path;
                assert_eq!(
                    one,
                    known(&project, &all_code, item.span),
                    "{path}: {place}"
                );
                count += one.len();
            }
        }
    }
    assert!(count > 10_000, "only {count}");
}

/// What can be written in a place is the same, whatever else of the file is checked.
#[test]
fn what_is_offered_needs_one_declaration() {
    let text = "struct Bed { size: int }\nconst most = Bed(size: 3)\n\
                component App {\n  state wet = most.size\n  Text(\"${here}\")\n}\n\
                func other() -> Bed = most\n";
    let project = Project::single("a.mos", text);
    let file = project.find("a.mos").expect("it was added");
    let start = text.find("here").expect("a place") as u32;
    let at = Span::new(file, start, start + 4);
    let look = |code| {
        let files = [file];
        let look = Look {
            files: Some(&files),
            at: Some(at),
            code,
            ..Look::default()
        };
        mosaic_check::look(&project, &look).expect("nobody stops it")
    };
    let (all, one) = (look(None), look(Some(at)));
    let shown = |looked: &Looked| -> Vec<String> {
        let choices = looked.here.choices.iter();
        choices.map(|choice| show(looked, choice)).collect()
    };
    assert_eq!(shown(&one), shown(&all));
    assert_eq!(wanted(&one), wanted(&all));
    assert!(
        own(&one).contains(&"wet state int".to_owned()),
        "{:?}",
        own(&one)
    );
    assert!(
        own(&one).contains(&"most const Bed".to_owned()),
        "{:?}",
        own(&one)
    );
}

/// Names are known in code that belongs to something unknown, and only what is unknown is said to be wrong.
#[test]
fn code_of_something_unknown() {
    for code in [
        "Unknown(on click => «x»)",
        "Unknown(on click(event) => { let y = event; wet = «x» })",
        "Unknown { Text(\"${«x»}\") }",
        "Unknown { Unknown { for i in 0..<wet { Text(\"${«x»}\") } } }",
        "Text(\"a\", on unknown => «x»)",
        "wet = «x»",
    ] {
        let text = format!("component App {{\n  state wet = 3\n  {code}\n}}\n");
        let looked = at(&text);
        let found = own(&looked);
        assert!(
            found.contains(&"wet state int".to_owned()),
            "{code}: {found:?}"
        );
        // Two mistakes: the unknown thing, and nothing about the name in it, which isn't there yet.
        let found = &looked.checked.diagnostics;
        assert_eq!(found.len(), 1, "{code}: {found:?}");
    }
}

#[test]
fn stops_when_nobody_waits() {
    let stop = AtomicBool::new(true);
    let project = Project::single("a.mos", "func f() {}");
    assert!(
        look(
            &project,
            &Look {
                stop: Some(&stop),
                ..Look::default()
            }
        )
        .is_none()
    );
}

#[test]
fn how_files_are_imported() {
    let mut project = Project::new();
    let main = project.add_package("main", "main");
    let charts = project.add_package("charts", "charts");
    project.add_dependency(main, "graphs", charts);
    let own = project.add_file(main, "main.mos", "");
    let row = project.add_file(main, "cards/row.mos", "");
    let axis = project.add_file(charts, "axis.mos", "");
    let itself = project.add_file(charts, "graphs.mos", "");
    let path = |file, from| project.path_from(file, from);
    assert_eq!(path(row, own).as_deref(), Some("cards.row"));
    assert_eq!(path(axis, own).as_deref(), Some("graphs.axis"));
    assert_eq!(path(itself, own).as_deref(), Some("graphs"));
    assert_eq!(path(own, axis), None);
    let of_library = |path| project.find(path).expect("a file of the library");
    assert_eq!(path(of_library("std/core/style.mos"), own), None);
    let markdown = of_library("std/ui/markdown.mos");
    assert_eq!(path(markdown, own), None);
    let of_markdown = |name| project.import_path(name, markdown, own);
    assert_eq!(of_markdown("Document").as_deref(), Some("std.markdown"));
}

#[test]
fn what_a_test_can_give() {
    let text = "service Pump { func start() }\ncontext Depth = 1\ncomponent A { }\n\
                test \"a\" { let view = render A() with { «x» } }";
    let found = own(&at(text));
    assert!(
        found.iter().any(|one| one.starts_with("Pump service")),
        "{found:?}"
    );
    assert!(
        found.iter().any(|one| one.starts_with("Depth context")),
        "{found:?}"
    );
    assert!(!found.iter().any(|one| one.starts_with("A ")), "{found:?}");
}

#[test]
fn a_service_that_a_test_makes() {
    let text = "test \"a\" { let clock = TestClock()\n clock.«x» }\nimport std.test.{TestClock}";
    let found = own(&at(text));
    assert!(
        found.iter().any(|one| one.starts_with("advance func")),
        "{found:?}"
    );
    assert!(
        found.iter().any(|one| one == "now func Instant"),
        "{found:?}"
    );
}

/// The first app is the first one, also for somebody who only looks at the file of the second.
#[test]
fn two_apps() {
    let app = |name: &str| format!("app {name} {{\n  window Main {{ \"Hello\" }}\n}}\n");
    let project = package(&[("a.mos", &app("One")), ("b.mos", &app("Two"))]);
    for (path, wrong) in [("a.mos", &[] as &[&str]), ("b.mos", &["app.duplicate"])] {
        let file = project.find(path).expect("it was added");
        let looked = look(
            &project,
            &Look {
                files: Some(&[file]),
                ..Look::default()
            },
        );
        let found = looked.expect("nobody stops it").checked.diagnostics;
        let codes: Vec<&str> = found.iter().map(|d| d.code).collect();
        assert_eq!(codes, wrong, "{path}");
    }
}

#[test]
fn facts_that_a_spec_can_ask_for() {
    let of = |clause: &str| {
        let text = format!(
            "enum Step {{ case open, case paid(by: string) }}\n\
             component Pay {{\n  property note: string = \"\"\n  state step: Step = .open\n  \
             Text(note)\n  spec {{\n    {clause}\n  }}\n}}"
        );
        own(&at(&text))
    };
    let views = "children fact List<ViewFacts>";
    let whole = of("assert self.«x» > 1px");
    assert_eq!(whole[0], "states fact List<state of Pay>", "{whole:?}");
    for one in [
        views,
        "left fact px",
        "role fact Role?",
        "handles fact",
        "step state Step",
    ] {
        assert!(whole.iter().any(|f| f == one), "no {one} in {whole:?}");
    }
    let view = of("assert forall v in self.children { v.«x» }");
    assert_eq!(view[0], views);
    assert!(
        view.iter().all(|fact| !fact.starts_with("states ")),
        "{view:?}"
    );
    let state = of("assert forall s in self.states { s.«x» }");
    assert_eq!(
        state,
        [
            "note fact string",
            "step fact Step",
            "reaches fact",
            "handles fact"
        ]
    );
    let turn = of("assert forall t in self.transitions { t.«x» }");
    let start = &turn[..3];
    assert_eq!(
        start,
        [
            "from fact state of Pay",
            "to fact state of Pay",
            "event fact string"
        ]
    );

    // From outside comes only the size.
    let given = of("given self.«x» > 1px");
    let facts: Vec<&String> = given.iter().filter(|f| f.contains(" fact ")).collect();
    assert_eq!(facts, ["width fact px", "height fact px"]);
    for clause in ["budget self.«x»", "budget self.«x» <= 2ms"] {
        let measures = of(clause);
        assert_eq!(measures, ["update_time fact", "memory fact"]);
    }

    let cases = [
        "open case { payload: false } Step",
        "paid case { payload: true } Step",
    ];
    assert_eq!(of("assert forall s in self.states { s is «x» }"), cases);
    assert_eq!(of("assert forall s in self.states { s is .«x» }"), cases);
    assert_eq!(
        of("assert forall s in self.states { s.reaches(.«x») }"),
        cases
    );
    let events = of("assert forall v in self.children { v.handles(«x») }");
    assert!(events.contains(&"click fact".to_string()), "{events:?}");
}

#[test]
fn events_that_a_phase_can_handle() {
    let looked = at(
        "gesture Hold {\n  when idle {\n    on pointer_down => go held\n    on «x»\n  }\n  \
                     when held { on pointer_up => go idle }\n}",
    );
    let call = looked.here.call.as_ref().expect("the phase");
    let events = call.events.iter();
    let events: Vec<(&str, bool)> = events.map(|e| (e.name.as_str(), e.is_given)).collect();
    assert_eq!(events.len(), 7, "{events:?}");
    assert!(events.contains(&("pointer_down", true)), "{events:?}");
    assert!(events.contains(&("pointer_up", false)), "{events:?}");
    let has_own = |e: &mosaic_check::Parameter| e.definition.is_some();
    assert!(call.events.iter().all(has_own));
    assert!(call.params.is_empty());
}
