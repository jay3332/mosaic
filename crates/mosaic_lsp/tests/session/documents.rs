//! Documents that change, and what is wrong in them and in everything that depends on them.

use std::fs;

use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::client::{Client, Folder, MANIFEST, Session, list, position, slice, text};

fn shown<'a>(client: &'a Client, uri: &str) -> Vec<&'a str> {
    let known = client.diagnostics.get(uri);
    let known = known
        .map(|known| list(known, "diagnostics"))
        .unwrap_or_default();
    known.iter().map(|d| text(d, "code")).collect()
}

#[test]
fn problems_come_and_go_while_typing() {
    let mut session = Session::new("func f() -> int = 1");
    assert_eq!(session.codes(), [""; 0]);
    session.replace("func f() -> int = \"a\"");
    assert_eq!(session.codes(), ["type.mismatch"]);
    let uri = session.uri.clone();
    let one = &list(&session.client.diagnostics[&uri], "diagnostics")[0];
    assert_eq!(
        slice(&session.text, one.get("range").expect("a range")),
        "\"a\""
    );
    assert_eq!(one.get("severity").and_then(Json::as_i64), Some(1));
    assert_eq!(text(one, "source"), "mosaic");
    // Broken code is no reason to say nothing about the rest.
    session.replace("func f() -> int = \"a\"\nfunc g( {");
    let codes = session.codes();
    assert!(codes.contains(&"type.mismatch".to_owned()), "{codes:?}");
    assert!(codes.len() > 1, "{codes:?}");
    session.replace("func f() -> int = 2");
    assert_eq!(session.codes(), [""; 0]);
}

#[test]
fn unsaved_changes_count_everywhere() {
    let folder = Folder::package(&[
        ("a.mos", "export func size() -> int = 1\n"),
        ("b.mos", "import a.{size}\nfunc f() -> int = size()\n"),
    ]);
    let mut client = Client::new(&[&folder]);
    let (a, b) = (folder.uri("src/a.mos"), folder.uri("src/b.mos"));
    client.open(&a, "export func size() -> int = 1\n");
    assert_eq!(client.codes(&a), [""; 0]);
    // The other file isn't open, and hears about it all the same.
    client.replace(&a, "export func size() -> string = \"1\"\n");
    client.until("the mistake", |client| {
        shown(client, &b) == ["type.mismatch"]
    });
    client.replace(&a, "export func size() -> int = 1\n");
    client.until("its end", |client| shown(client, &b).is_empty());
    // A document that is closed without saving is what it was.
    client.replace(&a, "export func length() -> int = 1\n");
    client.until("the mistake", |client| !shown(client, &b).is_empty());
    client.close(&a);
    client.until("its end", |client| shown(client, &b).is_empty());
}

#[test]
fn positions_count_utf16() {
    let start = "func f() -> string = \"👩‍👩‍👧 ä 🌱\" + 1 // 🦊\n";
    let mut session = Session::new(start);
    session.codes();
    let uri = session.uri.clone();
    let one = &list(&session.client.diagnostics[&uri], "diagnostics")[0];
    let range = one.get("range").expect("a range").clone();
    assert_eq!(slice(start, &range), "\"👩‍👩‍👧 ä 🌱\" + 1");
    // Three changes in one message, each in what the ones before it have left.
    let mut now = start.to_owned();
    let mut changes = Vec::new();
    for (old, new) in [("1 //", "\"🌵\" //"), ("🌱", "🌱\n🌻"), ("🦊\n", "")] {
        let at = now.find(old).expect("it is there");
        let range = obj! {
            "start" => position(&now, at),
            "end" => position(&now, at + old.len()),
        };
        changes.push(obj! { "range" => range, "text" => new });
        now.replace_range(at..at + old.len(), new);
    }
    session.client.change(&uri, changes);
    session.text = now;
    let codes = session.codes();
    // A text can't go over the end of a line, which is the only thing that is wrong now.
    assert!(
        !codes.is_empty() && !codes.contains(&"type.mismatch".to_owned()),
        "{codes:?}"
    );
    let all =
        obj! { "start" => position("", 0), "end" => position(&session.text, session.text.len()) };
    let fixed = "func f() -> string = \"🌵\"";
    session
        .client
        .change(&uri, vec![obj! { "range" => all, "text" => fixed }]);
    session.text = fixed.to_owned();
    assert_eq!(session.codes(), [""; 0]);
}

