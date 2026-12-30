//! What `tree`, `render` and `why` answer.

use mosaic_base::base64;
use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::common::{Folder, MANIFEST, answer, call, lines, said};

const CARDS: &str = "\
export component Card {
  property name: string
  property count: int = 1
  \"$name has $count\"
}

export component Low {
  property high: px = 10px
  Button(on click {}, height: high) { \"Save\" }
}

export component Photo {
  Image(image.url(\"https://example.com/a.png\"), label: \"A\", height: 40px)
}

export component Cells {
  Column {
    for i in 0..<900 { \"cell $i\" }
  }
}
import std.ui.{Button}
";

const MAIN: &str = "\
app Small {
  route \"/\" => Page(name: \"start\")
  route \"/users/:id\" => Page(name: route.id)
  window Main(width: 300px, height: 200px) { Router() }
}

component Page {
  property name: string
  \"This is $name\"
}
";

fn package() -> Folder {
    Folder::new(&[
        ("mosaic.toml", MANIFEST),
        ("src/main.mos", MAIN),
        ("src/cards.mos", CARDS),
    ])
}

/// All blocks of an answer: texts as they are, and pictures as their width and height.
fn ask(folder: &Folder, tool: &str, arguments: Json) -> (bool, Vec<String>) {
    let answers = folder.talk(lines(&[call(1, tool, arguments)]));
    let answer = answer(&answers, 1);
    let blocks = answer.at("result.content").and_then(Json::as_arr);
    let blocks = blocks.expect("blocks").iter().map(|block| {
        let get = |name: &str| block.get(name).and_then(Json::as_str);
        if let Some(text) = get("text") {
            return text.to_owned();
        }
        assert_eq!(
            (get("type"), get("mimeType")),
            (Some("image"), Some("image/png"))
        );
        let file = get("data").and_then(base64::decode).expect("Base64");
        assert!(file.starts_with(b"\x89PNG"));
        let number = |at: usize| u32::from_be_bytes(file[at..at + 4].try_into().expect("four"));
        format!("{}x{}", number(16), number(20))
    });
    (said(answer).0, blocks.collect())
}

#[test]
fn shows_as_text() {
    let folder = package();
    let tree = |arguments: Json| {
        let (failed, blocks) = ask(&folder, "tree", arguments);
        assert!(!failed && blocks.len() == 1, "{blocks:?}");
        blocks[0].clone()
    };
    // The app where it starts and at an address, and a component.
    let text = tree(obj! {});
    assert!(
        text.starts_with("Small 300x200\n") && text.contains("\"This is start\""),
        "{text}"
    );
    let text = tree(obj! { "component" => "/users/7" });
    assert!(text.starts_with("Small /users/7 300x200\n"), "{text}");
    assert!(text.contains("\"This is 7\""), "{text}");
    let text = tree(obj! { "component" => "Card" });
    assert!(
        text.contains(" has 1\"") && text.contains("\nmade up: name = "),
        "{text}"
    );
    let text = tree(obj! { "component" => "Low" });
    assert!(text.contains("\nproblems:\n  too small: "), "{text}");
    // Something of the library.
    assert!(tree(obj! { "component" => "Calendar" }).starts_with("Calendar 390x"));
}

#[test]
fn takes_what_is_around() {
    let folder = package();
    let tree = |arguments: Json| ask(&folder, "tree", arguments).1.concat();
    let props = obj! { "name" => "Ana", "count" => 3 };
    // Some models write the text of an object.
    for props in [props.clone(), props.to_string().into()] {
        let text = tree(obj! { "component" => "Card", "props" => props, "size" => "200,100x50" });
        assert_eq!(text.matches("\"Ana has 3\"").count(), 2, "{text}");
        assert!(
            text.starts_with("Card 200x") && text.contains("\n\nCard 100x50\n"),
            "{text}"
        );
        assert!(!text.contains("made up"), "{text}");
    }
    let heading = |arguments: Json| {
        tree(arguments)
            .lines()
            .next()
            .unwrap_or_default()
            .to_owned()
    };
    assert_eq!(
        heading(
            obj! { "size" => "200x100", "dark" => true, "locale" => "de", "text_scale" => 1.5 }
        ),
        "Small 200x100, dark, de, text 1.5x"
    );
    for (dark, count) in [
        (Json::from(false), 0),
        ("false".into(), 0),
        ("true".into(), 1),
        ("both".into(), 1),
    ] {
        let text = tree(obj! { "dark" => dark.clone() });
        assert_eq!(text.matches(", dark").count(), count, "{dark}: {text}");
    }
}

#[test]
fn paints() {
    let folder = package();
    let render = |arguments: Json| ask(&folder, "render", arguments).1;
    let blocks = render(obj! { "size" => "200x100, 120x80", "dark" => "both" });
    let texts: Vec<_> = blocks.iter().step_by(2).collect();
    assert_eq!(
        texts,
        [
            "Small 200x100\nproblems: none",
            "Small 120x80\nproblems: none",
            "Small 200x100, dark\nproblems: none",
            "Small 120x80, dark\nproblems: none",
        ]
    );
    let pictures: Vec<_> = blocks.iter().skip(1).step_by(2).collect();
    assert_eq!(pictures, ["200x100", "120x80", "200x100", "120x80"]);
    let blocks = render(obj! { "component" => "Card", "size" => "100x50", "scale" => 3 });
    assert!(blocks[0].contains("\nmade up: name = "), "{blocks:?}");
    assert_eq!(blocks[1], "300x150");
    // As high as needed.
    let blocks = render(obj! { "component" => "Low", "size" => "100" });
    assert_eq!(blocks[1], "100x10");
    assert!(blocks[0].contains("too small"), "{blocks:?}");
    // A stage doesn't load pictures, and nothing else says so.
    let blocks = render(obj! { "component" => "Photo", "size" => "100" });
    assert!(blocks[0].contains("\nleft empty: pictures"), "{blocks:?}");
}

/// What nobody could look at, or has no room.
#[test]
fn too_much() {
    let folder = package();
    for (arguments, picture, scale) in [
        (obj! { "size" => "4000x1000" }, "2000x500", "\nscale 0.50, "),
        (
            obj! { "size" => "500x1000", "scale" => 4 },
            "1000x2000",
            "\nscale 2.00, ",
        ),
    ] {
        let (_, blocks) = ask(&folder, "render", arguments);
        assert_eq!(blocks[1], picture);
        assert!(blocks[0].contains(scale), "{blocks:?}");
    }
    let sizes = "10,20,30,40,50";
    let (failed, blocks) = ask(
        &folder,
        "render",
        obj! { "size" => sizes, "dark" => "both" },
    );
    assert!(
        failed && blocks[0].starts_with("these are 10 pictures"),
        "{blocks:?}"
    );

    // The problems are at the end of each tree, and have to be seen when there is no room for all of it.
    let sizes: Vec<String> = (100..160).map(|width| width.to_string()).collect();
    let arguments = obj! { "component" => "Cells", "size" => sizes.join(",") };
    let (_, blocks) = ask(&folder, "tree", arguments);
    let text = &blocks[0];
    assert!((30_000..33_000).contains(&text.len()), "{}", text.len());
    let (problems, _) = text.split_once("\n  Column 0,0 ").expect("a tree");
    assert!(problems.starts_with("Cells 100x"), "{problems}");
    assert_eq!(problems.matches("\nproblems:\n  outside: ").count(), 60);
    assert!(
        text.ends_with(" more lines. Ask for less, such as one file or component."),
        "{text}"
    );
}

#[test]
fn says_what_decides() {
    let folder = package();
    let why = |arguments: Json| {
        let (failed, blocks) = ask(&folder, "why", arguments);
        assert_eq!(blocks.len(), 1);
        (failed, blocks[0].clone())
    };
    let button = obj! { "component" => "Low", "view" => "button \"Save\"", "property" => "height" };
    let (failed, text) = why(button);
    assert!(
        !failed && text.starts_with("height of button \"Save\" is "),
        "{text}"
    );
    assert!(
        text.contains("\n  decides  high  ") && text.contains("src/cards.mos:9:31\n"),
        "{text}"
    );
    assert!(text.contains("\nsteps\n  natural  "), "{text}");
    // A line of a file says what to show.
    let line =
        obj! { "path" => "src/cards.mos", "view" => "9:30", "after" => "hover button \"Save\"" };
    let (failed, text) = why(line);
    assert!(!failed && text.contains("\n  decides  high  "), "{text}");
    // The app.
    let (failed, text) = why(obj! { "view" => "\"This is start\"" });
    assert!(
        !failed && text.starts_with("Page \"This is start\"  "),
        "{text}"
    );
    let updates = obj! { "component" => "Low", "updates" => "click button \"Save\"" };
    let (failed, text) = why(updates);
    assert!(!failed && text.contains("  no view was updated"), "{text}");
    for (arguments, expected) in [
        (obj! { "view" => "9" }, "Name it with `path`."),
        (
            obj! { "component" => "Low", "view" => "#save" },
            "nothing has the id `save`",
        ),
        (
            obj! { "component" => "Low", "property" => "heihgt" },
            "Is it `height`?",
        ),
        (
            obj! { "component" => "Low", "size" => "300,400" },
            "Give one `size`",
        ),
        (
            obj! { "component" => "Low", "dark" => "both" },
            "without `both`",
        ),
    ] {
        let (failed, text) = why(arguments);
        assert!(failed && text.contains(expected), "{expected}: {text}");
    }
}

#[test]
fn says_what_is_different() {
    let folder = package();
    let diff = |arguments: Json| {
        let (failed, blocks) = ask(&folder, "diff", arguments);
        assert_eq!(blocks.len(), 1);
        (failed, blocks[0].clone())
    };
    let (failed, text) = diff(obj! {});
    assert!(
        failed && text.contains("isn't in a Git repository"),
        "{text}"
    );
    for words in [
        &["init", "--quiet"][..],
        &["add", "--all"],
        &["commit", "--quiet", "--message", "All"],
    ] {
        let status = std::process::Command::new("git")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(words)
            .current_dir(folder.path())
            .status();
        assert!(status.expect("git").success());
    }
    let cards = folder.read("src/cards.mos");
    folder.write("src/cards.mos", &cards.replace("\"Save\"", "\"Keep\""));
    let (failed, text) = diff(obj! { "since" => "HEAD" });
    assert!(
        !failed && text.contains("button \"Keep\" text \"Save\" → \"Keep\""),
        "{text}"
    );
    let (failed, text) = diff(obj! { "component" => "Low" });
    assert!(
        !failed && text.contains("\n  Low  ") && !text.contains("as before"),
        "{text}"
    );
    let (failed, text) = diff(obj! { "since" => "yesterday" });
    assert!(
        failed && text.contains("there is no commit `yesterday` here"),
        "{text}"
    );
}

#[test]
fn says_why_nothing_is_shown() {
    let folder = package();
    folder.write(
        "src/alone.mos",
        "export component Alone {\n  Column(gap: 8px) { Text(1) }\n}\n",
    );
    // The app doesn't need it.
    let (failed, blocks) = ask(&folder, "tree", obj! {});
    let text = &blocks[0];
    assert!(
        !failed && text.contains("\nleft out for their errors: "),
        "{text}"
    );
    assert!(text.ends_with("src/alone.mos"), "{text}");
    for tool in ["tree", "render", "why"] {
        let refused = |arguments: Json| {
            let (failed, blocks) = ask(&folder, tool, arguments);
            assert!(failed && blocks.len() == 1, "{blocks:?}");
            blocks[0].clone()
        };
        let text = refused(obj! { "component" => "Alone" });
        assert!(text.starts_with("nothing is shown as long as"), "{text}");
        assert!(text.contains("src/alone.mos:2:27 error "), "{text}");
        // Its warning can wait.
        assert!(text.contains("\n\n1 error in small, 3 files"), "{text}");
        for (arguments, expected) in [
            (obj! { "component" => "Crad" }, "Is it `Card`?"),
            (obj! { "component" => "/nowhere" }, "`/users/:id`"),
            (obj! { "path" => "src/cards.mos" }, "several components"),
            (
                obj! { "component" => "Card", "props" => "name" },
                "isn't JSON",
            ),
            (
                obj! { "component" => "Card", "props" => 1 },
                "has to be an object",
            ),
            (
                obj! { "component" => "Card", "props" => obj! { "nam" => "a" } },
                "nam",
            ),
            (obj! { "size" => "big" }, "`390x844`"),
            (obj! { "dark" => "yes" }, "`both`"),
            (obj! { "text_scale" => 100 }, "from 0.5 to 4"),
            (obj! { "with" => "http" }, "http=FakeHttp"),
            (obj! { "locale" => "german" }, "`pt-BR`"),
        ] {
            let text = refused(arguments);
            assert!(text.contains(expected), "{expected}: {text}");
        }
    }
}

/// Each test is a state that can be looked at.
#[test]
fn shows_what_a_test_reaches() {
    let folder = package();
    folder.write(
        "src/cards_test.mos",
        "import cards.{Card}\n\
         test \"two cards\" {\n\
           let small = render Card(name: \"Ana\") at (100px, 50px)\n\
           let large = render Card(name: \"Bo\", count: 2) at (200px, 60px)\n\
         }\n\
         test \"wrong\" {\n\
           let view = render Card(name: \"Cy\") at (100px, 50px)\n\
           expect view.text == \"Cy\"\n\
         }\n",
    );
    let (failed, blocks) = ask(&folder, "tree", obj! { "test" => "two cards" });
    assert!(!failed, "{blocks:?}");
    let text = blocks.concat();
    assert!(
        text.contains("Ana has 1") && text.contains("Bo has 2"),
        "{text}"
    );
    let (_, blocks) = ask(&folder, "render", obj! { "test" => "two cards" });
    let pictures: Vec<_> = blocks.iter().skip(1).step_by(2).collect();
    assert_eq!(pictures, ["100x50", "200x60"]);
    let (_, blocks) = ask(
        &folder,
        "render",
        obj! { "test" => "wrong", "size" => "10,20" },
    );
    assert_eq!(blocks[1..], ["100x50"]);
    assert!(blocks[0].contains("the test fails here"), "{blocks:?}");
    let (failed, blocks) = ask(&folder, "tree", obj! { "test" => "too cards" });
    assert!(
        failed && blocks[0].contains("Is it `two cards`?"),
        "{blocks:?}"
    );
}

/// What is typed into a field for a password is in no answer, whatever the program does with it.
#[test]
fn passwords_are_hidden() {
    let login = "\
export component Login {
  state word = \"\"
  state said = \"\"
  Column {
    TextField(label: \"Password\", value: bind word, input: .password)
    Button(\"Log in\", on click { said = \"Welcome, $word\"; print(said) }, id: \"in\")
    Text(said)
  }
}

test \"logs in\" {
  let view = render Login()
  view.find(.text_field, \"Password\").type(\"hunter2\")
  view.find(.button, \"Log in\").click()
  expect view.text == \"nothing\"
}\nimport std.ui.{Button, TextField}
";
    let folder = package();
    folder.write("src/login.mos", login);
    let after = "type \"Password\" \"hunter2\"; click button \"Log in\"";
    let why = obj! { "component" => "Login", "view" => "#in", "after" => after };
    for (tool, arguments) in [
        ("tree", obj! { "test" => "logs in" }),
        ("render", obj! { "test" => "logs in" }),
        ("why", why),
    ] {
        let (failed, blocks) = ask(&folder, tool, arguments);
        let text = blocks.concat();
        assert!(!failed && !text.contains("hunt"), "{tool}: {text}");
        assert!(tool != "tree" || text.contains("Welcome, •••"), "{text}");
    }
}
