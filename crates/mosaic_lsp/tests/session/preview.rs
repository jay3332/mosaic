//! What a panel beside the source is told: the files as they are in the editor, and which component to show.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::client::{Client, Folder, MANIFEST, cursor, list, position, text};

/// Asks as the panel does it. `have` is the answer that it had before.
fn preview(client: &mut Client, uri: &str, at: &Json, have: Option<&Json>) -> Json {
    let have = have.and_then(|have| have.get("revision").cloned());
    let params = obj! {
        "textDocument" => obj! { "uri" => uri },
        "position" => at.clone(),
        "have" => have.unwrap_or(Json::Null),
    };
    client.request("mosaic/preview", params).expect("an answer")
}

fn paths(answer: &Json) -> Vec<&str> {
    list(answer, "files")
        .iter()
        .map(|file| text(file, "path"))
        .collect()
}

fn gone(answer: &Json) -> Vec<&str> {
    list(answer, "gone")
        .iter()
        .filter_map(Json::as_str)
        .collect()
}

fn component(answer: &Json) -> Option<&str> {
    answer.get("component").and_then(Json::as_str)
}

const CARD: &str = "export component Card { Text(\"card\") }\n";
const MAIN: &str = "import cards.card.{Card}\nexport component Main { Card() }\n";

#[test]
fn only_what_is_different_is_sent() {
    let folder = Folder::package(&[("main.mos", MAIN), ("cards/card.mos", CARD)]);
    folder.write("src/other.mos", "const other = 1\n");
    let mut client = Client::new(&[&folder]);
    let (main, card) = (folder.uri("src/main.mos"), folder.uri("src/cards/card.mos"));
    client.open(&main, MAIN);
    let start = position(MAIN, MAIN.len() - 3);
    let first = preview(&mut client, &main, &start, None);
    assert_eq!(paths(&first), ["cards/card.mos", "main.mos", "other.mos"]);
    assert!(first.get("gone").is_none(), "{first}");
    assert_eq!(text(&first, "package"), "small");
    assert_eq!(component(&first), Some("main.Main"));
    let file = &list(&first, "files")[0];
    assert_eq!((text(file, "uri"), text(file, "text")), (&*card, CARD));

    // Nothing has changed.
    let second = preview(&mut client, &main, &start, Some(&first));
    assert_eq!((paths(&second), gone(&second)), (vec![], vec![]));

    // What is typed counts, saved or not.
    let typed = CARD.replace("\"card\"", "\"cards\"");
    client.open(&card, CARD);
    client.replace(&card, &typed);
    let third = preview(&mut client, &main, &start, Some(&second));
    assert_eq!(paths(&third), ["cards/card.mos"]);
    assert_eq!(text(&list(&third, "files")[0], "text"), typed);

    // A second panel has an older answer, and a third one that nobody knows.
    let late = preview(&mut client, &main, &start, Some(&first));
    assert_eq!(paths(&late), ["cards/card.mos"]);
    let strange = preview(
        &mut client,
        &main,
        &start,
        Some(&obj! { "revision" => 9999 }),
    );
    assert_eq!(paths(&strange).len(), 3);
    assert!(strange.get("gone").is_none(), "{strange}");

    // Closed without saving, it is what it was.
    client.close(&card);
    let fourth = preview(&mut client, &main, &start, Some(&third));
    assert_eq!(text(&list(&fourth, "files")[0], "text"), CARD);
}

