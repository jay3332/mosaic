//! Which themes are in force while a program runs, beside what [`mosaic_ir::stacks`] says about it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use mosaic_check::{Project, load};
use mosaic_interp::platform::{HttpResponse, Memory};
use mosaic_interp::tools::{Action, Session, Setup};
use mosaic_interp::{Look, Options, Str};
use mosaic_ir::Program;
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::stacks::{Places, Stacks, Window};

/// The program that a project is, as it is before it is optimized. None if it is a library.
fn program(project: &Project) -> Option<Rc<Program>> {
    let checked = mosaic_check::check(project);
    let errors = checked.diagnostics.iter().filter(|d| d.is_error());
    let errors: String = errors
        .map(|d| mosaic_base::render::text(project.sources(), d, false))
        .collect();
    assert!(errors.is_empty(), "{errors}");
    let program = mono_with(checked.program, &MonoOptions::app()).ok()?;
    let has_app = program.app.is_some() || program.comps.iter().any(|comp| comp.name == "App");
    has_app.then(|| Rc::new(program))
}

fn start(program: &Rc<Program>, is_dark: bool) -> Session {
    let look = Look {
        dark: is_dark,
        ..Look::default()
    };
    let setup = Setup {
        look,
        ..Setup::default()
    };
    // Some programs work out a picture in each frame.
    let options = Options {
        step_limit: Some(20_000_000),
        ..Options::default()
    };
    let mut platform = Box::new(Memory::default());
    // The site asks for these. It shows its first page without them, too.
    for name in ["catalog", "first"] {
        let answer = HttpResponse {
            status: 404,
            headers: Vec::new(),
            body: Vec::new(),
            url: Str::default(),
            took: Duration::ZERO,
        };
        let url = format!("https://jay3332.github.io/mosaic/data/{name}.json");
        platform.answer_http("GET", &url, Ok(answer));
    }
    Session::start(program.clone(), platform, setup, options).expect("it starts")
}

/// The names of components with the themes around them, each once.
fn around(session: &Session, stacks: &Stacks) -> BTreeSet<(String, String)> {
    let program = session.program();
    let named = |(comp, pile)| {
        let comp: mosaic_ir::CompId = comp;
        let name = program.comps[comp].name.to_string();
        (name, stacks.name(program, pile))
    };
    session.piles().into_iter().map(named).collect()
}

/// Goes from one control to the next and presses each, so that there is more to see than at the start.
const STEPS: [&str; 24] = {
    let mut steps = ["press tab"; 24];
    let mut i = 1;
    while i < steps.len() {
        steps[i] = if i % 4 == 3 {
            "wait 400ms"
        } else {
            "press enter"
        };
        i += 2;
    }
    steps
};

/// Every `.mos` file in `folder` that is a program, and every package.
fn programs(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("the folder can be read") {
        let path = entry.expect("the entry can be read").path();
        if path.join("mosaic.toml").exists() || path.extension().is_some_and(|e| e == "mos") {
            found.push(path);
        } else if path.is_dir() {
            programs(&path, found);
        }
    }
}

/// What was seen while a program ran.
#[derive(Default)]
struct Seen {
    /// Components under a pile of which the pass knows nothing there.
    wrong: BTreeSet<String>,
    /// Components with a theme of their own around them.
    parts: BTreeSet<(String, String)>,
}

/// Presses what there is to press, and looks after each step which themes are around each component.
fn run(program: &Rc<Program>) -> Seen {
    let stacks = Stacks::of(program);
    let mut seen = Seen::default();
    // What a program for the command line shows is in a terminal.
    let is_terminal = program.app.as_ref().is_some_and(|app| app.is_command);
    for is_dark in [false, true] {
        let window = Window::new(is_terminal, is_dark);
        let places = Places::of(program, &stacks, &[window]);
        let mut session = start(program, is_dark);
        for step in STEPS {
            assert!(!session.piles().is_empty(), "nothing is shown");
            for (comp, pile) in session.piles() {
                let names = || {
                    let comp = program.comps[comp].name.to_string();
                    (comp, stacks.name(program, pile))
                };
                if !places.around(comp).any(|known| known == pile) {
                    let (comp, pile) = names();
                    seen.wrong.insert(format!("{comp} under {pile}"));
                }
                if pile != stacks.window(window) {
                    seen.parts.insert(names());
                }
            }
            let step: Action = step.parse().expect("it is a step");
            if session.act(&step).is_err() || session.stopped().is_some() {
                break;
            }
        }
    }
    seen
}

