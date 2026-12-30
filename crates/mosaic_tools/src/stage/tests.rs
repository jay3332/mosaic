//! Stages on small programs in memory.

use mosaic_abi::NodeKind;
use mosaic_interp::tools::Action;
use mosaic_live::Spot;
use mosaic_syntax::ast::ItemKind;

use super::*;
use crate::style::Style;
use crate::testing::TestFolder;

/// A program of one file or several, each beginning with `# path`.
fn workspace(files: &[(&str, &str)]) -> Workspace {
    let mut workspace = Workspace::in_memory("small");
    workspace.set_modules(files);
    workspace
}

#[track_caller]
fn open_one(workspace: &Workspace, what: &str, settings: &[(&str, &str)]) -> Stage {
    let subject = Subject::find(workspace, what).unwrap();
    let around = Surroundings::read(settings.iter().copied()).unwrap();
    match Stage::open(workspace, &subject, &around[0]) {
        Ok(stage) => stage,
        Err(refusal) => panic!("{}", refusal.answer(workspace).text(Style::default())),
    }
}

#[track_caller]
fn refused(workspace: &Workspace, what: &str, settings: &[(&str, &str)]) -> String {
    let around = Surroundings::read(settings.iter().copied()).unwrap();
    let refusal = match Subject::find(workspace, what) {
        Ok(subject) => match Stage::open(workspace, &subject, &around[0]) {
            Ok(_) => panic!("nothing is wrong with {what}"),
            Err(refusal) => refusal,
        },
        Err(failure) => failure.into(),
    };
    refusal.answer(workspace).text(Style::default())
}