#[test]
fn panels_hear_when_files_change_on_the_disk() {
    let folder = Folder::package(&[("main.mos", MAIN), ("cards/card.mos", CARD)]);
    let mut client = Client::new(&[&folder]);
    let main = folder.uri("src/main.mos");
    client.open(&main, MAIN);
    let start = position(MAIN, 0);
    let heard = |client: &Client| {
        let news = Json::from("mosaic/previewChanged");
        let all = client
            .said
            .iter()
            .filter(|said| said.get("method") == Some(&news));
        all.count()
    };
    let changed = |client: &mut Client, path: &str, how: i32| {
        let change = obj! { "uri" => folder.uri(path), "type" => how };
        let params = obj! { "changes" => vec![change] };
        client.notify("workspace/didChangeWatchedFiles", params);
    };
    // Nobody has asked for anything yet.
    folder.write("src/new.mos", "const new = 1\n");
    changed(&mut client, "src/new.mos", 1);
    let first = preview(&mut client, &main, &start, None);
    assert_eq!(heard(&client), 0);

    folder.write("src/newer.mos", "const newer = 1\n");
    fs::remove_file(folder.path().join("src/new.mos")).expect("it is there");
    changed(&mut client, "src/newer.mos", 1);
    changed(&mut client, "src/new.mos", 3);
    client.until("the news", |client| heard(client) > 0);
    let second = preview(&mut client, &main, &start, Some(&first));
    assert_eq!(
        (paths(&second), gone(&second)),
        (vec!["newer.mos"], vec!["new.mos"])
    );

    // One that comes back isn't gone.
    folder.write("src/new.mos", "const new = 2\n");
    changed(&mut client, "src/new.mos", 1);
    let third = preview(&mut client, &main, &start, Some(&second));
    assert_eq!((paths(&third), gone(&third)), (vec!["new.mos"], vec![]));
}

#[test]
fn packages_come_with_those_that_they_need() {
    let folder = Folder::new(&[
        (
            "shop/mosaic.toml",
            "name = \"shop\"\nversion = \"2.0.0\"\n[dependencies]\nthings = { path = \"../widgets\" }\n",
        ),
        (
            "shop/src/main.mos",
            "import things.badge.{Badge}\nexport component Main { Badge(); Image(asset(\"art/logo.png\")); Image(asset(\"none.png\")) }\n",
        ),
        ("shop/art/logo.png", "not really"),
        ("shop/languages/de.toml", "\"a\" = \"b\"\n"),
        (
            "widgets/mosaic.toml",
            "name = \"widgets\"\nversion = \"1.0.0\"\n",
        ),
        (
            "widgets/src/badge.mos",
            "export component Badge { Text(\"a\") }\n",
        ),
    ]);
    let mut client = Client::new(&[&folder]);
    let main = folder.uri("shop/src/main.mos");
    let source = fs::read_to_string(folder.path().join("shop/src/main.mos")).expect("a file");
    client.open(&main, &source);
    let answer = preview(&mut client, &main, &position(&source, 0), None);
    assert_eq!(
        paths(&answer),
        ["languages/de.toml", "main.mos", "widgets:/badge.mos"]
    );
    let packages = list(&answer, "packages");
    let shop = &packages[0];
    assert_eq!(
        (
            text(shop, "name"),
            text(shop, "folder"),
            text(shop, "version")
        ),
        ("shop", "", "2.0.0")
    );
    assert_eq!(
        shop.get("uses").map(ToString::to_string).as_deref(),
        Some("{\"things\":\"widgets:/\"}")
    );
    // Pictures that aren't there are a mistake of the program.
    assert_eq!(
        shop.get("assets").map(ToString::to_string).as_deref(),
        Some("[\"art/logo.png\"]")
    );
    assert_eq!(text(&packages[1], "folder"), "widgets:/");

    // From a file of the other package, that one is shown, without the first.
    let badge = folder.uri("widgets/src/badge.mos");
    client.open(&badge, "export component Badge { Text(\"a\") }\n");
    let answer = preview(&mut client, &badge, &position("", 0), Some(&answer));
    assert_eq!(paths(&answer), ["badge.mos"]);
    assert!(answer.get("gone").is_none(), "{answer}");
    assert_eq!(component(&answer), Some("badge.Badge"));
}