#[test]
fn a_document_needs_no_file() {
    let mut client = Client::new(&[]);
    let uri = "untitled:Untitled-1";
    client.open(uri, "func f() -> int = \"a\"\ncomponent A { Text(\"b\") }");
    assert_eq!(client.codes(uri), ["type.mismatch"]);
    let at = obj! { "line" => 1, "character" => 15 };
    let hover = client.at("hover", uri, &at).expect("a hover");
    assert!(text(&hover, "contents.value").contains("Text"));
    // A second one is a program of its own.
    let other = "untitled:Untitled-2";
    client.open(other, "func f() -> string = \"a\"");
    assert_eq!(client.codes(other), [""; 0]);
    client.close(uri);
    client.until("nothing", |client| shown(client, uri).is_empty());
    // One that will be saved in a folder that isn't there yet.
    let folder = Folder::new(&[]);
    let new = folder.uri("new/thing.mos");
    client.open(&new, "func f() -> int = \"a\"");
    assert_eq!(client.codes(&new), ["type.mismatch"]);
}

#[test]
fn a_file_needs_no_package() {
    let folder = Folder::new(&[
        ("alone.mos", "func f() -> int = 1"),
        ("other.mos", "nonsense"),
    ]);
    let mut client = Client::new(&[&folder]);
    let uri = folder.uri("alone.mos");
    client.open(&uri, "func f() -> int = \"a\"");
    assert_eq!(client.codes(&uri), ["type.mismatch"]);
    assert!(shown(&client, &folder.uri("other.mos")).is_empty());
}

#[test]
fn files_change_on_the_disk() {
    let mut session = Session::with(&[
        ("a.mos", "export func size() -> int = 1\n"),
        (
            "main.mos",
            "import a.{size}\nfunc f() -> int = size() + more()\n",
        ),
    ]);
    assert!(!session.codes().is_empty());
    let uri = session.uri.clone();
    let a = session.folder.uri("src/a.mos");
    session.folder.write(
        "src/a.mos",
        "export func size() -> int = 1\nexport func more() -> int = 2\n",
    );
    session
        .folder
        .write("src/new.mos", "export const three: int = \"3\"\n");
    let changes = vec![
        obj! { "uri" => a.as_str(), "type" => 2 },
        obj! { "uri" => session.folder.uri("src/new.mos"), "type" => 1 },
    ];
    let changed = "workspace/didChangeWatchedFiles";
    session
        .client
        .notify(changed, obj! { "changes" => Json::Arr(changes) });
    let new = session.folder.uri("src/new.mos");
    session.client.until("the new file", |client| {
        shown(client, &new) == ["type.mismatch"]
    });
    session.replace("import a.{size, more}\nfunc f() -> int = size() + more()\n");
    assert_eq!(session.codes(), [""; 0]);
    // A file that is gone takes its mistakes with it.
    fs::remove_file(session.folder.path().join("src/new.mos")).expect("it was there");
    let gone = obj! { "changes" => vec![obj! { "uri" => new.as_str(), "type" => 3 }] };
    session.client.notify(changed, gone);
    session
        .client
        .until("its end", |client| shown(client, &new).is_empty());
    // What the editor has open counts more than what is on the disk.
    session.folder.write("src/main.mos", "nonsense");
    let same = obj! { "changes" => vec![obj! { "uri" => uri.as_str(), "type" => 2 }] };
    session.client.notify(changed, same);
    assert_eq!(
        session.about("documentSymbol").at("0.name"),
        Some(&Json::from("f"))
    );
}