/// The tree without places and sizes.
fn words(stage: &mut Stage) -> String {
    let lines = stage.tree().lines.into_iter().map(|line| {
        let view = mosaic_scene::Line {
            place: mosaic_scene::Place::Inline,
            ..line.view
        };
        view.to_string().trim().to_owned()
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn click() -> Action {
    Action::parse_all("click button").unwrap().remove(0)
}

const CARDS: &str = "\
export component Card1 {
  property title: string
  Text(title)
}
component Card2 { Text(\"two\") }
component Box1<T: Describable> {
  property value: T
  Text(\"$value\")
}
";

#[test]
fn what_is_shown() {
    let small = workspace(&[
        ("cards.mos", CARDS),
        ("one.mos", "component One { Text(\"one\") }\n"),
    ]);
    let find = |what: &str| Subject::find(&small, what).unwrap().to_string();
    assert_eq!(find("Card2"), "Card2");
    assert_eq!(find("cards.mos:Card2"), "Card2");
    // The only one that is exported.
    assert_eq!(find("cards.mos"), "Card1");
    assert_eq!(find("one.mos"), "One");
    // Of the library.
    assert_eq!(find("Button"), "Button");
    let text = refused(&small, "Card3", &[]);
    assert!(
        text.contains("no component `Card3`") && text.contains("Is it `Card1`?"),
        "{text}"
    );
    let text = refused(&small, "Box1", &[]);
    assert!(
        text.contains("`Box1` has type parameters")
            && text.contains("Make a component that uses it"),
        "{text}"
    );
    let text = refused(&small, "other.mos", &[]);
    assert!(text.contains("no file `other.mos`"), "{text}");
    let text = refused(&small, "/one", &[]);
    assert!(text.contains("no `app`"), "{text}");

    // Whoever makes a mistake in the only component wants to hear of the mistake.
    for (broken, code) in [
        ("component {\n  Text(\"one\")\n}\n", "syntax."),
        ("Text(\"one\")\n", "syntax."),
    ] {
        let text = refused(&workspace(&[("one.mos", broken)]), "one.mos", &[]);
        assert!(text.contains(code) && text.contains("one.mos:1:"), "{text}");
    }
    let nothing = workspace(&[
        ("one.mos", ""),
        ("box.mos", "component Box1<T> { Row() }\n"),
    ]);
    let text = refused(&nothing, "one.mos", &[]);
    assert!(
        text.contains("no component to show") && text.contains("component App {"),
        "{text}"
    );
    let text = refused(&nothing, "box.mos", &[]);
    assert!(text.contains("has type parameters"), "{text}");
}

#[test]
fn what_is_shown_after_a_change() {
    let app = "app A { window Main() { One() } }\n";
    let one = "export component One { Text(\"one\") }\n";
    let two = "export component Two { Text(\"two\") }\n";
    let both = format!("{app}{one}");
    let mut small = workspace(&[("a.mos", &both)]);
    let whole = Subject::of_package(&small).unwrap();
    let named = Subject::find(&small, "One").unwrap();
    assert_eq!(whole, Subject::App(None));
    small.set_modules(&[("a.mos", one)]);
    assert_eq!(whole.after_change(&small, None).unwrap(), named);
    small.set_modules(&[("a.mos", two)]);
    let now = whole.after_change(&small, None).unwrap();
    assert_eq!(now.to_string(), "Two");
    // Somebody has named this one, so nothing takes its place.
    assert_eq!(named.after_change(&small, Some("One")).unwrap(), named);
    let several = "component One { Row() }\ncomponent Two { Row() }\n";
    small.set_modules(&[("a.mos", several)]);
    let failure = whole.after_change(&small, None).unwrap_err();
    assert!(failure.message.contains("no `app`"), "{failure:?}");
}

const APP: &str = "\
app Places {
  route \"/\" => First()
  route \"/note/:id\" => Note(id: route.id)
  route \"/files/*rest\" => Note(id: route.rest)
  window Main(title: \"Places\", width: 300px, height: 200px) { Router() }
}
component First { Text(\"first\") }
component Note {
  property id: string
  Text(\"note $id\")
}
";

#[test]
fn addresses() {
    let app = workspace(&[("main.mos", APP)]);
    let mut first =
        Stage::of(Play::new(&app, &Subject::App(None), &Surroundings::default()).unwrap()).unwrap();
    assert_eq!(words(&mut first), "First \"first\"");
    assert_eq!(first.name(), "Places");
    assert_eq!(
        first.session().scene().window_size(),
        Size::new(300.0, 200.0)
    );
    let mut note = open_one(&app, "/note/7", &[]);
    assert_eq!(words(&mut note), "Note \"note 7\"");
    assert_eq!(note.name(), "Places /note/7");
    assert_eq!(
        words(&mut open_one(&app, "/files/a/b.txt", &[])),
        "Note \"note a/b.txt\""
    );
    let text = refused(&app, "/not/7", &[]);
    assert!(
        text.contains("no route of small fits `/not/7`") && text.contains("`/note/:id`"),
        "{text}"
    );
}

#[test]
fn errors_elsewhere_do_not_matter() {
    let files = [
        ("good.mos", "export component Good { Text(\"good\") }\n"),
        (
            "bad.mos",
            "import good\nexport component Bad { Text(1 + \"\") }\n",
        ),
        (
            "uses_bad.mos",
            "import bad\ncomponent UsesBad { bad.Bad() }\n",
        ),
    ];
    let mut small = workspace(&files);
    let mut good = open_one(&small, "Good", &[]);
    assert_eq!(words(&mut good), "Text \"good\"");
    assert_eq!(good.notes().left_out, ["bad.mos", "uses_bad.mos"]);
    for what in ["Bad", "UsesBad"] {
        let text = refused(&small, what, &[]);
        assert!(
            text.starts_with("error[") && text.contains("--> bad.mos:2:"),
            "{text}"
        );
    }
    // What stands before an edit is as good as new after it.
    small.set_modules(&[
        files[0],
        ("bad.mos", "export component Bad { Text(\"fine\") }\n"),
        files[2],
    ]);
    assert!(open_one(&small, "UsesBad", &[]).notes().left_out.is_empty());
}

/// What is wrong in `dishes.json` is wrong with the module that reads it, and with those that import this one.
#[test]
fn errors_in_files_with_data_belong_to_who_reads_them() {
    let folder = TestFolder::package("export component Good { Text(\"good\") }\n");
    folder.write(
        "src/dishes.mos",
        "export struct Dish { name: string }\nexport const dishes: List<Dish> = asset.value(\"dishes.json\")\n",
    );
    folder.write(
        "src/shelf.mos",
        "import dishes.{dishes}\nexport component Shelf { Column { for dish in dishes key dish.name { Text(dish.name) } } }\n",
    );
    folder.write("dishes.json", "[{ \"nome\": \"Rice\" }]");
    let mut workspace = Workspace::open(folder.path()).unwrap();
    let mut good = open_one(&workspace, "Good", &[]);
    assert_eq!(words(&mut good), "Text \"good\"");
    let left_out = good.notes().left_out;
    assert!(
        left_out.len() == 2
            && left_out[0].ends_with("dishes.mos")
            && left_out[1].ends_with("shelf.mos"),
        "{left_out:?}"
    );
    // The same mistake can belong to several modules.
    folder.write(
        "src/tables.mos",
        "import dishes.{Dish}\nexport const tables: List<Dish> = asset.value(\"dishes.json\")\n",
    );
    folder.write(
        "src/again.mos",
        "export struct Dish { name: string }\nexport const again: List<Dish> = asset.value(\"dishes.json\")\n",
    );
    assert!(workspace.refresh().unwrap());
    let left_out = open_one(&workspace, "Good", &[]).notes().left_out;
    assert_eq!(left_out.len(), 4, "{left_out:?}");

    folder.write("dishes.json", "[{ \"name\": \"Rice\" }]");
    assert!(workspace.refresh().unwrap(), "only a stage has checked it");
    let mut shelf = open_one(&workspace, "Shelf", &[]);
    assert!(words(&mut shelf).contains("Text \"Rice\""));

    folder.write("dishes.json", "[{ \"nome\": \"Bread\" }]");
    assert!(workspace.refresh().unwrap());
    let text = refused(&workspace, "Shelf", &[]);
    assert!(
        text.starts_with("error[asset.content]") && text.contains("dishes.json:1:4"),
        "{text}"
    );
}

#[test]
fn stops_have_a_place() {
    let small = workspace(&[(
        "main.mos",
        "\
component Endless {
  state n = 0
  Button(\"Go\", on click { while n >= 0 { n = (n + 1) % 100 } })
}
component Wrong {
  property list: List<int>
  computed all = 10 / (list.count - 1)
  Text(\"$all\")
}
import std.ui.{Button}
",
    )]);
    let mut wrong = open_one(&small, "Wrong", &[("props", "{\"list\": [1]}")]);
    let stop = wrong.stop().unwrap();
    let place = stop.place.as_ref().map(ToString::to_string);
    assert_eq!(place.as_deref(), Some("main.mos:7:18"), "{stop:?}");
    assert_eq!(wrong.notes().exit(), crate::Exit::Problem);

    let mut endless = open_one(&small, "Endless", &[]);
    assert!(endless.stop().is_none());
    let _ = endless.session().act(&click());
    let stop = endless.stop().unwrap();
    assert_eq!(stop.code, "program.interrupted");
    assert!(stop.message.contains("doesn't end"), "{}", stop.message);
    assert_eq!(stop.place.unwrap().from.0, 3);
}

#[test]
fn a_scroll_says_how_to_move_it() {
    let small = workspace(&[(
        "main.mos",
        "\
component Long {
  Scroll {
    Column {
      Text(\"Twice\")
      Text(\"Twice\")
      Text(\"Once\")
      Box(height: 2000px)
    }
  }
}
",
    )]);
    let mut stage = open_one(&small, "Long", &[("size", "300x200")]);
    let tree = stage.tree().to_string();
    assert!(tree.contains("with `scroll \"Once\" 300`"), "{tree}");
    let after = [("size", "300x200"), ("after", "scroll \"Once\" 300")];
    let tree = open_one(&small, "Long", &after).tree().to_string();
    assert!(tree.contains("scrolled 300 of"), "{tree}");
}

#[test]
fn one_of_several_views_has_a_number() {
    let small = workspace(&[(
        "main.mos",
        "\
component Twice {
  state n = 0
  Column {
    Button(\"Save\", on click => n = 1)
    Button(\"Save\", on click => n = 2)
    Text(\"$n\")
  }
}\nimport std.ui.{Button}
",
    )]);
    let text = refused(&small, "Twice", &[("after", "click button \"Save\"")]);
    assert!(text.contains("there are 2 views where one"), "{text}");
    assert!(text.contains("`button \"Save\" 2`"), "{text}");
    let mut stage = open_one(&small, "Twice", &[("after", "click button \"Save\" 2")]);
    assert!(words(&mut stage).contains("\"2\""), "{}", words(&mut stage));
}

const PEOPLE: &str = "\
export struct Person { name: string, age: int }
export component Row1 {
  property person: Person
  property note: string
  property open: bool = false
  Text(\"${person.name}, $note, $open\")
}
";

#[test]
fn services_that_nothing_provides_are_those_that_are_used() {
    let small = workspace(&[(
        "main.mos",
        "\
import std.sockets.{Socket, socket}
export component Room {
  consume socket
  Text(\"${socket.connected}\")
}
export component Page {
  provide socket = Socket(\"wss://a.example\") { Room() }
}
export component Other { Text(\"other\") }
",
    )]);
    let open = |name: &str| {
        let subject = Subject::find(&small, name).unwrap();
        let play = Play::new(&small, &subject, &Surroundings::default());
        let play = play
            .unwrap_or_else(|refusal| panic!("{}", refusal.answer(&small).text(Style::default())));
        play.open_services().to_vec()
    };
    // `Socket` needs an address, so it isn't the first one.
    let socket = (
        "socket".to_owned(),
        vec!["TestSocket".to_owned(), "Socket".to_owned()],
    );
    assert_eq!(open("Room"), [socket]);
    assert_eq!(open("Other"), []);
    let shown = words(&mut open_one(
        &small,
        "Room",
        &[("with", "socket=TestSocket")],
    ));
    assert!(shown.contains("true"), "{shown}");
}

#[test]
fn a_context_that_nothing_provides_is_made_up() {
    let small = workspace(&[(
        "main.mos",
        "\
context owner: string
context limit: int
context usual: string = \"usual\"
export component Show {
  consume owner, usual
  Text(\"$owner, $usual\")
}
export component Around {
  provide owner = \"Kim\" { Show() }
}
",
    )]);
    let mut stage = open_one(&small, "Show", &[]);
    assert!(stage.stop().is_none(), "{:?}", stage.stop());
    let made_up = stage.notes().made_up;
    // `limit` isn't read, and `usual` has a value of its own.
    assert_eq!(made_up.len(), 1, "{made_up:?}");
    assert_eq!(made_up[0].0, "owner");
    let shown = words(&mut stage);
    assert!(shown.contains(", usual"), "{shown}");
    let mut around = open_one(&small, "Around", &[]);
    assert!(around.notes().made_up.is_empty());
    assert!(words(&mut around).contains("Kim, usual"));
}

#[test]
fn what_nobody_gives_is_made_up() {
    let small = workspace(&[("main.mos", PEOPLE)]);
    let mut stage = open_one(&small, "Row1", &[("props", "{\"note\": \"hi\"}")]);
    let made_up = stage.notes().made_up;
    assert_eq!(made_up.len(), 1, "{made_up:?}");
    assert_eq!(made_up[0].0, "person");
    assert!(
        made_up[0].1.starts_with("Person(name: \"Ana de Vries\""),
        "{made_up:?}"
    );
    assert!(
        words(&mut stage).contains("Ana de Vries, hi, false"),
        "{}",
        words(&mut stage)
    );
    let mut again = open_one(&small, "Row1", &[("props", "{\"note\": \"hi\"}")]);
    assert_eq!(again.notes().made_up, made_up);
    let text = refused(&small, "Row1", &[("props", "{\"nte\": 1}")]);
    assert!(text.contains("nte") && text.contains("note"), "{text}");
    let text = refused(&small, "Row1", &[("props", "{\"note\": 1}")]);
    assert!(text.contains("note"), "{text}");
}

const LETTERS: &str = "\
export component Letters {
  consume http
  async computed letters = http.get(\"https://example.com/letters\")
  match letters {
    case loading => Text(\"waiting\")
    case failed(_) => Text(\"failed\")
    case ready(answer) => Text(\"there: ${answer.status}\")
  }
}
service Fine for http {
  async func send(request: Request) -> Result<Response, HttpError> =
    .ok(Response(status: 200, body: .text(\"[]\")))
}
import std.http.{HttpError, Request, Response}
";

#[test]
fn nothing_gets_out() {
    let small = workspace(&[("main.mos", LETTERS)]);
    let mut stage = open_one(&small, "Letters", &[]);
    assert!(
        words(&mut stage).contains("waiting"),
        "{}",
        words(&mut stage)
    );
    assert_eq!(stage.unanswered(), ["GET https://example.com/letters"]);
    let mut fine = open_one(&small, "Letters", &[("with", "http=Fine")]);
    assert!(
        words(&mut fine).contains("there: 200"),
        "{}",
        words(&mut fine)
    );
    let text = refused(&small, "Letters", &[("with", "http=Fin")]);
    assert!(
        text.contains("nothing called `Fin`") && text.contains("`Fine`"),
        "{text}"
    );
    let text = refused(&small, "Letters", &[("with", "htp=Fine")]);
    assert!(
        text.contains("no service `htp`") && text.contains("`http`"),
        "{text}"
    );
    // A program gives such a value in a test, where it writes the service itself. Here nothing does.
    let given = LETTERS.replace("for http {\n", "for http {\n  property status: int\n");
    let small = workspace(&[("main.mos", &given)]);
    let text = refused(&small, "Letters", &[("with", "http=Fine")]);
    assert!(
        text.contains("gives it a value for `status`, a `int`"),
        "{text}"
    );
    let given = given.replace("status: int\n", "status: int = 200\n");
    let small = workspace(&[("main.mos", &given)]);
    let mut fine = open_one(&small, "Letters", &[("with", "http=Fine")]);
    assert!(
        words(&mut fine).contains("there: 200"),
        "{}",
        words(&mut fine)
    );
}

/// A problem is where the view is written, also if it is the outermost one of its component. One of the library is where it is used.
#[test]
fn problems_are_told_where_they_are_written() {
    // With numbers in these places, the checker says it already.
    let source = "\
app Small {
  window Main { Shown() }
}
component Shown {
  property height: px = 8px
  Column(width: .fill, height: .fill) {
    Around()
    Button(on click => {}, height: self.height, min_height: 8px, pad: 0px) { \"Go\" }
  }
}
component Around {
  property size: px = 9px
  Box(
    width: size,
    height: size,
    label: \"Mark\",
    role: .button,
    on click => {},
  )
}
import std.ui.{Button}
";
    let small = workspace(&[("main.mos", source)]);
    for what in ["main.mos", "Shown"] {
        let mut stage = open_one(&small, what, &[]);
        let said = stage.notes().problems_text(Style::default());
        let small: Vec<&str> = said.lines().filter(|line| line.contains("small")).collect();
        assert_eq!(small.len(), 2, "{said}");
        assert!(small[0].ends_with("main.mos:13:3"), "{said}");
        assert!(small[1].ends_with("main.mos:8:5"), "{said}");
    }
}

/// What a program for the command line shows is in a terminal, where everything is on whole cells.
#[test]
fn a_terminal_has_no_small_controls() {
    let source = "\
import std.cli.{cli}
app Small {
  run = main
}
async func main(args: List<string>) -> int needs { cli } {
  await cli.show<bool>(answer => Shown())
  return 0
}
component Shown {
  state name = \"\"
  Column {
    TextField(\"Name\", value: bind name)
    ListRow(title: \"Ada\", on click => {})
  }
}
import std.ui.{ListRow, TextField}
";
    let small = workspace(&[("main.mos", source)]);
    let mut stage = open_one(&small, "Shown", &[]);
    assert_eq!(
        stage.notes().problems_text(Style::default()),
        "problems: none\n"
    );
}

/// A program that is only made for terminals is seen as it is there. Any other is if somebody wants that.
#[test]
fn a_program_for_terminals_is_shown_in_cells() {
    let shown = "\
export component Shown {
  Column(pad: 16px) {
    Text(\"four\")
    Text(\"日本\")
  }
}
";
    let app = "app Small {\n  targets { terminal }\n  window Main { Shown() }\n}\n";
    let only_there = workspace(&[("main.mos", &format!("{app}{shown}"))]);
    let anywhere = workspace(&[("main.mos", shown)]);
    let texts = |stage: &mut Stage| -> Vec<(f32, f32, f32, f32)> {
        let lines = stage.tree().lines.into_iter();
        let texts = lines.filter(|line| line.view.name.as_str() == "Text");
        let places = texts.map(|line| match line.view.place {
            mosaic_scene::Place::At(at, size) => (at.x, at.y, size.width, size.height),
            _ => panic!("a text has a place"),
        });
        places.collect()
    };
    let cells = [(16.0, 16.0, 608.0, 16.0), (16.0, 32.0, 608.0, 16.0)];
    let mut all = [
        open_one(&only_there, "Shown", &[]),
        open_one(&anywhere, "Shown", &[("terminal", "")]),
    ];
    for stage in &mut all {
        assert_eq!(texts(stage), cells);
        assert_eq!(stage.size(), (640.0, 64.0));
        let picture = stage.picture(2.0, None);
        assert_eq!((picture.width(), picture.height()), (1280, 128));
        // Something is in the first and the last of the cells with letters, and nothing is beside them.
        let has_ink = |column: i32, row: i32| {
            let (left, top) = (column * 16, row * 32);
            let pixels = (0..16 * 32).map(|at| picture.get(left + at % 16, top + at / 16));
            pixels.filter(|pixel| *pixel != picture.get(0, 0)).count() > 0
        };
        assert!(has_ink(2, 1) && has_ink(5, 1));
        assert!(!has_ink(1, 1) && !has_ink(6, 1) && !has_ink(0, 3));
    }
    assert_eq!(
        open_one(&only_there, "main.mos", &[]).size(),
        (640.0, 384.0)
    );
    assert_ne!(texts(&mut open_one(&anywhere, "Shown", &[])), cells);
}

/// Nobody can change a line of the library, but the one that uses it.
#[test]
fn problems_inside_the_library_are_told_where_it_is_used() {
    let source = "\
export component A {
  state name = \"\"
  Column(background: #404040) {
    Around { TextField(label: \"Name\", value: bind name) }
  }
}
component Around {
  property children: View
  Column { children }
}\nimport std.ui.{TextField}
";
    let small = workspace(&[("main.mos", source)]);
    let mut stage = open_one(&small, "A", &[]);
    let said = stage.notes().problems_text(Style::default());
    assert!(said.contains("contrast"), "{said}");
    assert!(said.contains("main.mos:4:14"), "{said}");
    assert!(!said.contains("std/"), "{said}");
}

/// What is under a calendar looks as before when that is closed.
#[test]
fn nothing_is_wrong_with_what_is_covered() {
    let source = "\
export component A {
  state name = \"\"
  state day: Date? = Date(2026, 12, 25)
  Column(pad: space.xl, gap: space.md) {
    DateField(label: \"Day\", value: bind day)
    TextField(label: \"Name\", value: bind name)
    Checkbox(label: \"Agreed\", value: true, on change(_) {})
  }
}\nimport std.time.{Date}\nimport std.ui.{Checkbox, DateField, TextField}
";
    let small = workspace(&[("main.mos", source)]);
    let mut stage = open_one(&small, "A", &[]);
    for action in Action::parse_all("click button \"Day\"").unwrap() {
        stage.session().act(&action).unwrap();
    }
    assert!(words(&mut stage).contains("December"));
    let said = stage.notes().problems_text(Style::default());
    assert_eq!(said, "problems: none\n");
}

#[test]
fn a_number_in_two_lines_is_a_problem() {
    let source = "\
export component A {
  Column(width: 120px) {
    Text(\"€99,999.99\")
  }
}
";
    let small = workspace(&[("main.mos", source)]);
    let mut usual = open_one(&small, "A", &[]);
    let said = usual.notes().problems_text(Style::default());
    assert!(!said.contains("broken word"), "{said}");
    let mut large = open_one(&small, "A", &[("text-scale", "2")]);
    let said = large.notes().problems_text(Style::default());
    assert!(said.contains("broken word"), "{said}");
    assert!(said.contains("main.mos:3:5"), "{said}");
}

#[test]
fn what_is_around() {
    let source = "\
export component A {
  consume clock
  state start = clock.now().ms
  Column {
    Text(\"$start\")
    Text(if look.dark { \"dark\" } else { \"light\" })
    Row {
      Text(\"a\")
      Text(\"b\")
    }
  }
}
";
    let small = workspace(&[("main.mos", source)]);
    let mut usual = open_one(&small, "A", &[]);
    assert!(words(&mut usual).contains("light"), "{}", words(&mut usual));
    let mut dark = open_one(&small, "A", &[("dark", "")]);
    let light = |stage: &mut Stage| stage.session().picture().get(389, 1) & 0xff;
    assert!(light(&mut usual) > 200 && light(&mut dark) < 60);
    let mut old = open_one(&small, "A", &[("theme", "TerminalTheme"), ("dark", "")]);
    assert!(light(&mut old) < 60);
    assert!(words(&mut dark).contains("dark"), "{}", words(&mut dark));
    let mut large = open_one(&small, "A", &[("text-scale", "2")]);
    let height = |stage: &mut Stage| match stage.tree().lines[1].view.place {
        mosaic_scene::Place::At(_, size) => size.height,
        _ => panic!(),
    };
    assert!(
        height(&mut large) > 1.8 * height(&mut usual),
        "{} and {}",
        height(&mut large),
        height(&mut usual)
    );
    let left = |stage: &mut Stage| match stage.tree().lines.last().unwrap().view.place {
        mosaic_scene::Place::At(at, _) => at.x,
        _ => panic!(),
    };
    let mut mirrored = open_one(&small, "A", &[("rtl", "")]);
    assert!(left(&mut mirrored) > 300.0 && left(&mut usual) < 100.0);
    // It has no Arabic, so it is in English for everybody.
    let mut arabic = open_one(&small, "A", &[("locale", "ar")]);
    assert_eq!(left(&mut arabic), left(&mut usual));
    let mut later = open_one(&small, "A", &[("time", "2030-01-02T03:04")]);
    assert_ne!(words(&mut later), words(&mut usual));
    let text = refused(&small, "A", &[("theme", "Nothing")]);
    assert!(text.contains("no theme `Nothing`"), "{text}");
}

#[test]
fn one_check_is_enough_for_many() {
    let mut small = workspace(&[("cards.mos", CARDS), ("main.mos", PEOPLE)]);
    for what in ["Card1", "Card2", "Row1"] {
        for dark in ["", "both"] {
            open_one(&small, what, &[("dark", dark), ("size", "200x100")]);
        }
    }
    assert_eq!(small.scripts().borrow().len(), 1);
    small.set_modules(&[("cards.mos", CARDS)]);
    assert_eq!(small.scripts().borrow().len(), 0);
}

#[test]
fn state_stays_after_an_edit() {
    let source = |word: &str| {
        format!(
            "component Count {{ state n = 0\n  Button(\"{word} $n\", on click {{ n += 1 }})\n}}\nimport std.ui.{{Button}}\n"
        )
    };
    let mut small = workspace(&[("main.mos", &source("Clicked"))]);
    let mut stage = open_one(&small, "Count", &[]);
    stage.session().act(&click()).unwrap();
    assert!(
        words(&mut stage).contains("Clicked 1"),
        "{}",
        words(&mut stage)
    );
    small.set_modules(&[("main.mos", &source("Pressed"))]);
    stage.reload(&small).unwrap();
    assert!(
        words(&mut stage).contains("Pressed 1"),
        "{}",
        words(&mut stage)
    );
    small.set_modules(&[("main.mos", "component Count { Text(1 + \"\") }")]);
    assert!(matches!(stage.reload(&small), Err(Refusal::Errors(_))));
    assert!(
        words(&mut stage).contains("Pressed 1"),
        "{}",
        words(&mut stage)
    );
}

/// A component around the current route shows it, also by itself.
#[test]
fn a_frame_around_routes() {
    let small = workspace(&[(
        "main.mos",
        "\
app A {
  route \"/\" => Home()
  window Main() { Frame() }
}
component Home { Text(\"home\") }
component Frame { Column { Text(\"around\"); Router() } }
",
    )]);
    let mut stage = open_one(&small, "Frame", &[]);
    assert_eq!(words(&mut stage), "Column\nText \"around\"\nHome \"home\"");
    let stage = open_one(&small, "Home", &[]);
    assert_eq!(stage.play().program.app.as_ref().unwrap().routes.len(), 0);
}

/// A window that nobody gave a height is as high as what is in it, also after an edit, but never too high for a picture.
#[test]
fn as_high_as_needed() {
    let source = |high: &str| format!("component Tall {{ Column {{ Box(height: {high}) }} }}\n");
    let mut small = workspace(&[("main.mos", &source("100px"))]);
    let mut stage = open_one(&small, "Tall", &[]);
    let high = |stage: &mut Stage| stage.session().scene().window_size().height;
    assert_eq!(high(&mut stage), 100.0);
    small.set_modules(&[("main.mos", &source("40px"))]);
    stage.reload(&small).unwrap();
    assert_eq!(high(&mut stage), 40.0);
    small.set_modules(&[("main.mos", &source("1000000px"))]);
    stage.reload(&small).unwrap();
    assert_eq!(high(&mut stage), MOST);
    let mut twice = open_one(&small, "Tall", &[("scale", "2")]);
    assert_eq!(high(&mut twice), MOST / 2.0);
}

/// Long lists are short as text, and whole for programs.
#[test]
fn long_lists_are_short() {
    let small = workspace(&[(
        "main.mos",
        "\
component Rows {
  property last: int
  Column { for i in 1..last key i { Row { Text(\"row $i\"); Text(\"$i\") } } }
}
component Cell { Row(role: .cell, label: \"A1, 3\") { Text(\"3\") } }
component Nothing { if false { Text(\"a\") } }
",
    )]);
    let of = |last: &str| {
        open_one(
            &small,
            "Rows",
            &[("props", &format!("{{\"last\": {last}}}"))],
        )
        .tree()
    };
    let long = of("500");
    let text = long.to_string();
    assert_eq!(text.matches("Text \"row").count(), 20, "{text}");
    assert!(text.contains("… 480 more like this to 0,"), "{text}");
    assert_eq!(long.lines.len(), 1501);
    // A few more are no longer than saying so.
    let text = of("30").to_string();
    assert_eq!(text.matches("Text \"row").count(), 30, "{text}");
    // A cell and what is written in it are one line.
    let cell = words(&mut open_one(&small, "Cell", &[]));
    assert_eq!(cell, "Row cell \"A1, 3\" text \"3\"");
    let nothing = Subject::find(&small, "Nothing").unwrap();
    let seen = Seen::look(&small, &nothing, &[Surroundings::default()]).unwrap();
    let text = seen.text(Style::default());
    assert_eq!(
        text,
        "Nothing 390x844\n  nothing is shown\nproblems: none\n"
    );
}

/// Whoever looks sees them all, each as large as the `app` says.
#[test]
fn windows_that_nobody_has_opened_yet() {
    let app = "\
app Two {
  window Main(width: 600px, height: 400px) { Home() }
  window Side(width: 300px, height: 200px) { Text(\"beside\") }
}
component Home {
  consume window
  Button(\"Open\", on click => window.open(.side))
}
import std.ui.{Button}
";
    let small = workspace(&[("app.mos", app)]);
    let subject = Subject::of_package(&small).unwrap();
    let sizes = |around: Surroundings| -> Vec<Size> {
        let play = Play::new(&small, &subject, &around).unwrap();
        let mut stage = Stage::to_look_at(play).unwrap();
        let windows = stage.windows().into_iter();
        let sizes = windows.map(|window| {
            stage.session().use_window(window);
            stage.session().scene().window_size()
        });
        sizes.collect()
    };
    let own = [Size::new(600.0, 400.0), Size::new(300.0, 200.0)];
    assert_eq!(sizes(Surroundings::default()), own);
    let around = Surroundings {
        size: Some(Extent::PHONE),
        ..Surroundings::default()
    };
    let both = sizes(around);
    assert_eq!(both[0], both[1]);
    assert_eq!(both[0].width, 390.0);
}

/// Checking only what is used of the library must not leave out something that is.
#[test]
fn components_of_the_library_are_whole() {
    let small = Workspace::in_memory("small");
    let project = small.project();
    let mut wrong = Vec::new();
    let mut count = 0;
    for file in project.files().filter(|file| project.is_std(*file)) {
        let path = small.sources().file(file).path.clone();
        for item in &project.parsed(file).module.items {
            let ItemKind::Component(component) = &item.kind else {
                continue;
            };
            if component.is_intrinsic || !component.generics.is_empty() || !item.exported {
                continue;
            }
            // The parts of a `Markdown` get a look with functions, which can't be made up.
            if path.starts_with("std/ui/markdown_") {
                continue;
            }
            let subject = Subject::Component {
                file: path.clone(),
                name: component.name.name.to_string(),
            };
            count += 1;
            match Stage::open(&small, &subject, &Surroundings::default()) {
                Ok(stage) => wrong.extend(
                    stage
                        .stop()
                        .map(|stop| format!("{subject}: {}", stop.message)),
                ),
                Err(refusal) => wrong.push(format!("{subject}: {refusal:?}")),
            }
        }
    }
    assert!(count > 40, "{count}");
    assert_eq!(wrong, Vec::<String>::new());
}

#[test]
fn a_thousand_values_that_need_each_other() {
    let mut source = "component App {\n  state v0 = 1\n  Text(\"$v1000\")\n".to_owned();
    for i in 1..=1000 {
        source += &format!("  computed v{i} = v{} + 1\n", i - 1);
    }
    source += "}\n";
    let look = move || {
        let mut stage = open_one(&workspace(&[("main.mos", &source)]), "App", &[]);
        assert_eq!(stage.stop().map(|stop| stop.message), None);
        let shown = words(&mut stage);
        assert!(shown.contains("1001"), "{shown}");
    };
    // As the command does it.
    let roomy = std::thread::Builder::new().stack_size(128 << 20);
    roomy.spawn(look).unwrap().join().unwrap();
}

/// The optimizer works out what is made of tokens before anybody asks for larger text.
#[test]
fn what_is_made_of_sizes_grows_with_the_text() {
    let source = "component A { Text(\"${control.height} ${control.height + 1px}\") }\nimport std.ui.{Base}\n";
    let small = workspace(&[("main.mos", source)]);
    let mut large = open_one(&small, "A", &[("text-scale", "2")]);
    assert!(
        words(&mut large).contains("72px 73px"),
        "{}",
        words(&mut large)
    );
}

/// An icon that stays small beside large words is hard to see for those who need them.
#[test]
fn icons_and_marks_grow_with_the_text() {
    let source = "\
export component A {
  Column {
    IconButton(icon: .trash, label: \"Usual\", on click {})
    IconButton(use Small, icon: .trash, label: \"Small\", on click {})
    IconButton(use Large, icon: .trash, label: \"Large\", on click {})
    Button(use Small, icon: .trash, on click {}) { \"Small\" }
    Button(icon: .trash, on click {}) { \"Usual\" }
    Button(use Large, icon: .trash, icon_end: .check, on click {}) { \"Large\" }
    MenuButton(label: \"More\", hide_label: true) { MenuItem(text: \"Open\", on click {}) }
    Spinner()
    Badge(\"Paid\", icon: .check)
    Avatar(name: \"\")
    Avatar(name: \"Nora Quist\")
    Checkbox(label: \"Checked\", value: true, on change {})
    Callout(text: \"Saved\", tone: .success)
    TextField(label: \"Mail\", value: \"\", error: \"Missing\", on change {})
    Breadcrumbs(items: [(\"Home\", \"/\"), (\"Trips\", \"/trips\")])
    Steps(titles: [\"Address\", \"Payment\"], current: 1, numbered: true)
    Rating(value: 3, on change {})
    Timeline(label: \"Parcel\", items: [TimelineItem(\"Sent\", icon: .check)])
  }
}\nimport std.ui.{Avatar, Badge, Breadcrumbs, Button, Callout, Checkbox, IconButton, MenuButton, MenuItem, Rating, Spinner, Steps, TextField, Timeline, TimelineItem}
";
    let small = workspace(&[("main.mos", source)]);
    let icons = |stage: &mut Stage| {
        let question = Question {
            look: Some(seen::ALL),
            ..Question::default()
        };
        let views = stage.answer(&question).views;
        let shown = views.iter().filter_map(|view| match view.spot {
            Spot::At([_, _, width, height])
                if view.kind == NodeKind::Icon || view.name == "Avatar" =>
            {
                Some((width, height))
            }
            _ => None,
        });
        shown.collect::<Vec<_>>()
    };
    let size = ("size", "600x3000");
    let usual = icons(&mut open_one(&small, "A", &[size]));
    let large = icons(&mut open_one(&small, "A", &[size, ("text-scale", "2")]));
    assert!(usual.len() > 20, "{usual:?}");
    let twice: Vec<_> = usual.iter().map(|(w, h)| (w * 2.0, h * 2.0)).collect();
    assert_eq!(large, twice);
}