#[test]
fn files_without_a_package() {
    let folder = Folder::new(&[("alone.mos", CARD), ("next.mos", CARD)]);
    let mut client = Client::new(&[&folder]);
    let alone = folder.uri("alone.mos");
    client.open(&alone, CARD);
    let answer = preview(&mut client, &alone, &position("", 0), None);
    assert_eq!(answer.get("package"), Some(&Json::Null));
    assert_eq!(paths(&answer), ["alone.mos"]);
    assert_eq!(component(&answer), Some("alone.Card"));

    client.open("untitled:Untitled-1", CARD);
    let answer = preview(&mut client, "untitled:Untitled-1", &position("", 0), None);
    assert_eq!(answer.get("package"), Some(&Json::Null));
    let file = &list(&answer, "files")[0];
    assert_eq!(
        (text(file, "uri"), text(file, "text")),
        ("untitled:Untitled-1", CARD)
    );
    let shown = component(&answer).expect("the component");
    assert!(shown.ends_with(".Card"), "{shown}");

    // There is nothing to see in this one.
    client.open("untitled:Untitled-2", "const a = 1\n");
    let answer = preview(&mut client, "untitled:Untitled-2", &position("", 0), None);
    assert_eq!(answer, Json::Null);
}

/// What is shown with the cursor in a text, in a package with a few other files.
fn shown(source: &str, before: Option<&str>) -> Option<String> {
    let (source, at) = cursor(source);
    let folder = Folder::new(&[
        ("mosaic.toml", MANIFEST),
        (
            "src/app.mos",
            "import page.{Page}\napp Small { window Main() { Page() } }\nexport component Page2 { Text(\"2\") }\n",
        ),
        ("src/page.mos", &source),
        (
            "src/user.mos",
            "import page.{helper}\nexport component User { Text(helper()) }\n",
        ),
    ]);
    let mut client = Client::new(&[&folder]);
    let uri = folder.uri("src/page.mos");
    client.open(&uri, &source);
    let before = before.map(|before| {
        let (before, at) = cursor(before);
        client.open(&folder.uri("src/before.mos"), &before);
        client.replace(&uri, &before);
        let answer = preview(&mut client, &uri, &at, None);
        client.replace(&uri, &source);
        answer
    });
    let answer = preview(&mut client, &uri, &at, before.as_ref());
    assert_ne!(answer, Json::Null);
    Some(component(&answer)?.to_owned())
}