#[test]
fn folders_come_and_go_as_a_whole() {
    let mut session = Session::with(&[("main.mos", "import parts.a.{one}\nconst b: int = one\n")]);
    assert!(!session.codes().is_empty());
    let mut tell = |path: &str, kind: i64| {
        let change = obj! { "uri" => session.folder.uri(path), "type" => kind };
        let params = obj! { "changes" => vec![change] };
        session
            .client
            .notify("workspace/didChangeWatchedFiles", params);
        let path = session.uri.clone();
        let is_right = kind == 1;
        session.client.until("another check", |client| {
            shown(client, &path).is_empty() == is_right
        });
    };
    let folder = session.folder.path().join("src/parts");
    session
        .folder
        .write("src/parts/a.mos", "export const one = 1\n");
    tell("src/parts", 1);
    fs::rename(&folder, folder.with_file_name("others")).expect("it was there");
    tell("src/parts", 3);
}

#[test]
fn mistakes_in_the_manifest_are_shown_there() {
    let folder = Folder::package(&[("main.mos", "func f() {}")]);
    folder.write("mosaic.toml", &format!("{MANIFEST}wrong = 1\n"));
    let mut client = Client::new(&[&folder]);
    let manifest = folder.uri("mosaic.toml");
    client.until("the manifest", |client| {
        !shown(client, &manifest).is_empty()
    });
    folder.write("mosaic.toml", MANIFEST);
    let changes = vec![obj! { "uri" => manifest.as_str(), "type" => 2 }];
    let params = obj! { "changes" => Json::Arr(changes) };
    client.notify("workspace/didChangeWatchedFiles", params);
    client.until("its end", |client| shown(client, &manifest).is_empty());
}

#[test]
fn mistakes_in_translations_are_shown_there() {
    let program =
        "export func hello(name: string) -> Words = \"Hello $name\"\nimport std.locale.{Words}";
    let folder = Folder::package(&[("main.mos", program)]);
    let german = folder.uri("languages/de.toml");
    folder.write("languages/de.toml", "\"Hello $name\" = \"Hallo $nmae\"\n");
    let mut client = Client::new(&[&folder]);
    client.until("the mistake", |client| {
        shown(client, &german) == ["language.hole"]
    });
    folder.write("languages/de.toml", "\"Hello $name\" = \"Hallo $name\"\n");
    let changes = vec![obj! { "uri" => german.as_str(), "type" => 2 }];
    let params = obj! { "changes" => Json::Arr(changes) };
    client.notify("workspace/didChangeWatchedFiles", params);
    client.until("its end", |client| shown(client, &german).is_empty());
}

#[test]
fn packages_are_apart() {
    let one = Folder::package(&[("main.mos", "func f() -> int = \"a\"")]);
    let two = Folder::package(&[("main.mos", "func f() -> int = 1")]);
    let mut client = Client::new(&[&one, &two]);
    let (first, second) = (one.uri("src/main.mos"), two.uri("src/main.mos"));
    client.until("the first", |client| {
        shown(client, &first) == ["type.mismatch"]
    });
    client.open(&second, "func f() -> int = 1");
    assert_eq!(client.codes(&second), [""; 0]);
    // A folder that is added later.
    let three = Folder::package(&[("main.mos", "func f() -> int = 2.5")]);
    let added = vec![obj! { "uri" => three.uri(""), "name" => "three" }];
    let event = obj! { "added" => Json::Arr(added), "removed" => Json::Arr(Vec::new()) };
    client.notify(
        "workspace/didChangeWorkspaceFolders",
        obj! { "event" => event },
    );
    let third = three.uri("src/main.mos");
    client.until("the third", |client| !shown(client, &third).is_empty());
    // It is closed again, and what was wrong with it isn't on the screen any more. The second one has a document that is open.
    let folder = |folder: &Folder| obj! { "uri" => folder.uri(""), "name" => "x" };
    let removed = Json::Arr(vec![folder(&three), folder(&two)]);
    let event = obj! { "added" => Json::Arr(Vec::new()), "removed" => removed };
    client.notify(
        "workspace/didChangeWorkspaceFolders",
        obj! { "event" => event },
    );
    client.until("the end of the third", |client| {
        shown(client, &third).is_empty()
    });
    client.replace(&second, "func f() -> int = 1.5");
    assert_eq!(client.codes(&second), ["type.mismatch"]);
    assert_eq!(shown(&client, &first), ["type.mismatch"]);
}