/// No component is ever under a theme of which the pass knows nothing: a backend would have no values for it. `EXAMPLE=board` runs those
/// whose path has this in it.
#[test]
fn programs_have_only_the_themes_that_are_known() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut paths = vec![root.join("site")];
    programs(&root.join("examples"), &mut paths);
    paths.sort();
    let only = std::env::var("EXAMPLE").unwrap_or_default();
    paths.retain(|path| path.to_string_lossy().contains(&only));
    let (mut wrong, mut count, mut parts) = (String::new(), 0, 0);
    for path in paths {
        let Some(program) = program(&load(&path).project) else {
            continue;
        };
        count += 1;
        let seen = run(&program);
        parts += seen.parts.len();
        for found in seen.wrong {
            wrong += &format!("{}: {found}\n", path.display());
        }
    }
    assert!(wrong.is_empty(), "\n{wrong}");
    let is_enough = count > 30 && parts > 40;
    assert!(
        is_enough || !only.is_empty(),
        "only {count} programs with {parts} parts"
    );
}

/// The same, with a theme at every place that can have one. All of them are seen.
#[test]
fn themes_that_change() {
    const SOURCE: &str = r#"
theme Small { space { md = 2px } }
theme Night: BaseDark { space { md = 3px } }
component A {
  property name: string
  Text(name)
}
component B { Text("b") }
component C { Text("c") }
component D { Text("d") }
component E { Text("e") }
component Framed {
  property children: View
  property foot: View
  property is_on: bool
  Column {
    Row(theme: Night) { children }
    foot
    Row(theme: if is_on { Small } else { none }) { C() }
  }
}
component App {
  state count: int = 0
  Column {
    Button(on click => count += 1) { "more" }
    Framed(foot: B(), is_on: count % 2 == 1) { A("a") }
    for i in 0..<count key i {
      Row(theme: if i % 2 == 0 { Small } else { Night }) { D() }
    }
    if count > 1 {
      Column(theme: if count > 2 { none } else { Night }) {
        E()
        A("b", theme: Small)
      }
    }
  }
}
import std.ui.{BaseDark, Button}
"#;
    let program = program(&Project::single("app.mos", SOURCE)).expect("there is an `App`");
    let seen = run(&program);
    assert_eq!(seen.wrong, BTreeSet::new());
    let parts = seen.parts.into_iter();
    let parts = parts.filter(|(comp, _)| comp.len() == 1);
    let parts: Vec<_> = parts
        .map(|(comp, pile)| format!("{comp}: {pile}"))
        .collect();
    assert_eq!(
        parts.join(", "),
        "A: Night, A: Small, C: Small, D: Night, D: Small, E: Night"
    );
}