const PAGE: &str = "
export func helper() -> string = \"a\"
func label() -> string = \"b\"
component One { Text(label()) }
export component Two { Text(\"two\") }
component Three { Text(helper()) }
test \"one\" { let it = render One() }
";

#[test]
fn the_component_is_the_one_at_the_cursor() {
    let at = |before: &str| PAGE.replacen(before, &format!("{before}‸"), 1);
    let shown_at = |before: &str| shown(&at(before), None);
    assert_eq!(shown_at("component One {").as_deref(), Some("page.One"));
    assert_eq!(shown_at("Text(\"two\")").as_deref(), Some("page.Two"));
    // A function belongs to the component that uses it, and a test to the one that it is about.
    assert_eq!(shown_at("func label").as_deref(), Some("page.One"));
    assert_eq!(shown_at("func helper").as_deref(), Some("page.Three"));
    assert_eq!(shown_at("let it").as_deref(), Some("page.One"));
    // Between everything, it is what the file is for.
    assert_eq!(
        shown(
            "‸\n\ncomponent One { }\nexport component Two { }\ncomponent Three { }\n",
            None
        )
        .as_deref(),
        Some("page.Two")
    );

    // The one from before stays while the cursor isn't in another one.
    let two = at("Text(\"two\")");
    assert_eq!(
        shown(&at("func label"), Some(&two)).as_deref(),
        Some("page.Two")
    );
    assert_eq!(
        shown(&at("component One {"), Some(&two)).as_deref(),
        Some("page.One")
    );
    // Unless it is gone.
    let renamed = at("func label").replace("component Two", "component Second");
    assert_eq!(shown(&renamed, Some(&two)).as_deref(), Some("page.One"));

    // A file with nothing to show is for those that import it, and an app is an app.
    assert_eq!(
        shown("export func helper() -> string = ‸\"a\"\n", None).as_deref(),
        Some("user.User")
    );
    assert_eq!(shown("‸const nobody = 1\n", None), None);
    assert_eq!(
        shown("app Two { window Main() ‸{ Text(\"a\") } }\n", None),
        None
    );
    // Broken code is no reason to lose it.
    assert_eq!(
        shown("component One { Text(‸ }\ncomponent Two { }\n", None).as_deref(),
        Some("page.One")
    );
}

/// A package of about fifty files, out of the examples: the size that a panel has to follow every key with.
fn many() -> Vec<(String, String)> {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
    let modules = |folder: PathBuf| {
        let files = fs::read_dir(folder).expect("a folder of examples");
        let files = files.map(|file| file.expect("a file").path());
        files.filter(|path| path.extension().is_some_and(|ending| ending == "mos"))
    };
    let mut all = Vec::new();
    for app in fs::read_dir(examples.join("apps")).expect("the apps") {
        let app = app.expect("an app").path();
        let name = app
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a name");
        for path in modules(app.join("src")) {
            let text = fs::read_to_string(&path).expect("a text");
            let text = text.replace("\nimport ", &format!("\nimport {name}."));
            let file = path
                .file_name()
                .and_then(|name| name.to_str())
                .expect("a name");
            all.push((format!("{name}/{file}"), text));
        }
    }
    all.extend(modules(examples).map(|path| {
        let file = path
            .file_name()
            .and_then(|name| name.to_str())
            .expect("a name");
        (
            format!("single/{file}"),
            fs::read_to_string(&path).expect("a text"),
        )
    }));
    all
}

/// What the threads of this process have used of the processor.
fn processor() -> Duration {
    let threads = fs::read_dir("/proc/self/task")
        .into_iter()
        .flatten()
        .flatten();
    let times = threads.filter_map(|thread| {
        let times = fs::read_to_string(thread.path().join("schedstat")).ok()?;
        times.split(' ').next()?.parse::<u64>().ok()
    });
    Duration::from_nanos(times.sum())
}

/// Prints how long the server takes from a changed letter to the answer. As in `speed.rs`, only a very long time is a mistake:
/// `cargo test --release -p mosaic_lsp follows -- --nocapture`.
#[test]
fn a_panel_follows_every_key() {
    let files = many();
    let folder = Folder::package(&[]);
    for (path, text) in &files {
        folder.write(&format!("src/{path}"), text);
    }
    let mut client = Client::new(&[&folder]);
    let (uri, mut now) = {
        let found = files.iter().find(|(path, _)| path == "board/columns.mos");
        (
            folder.uri("src/board/columns.mos"),
            found.expect("a screen").1.clone(),
        )
    };
    client.open(&uri, &now);
    let at = position(
        &now,
        now.find("export component Columns").expect("the component") + 30,
    );
    let start = Instant::now();
    let mut last = preview(&mut client, &uri, &at, None);
    println!(
        "{} files, all of them after {:?}",
        files.len(),
        start.elapsed()
    );
    assert_eq!(component(&last), Some("board.columns.Columns"));
    let mut times = Vec::new();
    for _ in 0..30 {
        now.push(' ');
        let end = position(&now, now.len() - 1);
        let range = obj! { "start" => end.clone(), "end" => end };
        let (start, used) = (Instant::now(), processor());
        client.change(&uri, vec![obj! { "range" => range, "text" => " " }]);
        // An editor asks for much more after every key, which takes longer.
        let tokens = client.ask(
            "textDocument/semanticTokens/full",
            obj! { "textDocument" => obj! { "uri" => &*uri } },
        );
        last = preview(&mut client, &uri, &at, Some(&last));
        // Threads that have ended meanwhile aren't counted any more.
        times.push((start.elapsed(), processor().saturating_sub(used)));
        assert_eq!(paths(&last), ["board/columns.mos"]);
        let _ = client.answer(tokens);
    }
    times.sort();
    let known = times
        .iter()
        .map(|(_, used)| *used)
        .filter(|used| !used.is_zero());
    let least = known.min().unwrap_or_default();
    println!(
        "best {:.2?}, middle {:.2?}, at least {least:.2?} of the processor",
        times[0].0, times[15].0
    );
    assert!(times[15].0 < Duration::from_secs(2), "{times:?}");
}