#[test]
fn nothing_is_said_twice() {
    let mut session = Session::with(&[
        ("a.mos", "func f() -> int = \"a\"\n"),
        ("main.mos", "func g() {}\n"),
    ]);
    session.codes();
    let a = session.folder.uri("src/a.mos");
    session.client.until("the mistake", |client| {
        shown(client, &a) == ["type.mismatch"]
    });
    let before = session.client.published;
    session.replace("func g() { }\n");
    session.codes();
    session.replace("func g() {  }\n");
    session.codes();
    // Only the document that has changed hears something, once for each version.
    assert_eq!(session.client.published, before + 2);
}

#[test]
fn files_that_a_program_reads_are_watched() {
    let code = "export const notes = asset.text(\"notes [1].md\")\nexport const all = asset.names(\"chapters\")\n";
    let folder = Folder::package(&[("main.mos", code)]);
    folder.write("chapters/a.md", "");
    let mut client = Client::new(&[&folder]);
    let main = folder.uri("src/main.mos");
    client.until("what is missing", |client| {
        shown(client, &main) == ["asset.missing"]
    });
    let watched = |client: &Client| -> Vec<String> {
        let asked = client.said.iter().rev();
        let mut asked = asked.filter_map(|said| said.at("params.registrations.0"));
        let assets = asked.find(|one| text(one, "id") == "mosaic-assets");
        let watchers = assets.and_then(|one| one.at("registerOptions.watchers"));
        let watchers = watchers.and_then(Json::as_arr).into_iter().flatten();
        watchers
            .map(|w| text(w, "globPattern").to_owned())
            .collect()
    };
    client.until("the patterns", |client| watched(client).len() == 2);
    let patterns = watched(&client);
    assert!(patterns[0].ends_with("/chapters/**"), "{patterns:?}");
    assert!(patterns[1].ends_with("/notes ?1?.md"), "{patterns:?}");

    folder.write("notes [1].md", "Hello");
    let changes = vec![obj! { "uri" => folder.uri("notes%20%5B1%5D.md"), "type" => 1 }];
    let params = obj! { "changes" => Json::Arr(changes) };
    client.notify("workspace/didChangeWatchedFiles", params);
    client.until("its end", |client| shown(client, &main).is_empty());
}

/// A mistake in a file with data is shown there, and is gone when the file is right.
#[test]
fn mistakes_in_files_with_data() {
    let code = "struct Dish { name: string }\nexport const dishes: List<Dish> = asset.value(\"dishes.json\")\n";
    let folder = Folder::package(&[("main.mos", code)]);
    folder.write("dishes.json", "[\n  { \"name\": 1 }\n]\n");
    let mut client = Client::new(&[&folder]);
    let (main, data) = (folder.uri("src/main.mos"), folder.uri("dishes.json"));
    client.until("the mistake", |client| {
        shown(client, &data) == ["asset.content"]
    });
    assert_eq!(shown(&client, &main), Vec::<String>::new());
    let changed = |client: &mut Client, text: &str| {
        folder.write("dishes.json", text);
        let changes = vec![obj! { "uri" => folder.uri("dishes.json"), "type" => 2 }];
        let params = obj! { "changes" => Json::Arr(changes) };
        client.notify("workspace/didChangeWatchedFiles", params);
    };
    changed(&mut client, "[\n  { \"name\": \"Rice\" }\n]\n");
    client.until("its end", |client| shown(client, &data).is_empty());
    changed(&mut client, "[\n  { \"name\": \"Rice\", }\n]\n");
    client.until("another one", |client| {
        shown(client, &data) == ["asset.content"]
    });
}