/// Themes of parts lie on what is around them. What a theme doesn't say comes from below, also after the program is optimized.
#[test]
fn themes_on_each_other() {
    const SOURCE: &str = r#"
theme Loud: Base { color { accent = #ff0000 } }
theme Roomy: Base { space { md = 40px } }
theme Paper: Base { look { dark = false } }
component Says {
  property name: string
  Text("$name ${space.md} ${if look.dark { "dark" } else { "light" }} ${if color.accent == #ff0000 { "red" } else { "usual" }}")
}
component Framed {
  Column(theme: Roomy) { Says("framed") }
}
component App {
  state is_loud = true
  Column(theme: if is_loud { Loud } else { none }) {
    Column(theme: Roomy) { Says("nested") }
    Column(theme: Roomy) { Column(theme: Loud) { Says("other way") } }
    Column(theme: Base) { Says("moved") }
    Column(theme: Paper) { Column(theme: Roomy) { Says("paper") } }
    Column(theme: BaseDark) { Column(theme: Base.light) { Says("forms") } }
    Framed(theme: Paper)
    Button(on click => is_loud = !is_loud) { "more" }
  }
}
import std.ui.{Base, BaseDark, Button}
"#;
    let program = program(&Project::single("app.mos", SOURCE)).expect("there is an `App`");
    let seen = run(&program);
    assert_eq!(seen.wrong, BTreeSet::new());
    let optimized = Rc::new(opt((*program).clone(), &OptOptions::default()));
    let says = |program: &Rc<Program>, is_dark: bool, is_loud: bool| {
        let mut session = start(program, is_dark);
        if !is_loud {
            let press = "click button more".parse::<Action>().expect("it is a step");
            session.act(&press).expect("it can be pressed");
        }
        let tree = session.tree();
        let names = ["nested", "other way", "moved", "paper", "forms", "framed"];
        names.map(|name| {
            let at = tree.find(&format!("{name} ")).expect("it is there");
            let rest = &tree[at + name.len() + 1..];
            rest.split(['"', '\n']).next().unwrap_or(rest).to_owned()
        })
    };
    let all = [(false, true), (true, true), (false, false), (true, false)];
    let found = all.map(|(is_dark, is_loud)| {
        let found = says(&program, is_dark, is_loud);
        assert_eq!(found, says(&optimized, is_dark, is_loud));
        found.join(", ")
    });
    assert_eq!(
        found,
        [
            "40px light red, 40px light red, 12px light usual, 40px light red, 12px light usual, 40px light red",
            "40px dark red, 40px dark red, 12px dark usual, 40px light red, 12px light usual, 40px light red",
            "40px light usual, 40px light red, 12px light usual, 40px light usual, 12px light usual, 40px light usual",
            "40px dark usual, 40px dark red, 12px dark usual, 40px light usual, 12px light usual, 40px light usual",
        ]
    );
}

/// A program without an app has the dark theme of the library in the dark, as in a browser.
#[test]
fn without_an_app() {
    let source = "component App { Column { Row(theme: Base.dark) { Inner() }; Other() } }\n\
                  component Inner { Text(\"a\") }\ncomponent Other { Text(\"b\") }\nimport std.ui.{Base}";
    let program = program(&Project::single("app.mos", source)).expect("there is an `App`");
    let stacks = Stacks::of(&program);
    let shown = |is_dark| {
        let session = start(&program, is_dark);
        let all = around(&session, &stacks).into_iter();
        let all = all.filter(|(comp, _)| ["App", "Inner", "Other"].contains(&comp.as_str()));
        let all: Vec<_> = all.map(|(comp, pile)| format!("{comp}: {pile}")).collect();
        all.join(", ")
    };
    assert_eq!(shown(false), "App: Plain, Inner: BaseDark, Other: Plain");
    assert_eq!(
        shown(true),
        "App: PlainDark, Inner: BaseDark, Other: PlainDark"
    );
}

/// An app that names one theme for both has it with `look.dark = true` in dark windows, also after the program is optimized.
#[test]
fn one_theme_for_both() {
    let windows = |theme: &str| {
        let source = format!(
            "theme Paper: Base {{ color {{ accent = #0a5f7a }} }}\n\
             theme Night: Base {{ look {{ dark = true }} }}\n\
             app Main {{ theme = {theme}\n dark_theme = {theme}\n window Main {{ App() }} }}\n\
             component App {{ Text(if look.dark {{ \"dark\" }} else {{ \"light\" }}) }}\n\
             import std.ui.{{Base}}"
        );
        let program = program(&Project::single("app.mos", source.as_str())).expect("it is right");
        let optimized = Rc::new(opt((*program).clone(), &OptOptions::default()));
        let shown = |program: &Rc<Program>, is_dark| {
            let tree = start(program, is_dark).tree();
            let words = ["dark", "light"].into_iter();
            words
                .filter(|word| tree.contains(*word))
                .collect::<String>()
        };
        for is_dark in [false, true] {
            assert_eq!(shown(&program, is_dark), shown(&optimized, is_dark));
        }
        let stacks = Stacks::of(&program);
        [false, true].map(|is_dark| {
            let pile = stacks.window(Window::new(false, is_dark));
            let name = stacks.name(&program, pile);
            format!("{name}: {}", shown(&program, is_dark))
        })
    };
    assert_eq!(windows("Paper"), ["Paper: light", "Paper.dark: dark"]);
    assert_eq!(windows("Night"), ["Night: dark", "Night: dark"]);
}