/// The same for the head of a text, and for a text that is new in its folder.
#[test]
fn mistakes_in_texts() {
    let code = "import std.markdown\nexport struct Post { order: int }\nexport const posts = markdown.files<Post>(\"posts\")\n";
    let folder = Folder::package(&[("main.mos", code)]);
    folder.write("posts/a.md", "---\norder: first\n---\n");
    let mut client = Client::new(&[&folder]);
    let (first, second) = (folder.uri("posts/a.md"), folder.uri("posts/b.md"));
    client.until("the mistake", |client| {
        shown(client, &first) == ["asset.content"]
    });
    let changed = |client: &mut Client, uri: &str, kind: i32| {
        let changes = vec![obj! { "uri" => uri.to_owned(), "type" => kind }];
        let params = obj! { "changes" => Json::Arr(changes) };
        client.notify("workspace/didChangeWatchedFiles", params);
    };
    folder.write("posts/a.md", "---\norder: 1\n---\n");
    changed(&mut client, &first, 2);
    client.until("its end", |client| shown(client, &first).is_empty());
    folder.write("posts/b.md", "No head\n");
    changed(&mut client, &second, 1);
    client.until("another one", |client| {
        shown(client, &second) == ["asset.content"]
    });
}

/// Files in a folder that `mosaic.toml` names can be outside of what the editor has open.
#[test]
fn files_outside_of_the_package_are_watched() {
    let code = "export const notes = asset.text(\"guide/notes.md\")\nexport const all = asset.names(\"guide/more\")\n";
    let folder = Folder::package(&[("main.mos", code)]);
    let outside = Folder::new(&[("more/a.md", "")]);
    let name = outside.path().file_name().unwrap().to_str().unwrap();
    let manifest = "name = \"example\"\nversion = \"1.0.0\"\n\n[assets]\nguide = \"../";
    folder.write("mosaic.toml", &format!("{manifest}{name}\"\n"));
    let mut client = Client::new(&[&folder]);
    let main = folder.uri("src/main.mos");
    client.until("what is missing", |client| {
        shown(client, &main) == ["asset.missing"]
    });
    let watched = |client: &Client| -> Vec<(String, String)> {
        let asked = client.said.iter().rev();
        let mut asked = asked.filter(|said| text(said, "method") == "client/registerCapability");
        let last = asked.next().expect("it asks");
        let watchers = last.at("params.registrations.0.registerOptions.watchers");
        let watchers = watchers.and_then(Json::as_arr).unwrap().iter();
        let patterns = watchers.filter_map(|w| w.get("globPattern"));
        patterns
            .filter(|pattern| pattern.get("baseUri").is_some())
            .map(|pattern| {
                (
                    text(pattern, "baseUri").to_owned(),
                    text(pattern, "pattern").to_owned(),
                )
            })
            .collect()
    };
    client.until("the patterns", |client| watched(client).len() == 2);
    let patterns = watched(&client);
    let base = outside.uri("");
    let base = base.trim_end_matches('/');
    assert_eq!(patterns[0], (base.to_owned(), "notes.md".to_owned()));
    assert_eq!(patterns[1], (format!("{base}/more"), "**".to_owned()));

    outside.write("notes.md", "Hello");
    let changes = vec![obj! { "uri" => outside.uri("notes.md"), "type" => 1 }];
    let params = obj! { "changes" => Json::Arr(changes) };
    client.notify("workspace/didChangeWatchedFiles", params);
    client.until("its end", |client| shown(client, &main).is_empty());
}

/// Whoever waits for a version hears of it, even if its text is the one that was checked before.
#[test]
fn a_version_without_a_change_is_told_about() {
    let right = "component Home { \"hello\" }\n";
    let folder = Folder::package(&[("wrong.mos", "const a: int = \"b\"\n"), ("main.mos", right)]);
    let mut client = Client::new(&[&folder]);
    // The folder is checked before anything is open.
    let wrong = folder.uri("src/wrong.mos");
    client.until("the first check", |client| {
        client.diagnostics.contains_key(&wrong)
    });
    let main = folder.uri("src/main.mos");
    client.open(&main, right);
    assert!(client.codes(&main).is_empty());
    client.replace(&main, right);
    assert!(client.codes(&main).is_empty());
    client.close(&main);
    client.open(&main, right);
    assert!(client.codes(&main).is_empty());
}
