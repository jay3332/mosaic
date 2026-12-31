//! `mosaic build`.

use std::fs;
use std::path::Path;
use std::process::Command;

use mosaic_base::json::Json;

use crate::common::{Folder, MANIFEST, Ran};

const APP: &str = "app Small {\n  targets { web, terminal }\n  window Main { Hello() }\n}\ncomponent Hello {\n  state n = 0\n  Column {\n    \"Hello\"\n    Button(on click => n += 1) { \"More\" }\n    \"$n\"\n  }\n}\nimport std.ui.{Button}\n";

#[test]
fn makes_a_page() {
    let folder = Folder::package(APP);
    let ran = folder.run(&["build", "-t", "web"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    let first = ran.out.lines().next().expect("a line");
    assert_eq!(first, "web dist/web");
    assert!(folder.read("dist/web/index.html").contains("app.js"));
    assert!(!folder.path().join("dist/web/app.js.map").exists());
    let ran = folder.run(&["build", "-t", "web", "--develop"]);
    assert_eq!(ran.code, Some(0), "{}", ran.err);
    assert!(folder.path().join("dist/web/app.js.map").exists());
    let map = folder.read("dist/web/app.js.map");
    assert!(
        map.contains("\"src/main.mos\""),
        "{}",
        &map[..map.len().min(400)]
    );
    let place = folder.path().file_name().expect("a name").to_string_lossy();
    assert!(!map.contains(&*place), "the map says where it was built");
    assert!(!folder.read("dist/web/app.js").contains(&*place));
}

#[test]
fn answers_programs() {
    let folder = Folder::package(APP);
    let ran = folder.run(&["build", "-t", "web", "-o", "site", "--json"]);
    let answer = Json::parse(&ran.out).expect("JSON");
    let made = &answer.get("built").and_then(Json::as_arr).expect("a list")[0];
    assert_eq!(made.get("folder").and_then(Json::as_str), Some("site"));
    let files = made.get("files").and_then(Json::as_arr).expect("a list");
    for file in files {
        let path = file.get("path").and_then(Json::as_str).expect("a path");
        let size = file.get("size").and_then(Json::as_f64).expect("a size");
        let there = fs::metadata(folder.path().join("site").join(path)).expect("the file");
        assert_eq!(there.len() as f64, size, "{path}");
    }
    let whole = answer.at("seconds").and_then(Json::as_f64);
    let steps = answer.get("steps").and_then(Json::as_arr).expect("a list");
    let mut sum = 0.0;
    let mut names = Vec::new();
    for step in steps {
        sum += step.get("seconds").and_then(Json::as_f64).expect("a time");
        names.push((
            step.get("name").and_then(Json::as_str).expect("a name"),
            step.get("target").and_then(Json::as_str),
        ));
    }
    let web = Some("web");
    let expected = [
        ("reading", None),
        ("checking", None),
        ("optimizing", web),
        ("generating", web),
        ("fonts and files", web),
    ];
    assert_eq!(names, expected);
    assert!(whole.is_some_and(|whole| sum <= whole), "{}", ran.out);
    let lines = steps[1].get("lines").and_then(Json::as_f64);
    assert!(lines.is_some_and(|lines| lines > 1000.0), "{}", ran.out);
}

/// Scripts read the one, and logs keep the other.
#[test]
fn says_nothing_more_without_a_terminal() {
    let folder = Folder::package(APP);
    for words in [&["build", "-t", "web"][..], &["build", "-t", "web", "-q"]] {
        let text = folder.run(words).ended(0);
        assert!(text.trim_end().ends_with(" s"), "{text}");
        assert!(!text.contains("checking"), "{text}");
    }
}

#[test]
fn takes_files_along() {
    let main = "app Small {\n  window Main { Hello() }\n}\nextern js \"./ui/twice.js\" {\n  pure func twice(text: string) -> string\n}\n\
                component Hello {\n  Image(asset(\"a b.svg\"), label: twice(\"Dot\"))\n}\n";
    let picture = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1 1'/>";
    let folder = Folder::new(&[
        ("mosaic.toml", MANIFEST),
        ("src/main.mos", main),
        ("a b.svg", picture),
        (
            "src/ui/twice.js",
            "export const twice = text => text + text;\n",
        ),
    ]);
    let ran = folder.run(&["build", "-t", "web"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert_eq!(folder.read("dist/web/assets/a b.svg"), picture);
    assert!(
        folder
            .read("dist/web/scripts/src/ui/twice.js")
            .contains("export const twice")
    );
}

/// With an icon, browsers can install a page as an app.
#[test]
fn can_be_installed_with_an_icon() {
    let main = |icon: &str| {
        format!("app Tea {{\n  title = \"Tea time\"\n{icon}  window Main {{ \"Tea\" }}\n}}\n")
    };
    let with = main("  icon = \"icon.svg\"\n");
    let picture = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1 1'/>";
    let folder = Folder::new(&[
        ("mosaic.toml", MANIFEST),
        ("src/main.mos", &with),
        ("icon.svg", picture),
    ]);
    folder.run(&["build", "-t", "web"]).ended(0);
    let page = folder.read("dist/web/index.html");
    assert!(
        page.contains("<link rel=manifest href=manifest.json>"),
        "{page}"
    );
    let manifest = folder.read("dist/web/manifest.json");
    assert!(manifest.contains("\"name\":\"Tea time\""), "{manifest}");
    assert!(
        manifest.contains("\"src\":\"assets/icon.svg\""),
        "{manifest}"
    );
    // Without one there is nothing to install, and no file that is loaded for nothing.
    let folder = Folder::new(&[("mosaic.toml", MANIFEST), ("src/main.mos", &main(""))]);
    folder.run(&["build", "-t", "web"]).ended(0);
    assert!(!folder.read("dist/web/index.html").contains("manifest"));
}

/// The manifest names what the `app` says, as browsers want it, and the build says what they don't take.
#[test]
fn an_installed_page_can_open_addresses_and_files() {
    let main = |settings: &str| {
        let types = if settings.contains("FileType") {
            "FileType, "
        } else {
            ""
        };
        format!(
            "app Tea {{\n{settings}  window Main {{ Teas() }}\n}}\n\
             component Teas {{\n  consume arrivals\n  state count = 0\n  mount {{ while true {{ let files = await arrivals.opened(); count += files.count }} }}\n  Text(\"$count\")\n}}\nimport std.app.{{{types}arrivals}}\n"
        )
    };
    let build = |settings: &str| {
        let folder = Folder::new(&[
            ("mosaic.toml", MANIFEST),
            ("src/main.mos", &main(settings)),
            (
                "icon.svg",
                "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1 1'/>",
            ),
        ]);
        let said = folder.run(&["build", "-t", "web"]).ended(0);
        // Lines of notes are cut where the window ends.
        (
            folder,
            said.split_whitespace().collect::<Vec<_>>().join(" "),
        )
    };
    let icon = "  icon = \"icon.svg\"\n";
    let schemes = "  schemes = [\"tea\", \"mailto\", \"com.example.tea\"]\n";
    let files = "  file_types = [FileType(\"Tea list\", endings: [\"tea\", \"teas\"], mime: \"application/x-tea\"), FileType(\"Text\", endings: [\"txt\"], mime: \"text/plain\")]\n";
    let (folder, said) = build(&format!("{icon}{schemes}{files}"));
    let manifest = folder.read("dist/web/manifest.json");
    let wanted = [
        r##""protocol_handlers":[{"protocol":"web+tea","url":"./#opened=%s"},{"protocol":"mailto","url":"./#opened=%s"}]"##,
        r#""file_handlers":[{"action":".","accept":{"application/x-tea":[".tea",".teas"],"text/plain":[".txt"]}}]"#,
        r#""launch_handler":{"client_mode":["focus-existing","auto"]}"#,
    ];
    for part in wanted {
        assert!(manifest.contains(part), "{part} is missing in {manifest}");
    }
    assert!(said.contains("with `web+tea:` instead of `tea:`"), "{said}");
    assert!(
        said.contains("can't open the page with `com.example.tea:`"),
        "{said}"
    );
    assert!(!said.contains("mailto"), "{said}");
    // As everywhere, a program with files alone can be there several times.
    let (folder, said) = build(&format!("{icon}{files}"));
    let manifest = folder.read("dist/web/manifest.json");
    assert!(manifest.contains("file_handlers"), "{manifest}");
    assert!(!manifest.contains("protocol_handlers"), "{manifest}");
    assert!(!manifest.contains("launch_handler"), "{manifest}");
    assert!(!said.contains("rowsers"), "{said}");
    // Nothing is left out without a word.
    let (folder, said) = build(schemes);
    assert!(!folder.path().join("dist/web/manifest.json").exists());
    assert!(
        said.contains("The `schemes` of the `app` do nothing in browsers"),
        "{said}"
    );
    // And without the settings, nothing of it is there.
    let (folder, said) = build(icon);
    let manifest = folder.read("dist/web/manifest.json");
    assert!(
        manifest.ends_with("\"type\":\"image/svg+xml\"}]}"),
        "{manifest}"
    );
    assert!(!folder.read("dist/web/app.js").contains("launchQueue"));
    assert!(!said.contains("rowsers"), "{said}");
}

/// A feed is worked out while building, with the days of its entries.
#[test]
fn writes_a_feed() {
    let folder = Folder::package(
        "import std.feed\n\nconst teas = [feed.Entry(title: \"Mint & lemon\", address: \"/mint\", day: Date(2026, 12, 24))]\n\n\
         component Page { \"Tea\" }\n\napp Teas {\n  site = \"https://tea.example/\"\n  route \"/\" => Page()\n  route \"/mint\" => Page()\n  \
         route \"/feed.xml\" => feed.write(title: \"Teas\", entries: teas)\n}\nimport std.time.{Date}\n",
    );
    let ran = folder.run(&["build", "-t", "web"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    let feed = folder.read("dist/web/feed.xml");
    for part in [
        "<title>Mint &amp; lemon</title>",
        "<id>https://tea.example/mint/</id>",
        "<updated>2026-12-24T00:00:00Z</updated>",
    ] {
        assert!(feed.contains(part), "{part} is missing in {feed}");
    }
}

/// The texts of a folder are ready in the program, with the addresses that their pictures have in the browser.
#[test]
fn takes_folders_of_texts_along() {
    let main = "import std.markdown\nimport std.markdown.{Markdown}\nstruct Post { day: Date?; picture: image? }\nconst posts = markdown.files<Post>(\"posts\", at: name => \"/$name\")\n\
                app Small {\n  route \"/\" => First()\n  route \"/:name\" => PostPage(name: route.name)\n  window Main { Router() }\n}\n\
                component First {\n  Column { for post in posts key post.name { Link(post.title, href: post.address) } }\n}\n\
                component PostPage {\n  property name: string\n  Column { for post in posts key post.name { if post.name == name { Markdown(post.text) } } }\n}\nimport std.time.{Date}\nimport std.ui.{Link}\n";
    let picture = "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1 1'/>";
    let folder = Folder::new(&[
        ("mosaic.toml", MANIFEST),
        ("src/main.mos", main),
        (
            "posts/rice.md",
            "---\nday: 2026-12-25\npicture: pots/50%.svg\n---\n# Reis für *Übermütige*\n\n![A pot](pots/50%.svg) and [beans](gr%C3%BCne%20bohnen.md)\n",
        ),
        ("posts/grüne bohnen.md", "Beans\n"),
        ("posts/pots/50%.svg", picture),
    ]);
    let ran = folder.run(&["build", "-t", "web"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert_eq!(folder.read("dist/web/assets/posts/pots/50%.svg"), picture);
    let script = folder.read("dist/web/app.js");
    let text = "![A pot](assets/posts/pots/50%25.svg) and [beans](</grüne bohnen>)";
    assert!(script.contains(text), "{script}");
}

/// The addresses of links are put together here, so only the pages show that one leads nowhere.
#[test]
fn makes_no_page_with_a_broken_link() {
    let main = "component Home { Column { for name in [\"rice\", \"soup\"] { Link(name, href: \"/menu/$name\") } } }\n\
                component Dish { property name: string; Text(name) }\n\
                app Small {\n  site = \"https://ana.example/kitchen\"\n  route \"/\" => Home()\n  \
                for name in [\"rice\"] { route \"/menu/$name\" => Dish(name: name) }\n}\nimport std.ui.{Link}\n";
    let folder = Folder::package(main);
    let ran = folder.run(&["build", "-t", "web"]);
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
    assert!(
        ran.out.contains("link.broken") && ran.out.contains("`/menu/soup`"),
        "{}",
        ran.out
    );
    assert!(ran.out.contains("src/main.mos:1"), "{}", ran.out);

    folder.write(
        "src/main.mos",
        main.replace("[\"rice\"] { route", "[\"rice\", \"soup\"] { route"),
    );
    let ran = folder.run(&["build", "-t", "web"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    // The address of the site says where the pages are on their server.
    let home = folder.read("dist/web/index.html");
    assert!(home.contains("<base href=\"/kitchen/\">"), "{home}");
    let map = folder.read("dist/web/sitemap.xml");
    assert!(
        map.contains("<loc>https://ana.example/kitchen/menu/soup/</loc>"),
        "{map}"
    );
    assert!(folder.read("dist/web/404.html").contains("404"));
}

/// Without this, a page would lose its script, or the message would only say that a file can't be written.
#[test]
fn no_route_takes_the_name_of_a_file_of_the_build() {
    for (route, message) in [
        (
            "\"/app.js\" => \"mine\"",
            "another file with the address `/app.js`",
        ),
        (
            "\"/a/index.html\" => \"mine\"",
            "another file with the address `/a/index.html`",
        ),
        (
            "\"/404.html\" => Text(\"mine\")",
            "a file with the address `/404.html`",
        ),
    ] {
        let main = format!(
            "component Home {{ state n = 0; Button(\"$n\", on click => n += 1) }}\n\
             app Small {{\n  route \"/\" => Home()\n  route \"/a\" => Text(\"a\")\n  route {route}\n}}\nimport std.ui.{{Button}}\n"
        );
        let folder = Folder::package(&main);
        let ran = folder.run(&["build", "-t", "web"]);
        assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
        assert!(
            ran.out.contains("route.duplicate") && ran.out.contains(message),
            "{}",
            ran.out
        );
        assert!(ran.out.contains("src/main.mos:5"), "{}", ran.out);
    }
}

#[test]
fn leaves_the_last_one_when_something_is_wrong() {
    let folder = Folder::package(APP);
    assert_eq!(folder.run(&["build", "-t", "web"]).code, Some(0));
    let before = folder.read("dist/web/app.js");
    folder.write("src/main.mos", APP.replace("\"Hello\"", "Text(1 + true)"));
    let ran = folder.run(&["build", "-t", "web"]);
    assert_eq!(ran.code, Some(1));
    assert!(ran.out.contains("src/main.mos:8"), "{}", ran.out);
    assert_eq!(folder.read("dist/web/app.js"), before);
    assert_eq!(
        fs::read_dir(folder.path().join("dist"))
            .expect("the folder")
            .count(),
        1
    );
}

#[test]
fn says_what_is_in_the_way() {
    let folder = Folder::package(APP);
    folder.write("mine/thesis.txt", "years");
    for (words, message) in [
        (
            &["build", "-o", "mine", "-t", "web"][..],
            "`mine` has files that no build has made",
        ),
        (
            &["build", "-o", "src/main.mos", "-t", "web"],
            "`src/main.mos` is a file, and the result needs a folder",
        ),
    ] {
        let ran = folder.run(words);
        assert_eq!(ran.code, Some(2), "{words:?}: {}", ran.err);
        assert!(ran.err.contains(message), "{words:?}: {}", ran.err);
    }
    assert_eq!(folder.read("mine/thesis.txt"), "years");
    folder.write("src/main.mos", APP.replace("web, ", ""));
    let ran = folder.run(&["build", "-t", "web"]);
    assert!(
        ran.err.contains("the app isn't made for `web`"),
        "{}",
        ran.err
    );
    assert_eq!(ran.code, Some(2));
    folder.write("src/main.mos", format!("{APP}extern js \"marked\" version \"18\" {{\n  pure func parse(text: string) -> string\n}}\n").replace("\"Hello\"", "Text(parse(\"a\"))"));
    let ran = folder.run(&["build", "-t", "web"]);
    assert!(
        ran.err.contains("`marked` isn't there"),
        "{}{}",
        ran.out,
        ran.err
    );
    let ran = folder.run(&["build", "-t", "web", "--base", "shop"]);
    assert!(ran.err.contains("such as `/shop/`"), "{}", ran.err);
    assert_eq!(ran.code, Some(2));
}

/// Compiles the library with windows and text the first time, unless `MOSAIC_LIBRARY` or the cache has it.
#[test]
#[ignore = "takes some minutes the first time, and needs a C compiler"]
fn makes_programs() {
    let publish =
        "[publish]\nmaintainer = \"Ada Example <ada@example.com>\"\nsummary = \"Says hello\"\n";
    let folder = Folder::new(&[
        (
            "mosaic.toml",
            &[MANIFEST, "renderer = \"gpu\"\n", publish].concat(),
        ),
        (
            "src/main.mos",
            &APP.replace("targets { web, terminal }", "title = \"Small Ö\"")
                .replace("\"Hello\"", "Image(asset(\"dot.svg\"), label: \"Dot\")"),
        ),
        (
            "dot.svg",
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 1 1'/>",
        ),
    ]);
    let ran = folder.run(&["build", "-t", "terminal"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    let name = format!("small-o{}", std::env::consts::EXE_SUFFIX);
    let program = fs::read(folder.path().join("dist/terminal").join(&name)).expect("a program");
    let home = std::env::home_dir().expect("a home").into_os_string();
    let mut parts = program.windows(home.len());
    let tells = parts.any(|part| part == home.as_encoded_bytes());
    assert!(!tells, "the program says who built it");
    assert!(
        folder
            .read("dist/terminal/licenses.txt")
            .contains("Mosaic (MIT)")
    );
    assert!(
        folder
            .read("dist/terminal/assets/dot.svg")
            .starts_with("<svg")
    );
    let ran = folder.run(&["build", "-t", "terminal", "-o", "again", "--explain-size"]);
    // Microsoft's linker has no list of this kind.
    if !cfg!(target_env = "msvc") {
        for part in [
            "What takes the space",
            "The program",
            "Hello",
            "Controls",
            "mosaic_tui",
        ] {
            assert!(ran.out.contains(part), "{part}: {}", ran.out);
        }
        assert!(!ran.out.contains("graphics cards"), "{}", ran.out);
    }
    let system = std::env::consts::OS;
    let ran = folder.run(&["build", "-t", system, "--explain-size"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    if !cfg!(target_env = "msvc") {
        assert!(ran.out.contains("mosaic_gpu"), "{}", ran.out);
    }
    let why = "because `mosaic.toml` has `renderer = \"gpu\"`";
    assert!(ran.out.replace("\n  ", " ").contains(why), "{}", ran.out);
    let made = folder.path().join("dist").join(system);
    let files: &[&str] = match system {
        "macos" => &[
            "Small Ö.app/Contents/MacOS/small-o",
            "Small Ö.app/Contents/Resources/dot.svg",
        ],
        "windows" => &[],
        _ => &["small-o", "assets/dot.svg", "licenses.txt"],
    };
    for file in files {
        assert!(made.join(file).is_file(), "{file}");
    }
    let entries = fs::read_dir(&made).expect("the folder");
    let mut names: Vec<String> = entries
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    assert!(!names.iter().any(|name| name == ".program"), "{names:?}");
    if system == "linux" {
        let ending = |ending: &str| names.iter().find(|name| name.ends_with(ending));
        assert!(ending(".AppImage").is_some(), "{names:?}");
        let package = made.join(ending(".deb").expect("a package for Debian"));
        if let Ok(said) = Command::new("dpkg-deb").arg("--info").arg(package).output() {
            let said = String::from_utf8_lossy(&said.stdout).into_owned();
            assert!(
                said.contains("Maintainer: Ada Example <ada@example.com>"),
                "{said}"
            );
            assert!(said.contains("Description: Says hello"), "{said}");
        }
    } else {
        assert_eq!(
            names.len(),
            if system == "macos" { 3 } else { 2 },
            "{names:?}"
        );
    }
}

/// Without works in the background a program has one place for where its stack ends, and C runs on another thread.
#[test]
#[ignore = "takes some minutes the first time, and needs a C compiler"]
fn knows_its_stack_after_a_call_of_c() {
    let main = "import std.cli.{cli}

extern c \"twice.h\" link \"twice\" {
  async func twice(n: int) -> int
}
app Small {
  run = main
}
async func main(args: List<string>) -> int needs { cli } {
  let few = await twice(2)
  cli.print(dots(few))
  cli.print(dots(few * 10000000))
  return 0
}
func dots(n: int) -> string = if n == 0 { \"\" } else { \".${dots(n - 1)}\" }
";
    let manifest = [
        MANIFEST,
        "[link.twice]\ninclude = [\"c\"]\nsources = [\"c/twice.c\"]\n",
    ]
    .concat();
    let folder = Folder::new(&[
        ("mosaic.toml", &manifest),
        ("src/main.mos", main),
        ("c/twice.h", "int twice(int n);\n"),
        ("c/twice.c", "int twice(int n) { return n * 2; }\n"),
    ]);
    let ran = folder.run(&["build"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    let name = format!("small{}", std::env::consts::EXE_SUFFIX);
    let program = folder
        .path()
        .join("dist")
        .join(std::env::consts::OS)
        .join(name);
    let ran = Ran::of(Command::new(program).output().expect("it starts"));
    assert_eq!(ran.code, Some(70), "{}{}", ran.out, ran.err);
    assert_eq!(ran.out.trim_end(), "....", "{}", ran.err);
    assert!(ran.err.contains("program.too_deep"), "{}", ran.err);
}

/// `packages/unlock` on a Mac, which has no sensor or nothing set up when tests run.
#[test]
#[ignore = "takes some minutes the first time, and needs a Mac with Xcode"]
fn calls_swift_in_a_package() {
    let main = "import std.cli.{cli}
import unlock.{unlock}

app Small {
  run = main
}
async func main(args: List<string>) -> int needs { cli, unlock } {
  cli.print(unlock.state().name)
  cli.print((await unlock.asks(\"To test it.\")).name)
  return 0
}
";
    let unlock = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packages/unlock");
    let manifest =
        format!("{MANIFEST}[dependencies]\nunlock = {{ path = {unlock:?}, foreign = true }}\n");
    let folder = Folder::new(&[("mosaic.toml", &manifest), ("src/main.mos", main)]);
    let ran = folder.run(&["build"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert!(ran.out.contains("macOS 12"), "{}{}", ran.out, ran.err);
    let program = folder.path().join("dist/macos/small");
    let ran = Ran::of(Command::new(program).output().expect("it starts"));
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    let said: Vec<&str> = ran.out.lines().collect();
    let is_right =
        matches!(said[..], [state, answer] if state == answer && state.starts_with("not_"));
    assert!(is_right, "{}", ran.out);
}

#[test]
fn says_what_it_leaves_out() {
    let folder = Folder::package(&APP.replace("terminal", "android"));
    // Without the tools for Android, wherever this runs.
    let build = || {
        let mut command = folder.command(&["build"]);
        for name in [
            "ANDROID_HOME",
            "ANDROID_SDK_ROOT",
            "ANDROID_NDK_HOME",
            "ANDROID_NDK_ROOT",
            "NDK_HOME",
        ] {
            command.env_remove(name);
        }
        Ran::of(command.output().expect("the program starts"))
    };
    let ran = build();
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    let left = "Left out `android`, which can't be built here.";
    assert!(ran.out.contains(left), "{}", ran.out);
    folder.write("src/main.mos", APP.replace("web, terminal", "android"));
    let ran = build();
    let message = "programs can't be built for `android` here";
    assert!(ran.err.contains(message), "{}", ran.err);
}

#[test]
fn says_which_calls_a_target_does_not_have() {
    let app = "import std.ui.{Button}\n\nextern c \"beep.h\" {\n  func beep()\n}\ncomponent Hello {\n  consume system\n  Button(\"Beep\", on click => beep())\n}\napp Small {\n  window Main { Hello() }\n}\n";
    let folder = Folder::package(app);
    let build = || folder.run(&["build", "-t", "web"]);
    let ran = build();
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
    let told = format!("{}{}", ran.out, ran.err);
    for part in [
        "extern.target",
        "the app calls `beep`, which is written in C and can't run on `web`",
        "src/main.mos:8:",
        "until it has `targets`",
    ] {
        assert!(told.contains(part), "{part}: {told}");
    }
    assert!(!folder.path().join("dist/web").exists());
    let asks = "if system.platform() != \"web\" { beep() }";
    folder.write(
        "src/main.mos",
        app.replace("=> beep()", &format!("=> {asks}")),
    );
    let ran = build();
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
}

#[test]
fn says_what_takes_the_space_in_a_page() {
    let folder = Folder::package(APP);
    let ran = folder.run(&["build", "-t", "web", "--explain-size", "--json"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    let answer = Json::parse(&ran.out).expect("JSON");
    let Some(Json::Arr(built)) = answer.get("built") else {
        panic!("{}", ran.out);
    };
    let Some(Json::Arr(parts)) = built[0].get("parts") else {
        panic!("{}", ran.out);
    };
    let of = |part: &Json| part.get("size").and_then(Json::as_f64).expect("a size");
    let sum: f64 = parts.iter().map(of).sum();
    let script = folder.read("dist/web/app.js");
    // The map stands behind the script in the measured one.
    assert!(
        (sum - script.len() as f64).abs() < 60.0,
        "{sum}, {}",
        script.len()
    );
}

#[test]
fn builds_no_page_with_a_larger_script() {
    let still = "app Small {\n  window Main { Hello() }\n}\ncomponent Hello {\n  Link(\"a\", href: \"https://ada.dev\")\n}\nimport std.ui.{Link}\n";
    let live = "app Small {\n  window Main { Hello() }\n}\ncomponent Hello {\n  state count = 0\n  Button(\"{count}\", on click => count += 1)\n}\nimport std.ui.{Button}\n";
    let folder = Folder::package(still);
    let build = |more: &[&str]| folder.run(&[&["build", "-t", "web"], more].concat());
    let ran = build(&["--max-script", "0", "--explain-size"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert!(!ran.out.contains("app.js"), "{}", ran.out);
    assert!(!folder.path().join("dist/web/app.js").exists());
    let before = folder.read("dist/web/index.html");

    folder.write("src/main.mos", live);
    let ran = build(&["--max-script", "0"]);
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
    let told = format!("{}{}", ran.out, ran.err);
    for part in [
        "`--max-script` allows none",
        "the state `count` in src/main.mos:5:",
        "`on click` of `Button` in src/main.mos:6:",
        "What is largest in it",
        "std/ui/buttons.mos",
        "the runtime for clicks",
    ] {
        assert!(told.contains(part), "{part}: {told}");
    }
    // What was there stays.
    assert_eq!(folder.read("dist/web/index.html"), before);

    let ran = build(&["--max-script", "0", "--json"]);
    let answer = Json::parse(&ran.out).expect("JSON");
    let script = answer.get("script").expect("a script");
    let size = script.get("size").and_then(Json::as_f64).expect("a size");
    assert!(matches!(script.get("needs"), Some(Json::Arr(needs)) if needs.len() >= 2));
    let ran = build(&["--max-script", &format!("{size} B")]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert_eq!(folder.read("dist/web/app.js").len() as f64, size);

    folder.write("mosaic.toml", format!("{MANIFEST}max_script = \"1 kB\"\n"));
    let ran = build(&[]);
    let told = format!("{}{}", ran.out, ran.err);
    let limit = "`max_script` in `mosaic.toml` allows at most 1.0 kB";
    assert!(ran.code == Some(1) && told.contains(limit), "{told}");
    assert_eq!(build(&["--max-script", "1 MB"]).code, Some(0));
    assert_eq!(build(&["--develop"]).code, Some(0));

    for (wrong, message) in [
        (
            &["--max-script", "small"][..],
            "`--max-script` can't be `small`",
        ),
        (&["--max-script", "0", "--develop"], "`--develop`"),
        (&["--max-script", "0", "-t", "terminal"], "for the web"),
        (&["--max-script", "0", "--lib"], "`--lib` makes none"),
    ] {
        let ran = folder.run(&[&["build"], wrong].concat());
        assert_eq!(ran.code, Some(2), "{}{}", ran.out, ran.err);
        assert!(ran.err.contains(message), "{message}: {}", ran.err);
    }
}

/// `work.js` is there if a work in the background can run beside the page, and doesn't count for `--max-script`.
#[test]
fn makes_a_script_for_workers() {
    let main = |work: &str| {
        format!(
            "import std.threads.{{in_background}}\nimport std.ui.{{Button}}\n\n\
             app Small {{\n  window Main {{ Sums() }}\n}}\ncomponent Sums {{\n  state n = 0\n  \
             Button(on click => n = await in_background(() => {work})) {{ \"Sum $n\" }}\n}}\n"
        )
    };
    let folder = Folder::package(&main("(0..<n + 9).fold(0, (a, b) => a + b)"));
    let ran = folder.run(&["build", "-t", "web", "--explain-size"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert!(ran.out.contains("work.js"), "{}", ran.out);
    let (app, work) = (
        folder.read("dist/web/app.js"),
        folder.read("dist/web/work.js"),
    );
    let at = app.find("work.js?").expect("the address of the script");
    assert!(work.contains(&app[at..at + 20]), "it is another version");
    let limit = format!("{} B", app.len());
    let ran = folder.run(&["build", "-t", "web", "--max-script", &limit]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);

    // This is over before a message would be there.
    folder.write("src/main.mos", main("n + 1"));
    let ran = folder.run(&["build", "-t", "web"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert!(!folder.path().join("dist/web/work.js").exists());
    assert!(!folder.read("dist/web/app.js").contains("work.js"));
}

#[test]
fn says_who_asks_for_the_runtime() {
    let main = "app Small {\n  window Main { Hello() }\n}\ncomponent Hello {\n  state count = 0\n  Button(\"{count}\", on click => count += 1)\n}\nimport std.ui.{Button}\n";
    let folder = Folder::package(main);
    let ran = folder.run(&["build", "-t", "web", "--explain-size"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    for part in [
        "What the runtime does in it",
        "clicks",
        "compressed",
        "what all programs have",
        "`Button` in std/ui/buttons.mos:",
        "Why there is a script",
    ] {
        assert!(ran.out.contains(part), "{part}: {}", ran.out);
    }
    let ran = folder.run(&["build", "-t", "web", "--explain-size", "--json"]);
    let answer = Json::parse(&ran.out).expect("JSON");
    let Some(Json::Arr(built)) = answer.get("built") else {
        panic!("{}", ran.out);
    };
    let script = built[0].get("script").expect("a script");
    let number = |of: &Json, name: &str| of.get(name).and_then(Json::as_f64).expect("a number");
    let whole = folder.read("dist/web/app.js").len() as f64;
    let compressed = number(script, "compressed");
    assert!(
        compressed > 0.2 * whole && compressed < 0.7 * whole,
        "{compressed} of {whole}"
    );
    let Some(Json::Arr(runtime)) = script.get("runtime") else {
        panic!("{}", ran.out);
    };
    let sizes: Vec<f64> = runtime.iter().map(|of| number(of, "size")).collect();
    assert!(sizes.is_sorted_by(|a, b| a >= b), "{sizes:?}");
    // A page that shows a number and hears clicks has more of the runtime than of anything else.
    let core = number(script, "rest") + sizes.iter().sum::<f64>();
    assert!(core > 0.3 * whole && core < whole, "{core} of {whole}");
}

#[test]
fn says_what_a_table_could_do_without() {
    let main = |more: &str| {
        format!(
            "app Small {{\n  window Main {{ Hello() }}\n}}\ncomponent Hello {{\n  state rows = [1]\n  Column {{\n    Button(on click => rows.push(rows.count + 1)) {{ \"More\" }}\n    \
             Table(label: \"Numbers\", rows: rows, key: n => \"$n\", columns: [TableColumn(\"Number\", text: n => \"$n\")]{more})\n  }}\n}}\nimport std.ui.{{Button, Table, TableColumn}}\n"
        )
    };
    let ask = ["build", "-t", "web", "--explain-size"];
    let ran = Folder::package(&main("")).run(&ask);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    // A line can end anywhere.
    let said = ran.out.split_whitespace().collect::<Vec<_>>().join(" ");
    for part in [
        "What could be left out",
        "`Table` in src/main.mos:8:5",
        "`lazy: false` takes it out",
    ] {
        assert!(said.contains(part), "{part}: {}", ran.out);
    }
    let ran = Folder::package(&main(", lazy: false")).run(&ask);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert!(!ran.out.contains("What could be left out"), "{}", ran.out);
}

#[test]
fn takes_packages_along() {
    let main = "app Small {\n  window Main { Hello() }\n}\nextern js \"twice\" version \"1\" {\n  pure func twice(text: string) -> string\n}\n\
                component Hello {\n  state n = \"a\"\n  Button(on click => n = twice(n)) { n }\n}\nimport std.ui.{Button}\n";
    let folder = Folder::new(&[
        ("mosaic.toml", MANIFEST),
        ("src/main.mos", main),
        (
            "node_modules/twice/package.json",
            "{\"name\":\"twice\",\"version\":\"1.0.0\",\"module\":\"twice.js\"}",
        ),
        (
            "node_modules/twice/twice.js",
            "export { twice } from './more';\n",
        ),
        (
            "node_modules/twice/more.js",
            "export const twice = text => text + text;\n",
        ),
        ("node_modules/twice/LICENSE", "MIT"),
    ]);
    let ran = folder.run(&["build", "-t", "web", "--base", "/shop/", "--explain-size"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert!(ran.out.contains("Packages and scripts"), "{}", ran.out);
    let script = folder.read("dist/web/app.js");
    assert!(script.contains("\"./packages/twice/twice.js\""), "{script}");
    let first = folder.read("dist/web/packages/twice/twice.js");
    assert_eq!(first, "export { twice } from \"./more.js\";\n");
    assert_eq!(folder.read("dist/web/packages/twice/LICENSE"), "MIT");
}

/// A package brings its own scripts, even if one of the program has the same name.
#[test]
fn takes_scripts_of_packages_along() {
    let main = "import kit.day.{Day, loud}\napp Small {\n  window Main { Hello() }\n}\nextern js \"./say.js\" {\n  pure func say(text: string) -> string\n}\n\
                component Hello {\n  state n = \"a\"\n  Column {\n    Button(on click => n = say(loud(n))) { n }\n    Day()\n  }\n}\nimport std.ui.{Button}\n";
    let day = "extern js \"./say.js\" {\n  pure func say(text: string) -> string\n}\nexport func loud(text: string) -> string = say(text)\n\
               export platform Day {\n  impl web \"./day.js\"\n}\n";
    let manifest = format!("{MANIFEST}\n[dependencies]\nkit = {{ path = \"kit\" }}\n");
    let folder = Folder::new(&[
        ("mosaic.toml", &manifest),
        ("src/main.mos", main),
        ("src/say.js", "export const say = text => text + '.';\n"),
        ("kit/mosaic.toml", "name = \"kit\"\nversion = \"0.3.0\"\n"),
        ("kit/src/day.mos", day),
        ("kit/src/say.js", "export const say = text => text + '!';\n"),
        (
            "kit/src/day.js",
            "import './field';\nexport default class {}\n",
        ),
        ("kit/src/field.js", ""),
        ("kit/LICENSE", "MIT"),
    ]);
    let ran = folder.run(&["build", "-t", "web"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    // Such code can do what it wants, so whoever builds the program has to allow it.
    let warning = "`kit` brings foreign code, and `mosaic.toml` doesn't allow it";
    assert!(ran.out.contains(warning), "{}", ran.out);
    let allowed = manifest.replace("\"kit\" }", "\"kit\", foreign = true }");
    folder.write("mosaic.toml", allowed);
    let ran = folder.run(&["build", "-t", "web"]);
    assert!(!ran.out.contains("foreign"), "{}", ran.out);
    let script = folder.read("dist/web/app.js");
    for address in [
        "\"./scripts/src/say.js\"",
        "\"./packages/kit/src/say.js\"",
        "\"./packages/kit/src/day.js\"",
    ] {
        assert!(script.contains(address), "no {address} in {script}");
    }
    let read = |path: &str| folder.read(&format!("dist/web/{path}"));
    assert!(read("scripts/src/say.js").contains("'.'"));
    assert!(read("packages/kit/src/say.js").contains("'!'"));
    assert!(read("packages/kit/src/day.js").starts_with("import \"./field.js\";"));
    assert!(read("packages/licenses.txt").contains("kit 0.3.0"));

    // Files are beside the module, and not at the top of the package.
    folder.write("src/main.mos", main.replace("./say.js", "./kit/src/say.js"));
    let ran = folder.run(&["build", "-t", "web"]);
    assert_ne!(ran.code, Some(0), "{}", ran.out);
    assert!(ran.err.contains("`./../kit/src/say.js`"), "{}", ran.err);
}

/// Nothing is built that would show an empty box in the place of a scene.
#[test]
fn says_what_cant_show_things_in_space() {
    let scene = "Scene3D(\"A ball\") { Mesh(.sphere(1)) }";
    let app = APP.replace("\"Hello\"\n", &format!("{scene}\n"));
    let folder = Folder::package(&format!("import std.scene3d.{{Mesh, Scene3D}}\n\n{app}"));
    for (target, what) in [
        ("web", "programs for the web"),
        ("terminal", "programs in a terminal"),
    ] {
        let ran = folder.run(&["build", "-t", target]);
        assert_eq!(ran.code, Some(1), "{}", ran.err);
        let message = format!("error[program.unsupported]: {what} can't show things in space yet");
        assert!(ran.out.contains(&message), "{}", ran.out);
        assert!(ran.out.contains("src/main.mos:10:5"), "{}", ran.out);
        assert!(!folder.path().join("dist").join(target).exists());
    }
    // Where nobody shows the scene, nothing is wrong.
    folder.write(
        "src/main.mos",
        format!("import std.scene3d.{{Mesh, Scene3D}}\n\n{APP}component Ball {{\n  {scene}\n}}\n"),
    );
    let ran = folder.run(&["build", "-t", "web"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
}

/// So does a program that only looks into the file of a model.
#[test]
fn says_what_cant_read_models() {
    let read = "import std.scene3d.{ModelData}\n\ncomponent App {\n  async func open() {\n    let _ = await ModelData.read([1, 2])\n  }\n  Button(on click => open()) { \"Open\" }\n}\nimport std.ui.{Button}\n";
    let folder = Folder::new(&[("open.mos", read)]);
    let ran = folder.run(&["build", "open.mos", "-t", "web"]);
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
    assert!(
        ran.out.contains("can't show things in space yet"),
        "{}",
        ran.out
    );
    assert!(ran.out.contains("open.mos:5:"), "{}", ran.out);
}

const BALL: &str = "\
import std.scene3d.{Mesh, Scene3D}

export component Ball {
  Mesh(.sphere(1))
}
";
const SHOWN: &str = "\
export component Shown {
  Scene3D(\"A ball\") { Ball() }
}
";

/// A thing alone is nowhere. A component that shows it is a view like any other.
#[test]
fn libraries_have_no_things_alone() {
    let folder = Folder::package(BALL);
    let ran = folder.run(&["build", "--lib"]);
    assert_eq!(ran.code, Some(2), "{}{}", ran.out, ran.err);
    assert!(ran.err.contains("exports nothing"), "{}", ran.err);
}

/// With what paints them, which other programs don't have.
#[test]
#[ignore = "takes some minutes the first time, and needs a C compiler"]
fn makes_programs_and_libraries_with_scenes() {
    // A program shows the one component that is exported.
    let ball = BALL.replace("export ", "");
    let folder = Folder::new(&[("ball.mos", &format!("{ball}{SHOWN}"))]);
    // Without a target it would be built for pages too, which can't show it.
    let here = std::env::consts::OS;
    for how in [&["-t", here, "-o", "ball"][..], &["--lib", "-o", "lib"]] {
        let ran = folder.run(&[&["build", "ball.mos"], how].concat());
        assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    }
    assert!(folder.read("lib/ball.h").contains("shown_new("));
}

const LIBRARY: &str = "\
export component Counter {
  property step: int = 1
  event counted(total: int)
  state total = 0
  Button(\"Count\", on click => { total += step; counted(total) })
}

export func twice(n: int) -> int = n * 2
import std.ui.{Button}
";

/// Counts by pressing the button with a key, as another toolkit would do it.
const USER: &str = "\
#include <stdio.h>
#include \"my_counter.h\"

static void counted(void *context, int32_t total) { printf(\"%s %d\\n\", (const char *)context, (int)total); }

int main(void) {
  counter *it = counter_new();
  counter_on_counted(it, counted, \"counted\");
  counter_set_step(it, my_counter_twice(2));
  mosaic_view *view = counter_view(it);
  mosaic_resize(view, 200, 100, 1);
  mosaic_frame(view);
  mosaic_key(view, \"tab\");
  mosaic_key(view, \"enter\");
  mosaic_key(view, \"enter\");
  mosaic_update();
  counter_free(it);
  mosaic_end();
}
";

#[test]
fn libraries_need_something_to_give() {
    let folder = Folder::package("export func same<T>(it: T) -> T = it\nfunc own() -> int = 1\n");
    let ran = folder.run(&["build", "--lib"]);
    assert_eq!(ran.code, Some(2), "{}{}", ran.out, ran.err);
    let message = "exports nothing that other programs can use";
    assert!(ran.err.contains(message), "{}", ran.err);
    let ran = folder.run(&["build", "--lib", "-t", "web"]);
    assert_eq!(ran.code, Some(2), "{}{}", ran.out, ran.err);
    let no_component = "exports no component that a page can use";
    assert!(ran.err.contains(no_component), "{}", ran.err);
    // It isn't made for this system instead.
    let system = if cfg!(target_os = "linux") {
        "windows"
    } else {
        "linux"
    };
    let ran = folder.run(&["build", "--lib", "-t", system]);
    assert_eq!(ran.code, Some(2), "{}{}", ran.out, ran.err);
    let not = format!("and not for `{system}`");
    assert!(ran.err.contains(&not), "{}", ran.err);
    let ran = folder.run(&["build", "--lib", "-t", "android"]);
    assert!(ran.err.contains(message), "{}", ran.err);
    folder.write("src/main.mos", "export func f() -> int = \"no\"\n");
    let ran = folder.run(&["build", "--lib"]);
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
}

/// A package for npm with an element for each component, and what isn't in it is said.
#[test]
fn makes_elements_for_pages() {
    let folder = Folder::new(&[("my-counter.mos", LIBRARY)]);
    let ran = folder.run(&["build", "my-counter.mos", "--lib", "-t", "web"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert!(ran.out.contains("<my-counter-counter>"), "{}", ran.out);
    assert!(ran.out.contains("`twice`"), "{}", ran.out);
    let read = |path: &str| folder.read(&format!("dist/my-counter/lib-web/{path}"));
    let script = read("index.js");
    assert!(script.contains("my-counter-counter"), "{script}");
    let manifest = read("package.json");
    for part in [
        "\"name\": \"my-counter\"",
        "\"version\": \"0.0.0\"",
        "\"type\": \"module\"",
        "\"types\": \"./index.d.ts\"",
    ] {
        assert!(manifest.contains(part), "no {part} in {manifest}");
    }
    let types = read("index.d.ts");
    assert!(types.contains("step?: number"), "{types}");
    let place = folder.path().join("dist/my-counter/lib-web");
    assert!(!place.join("index.html").exists(), "there is no page");
    // People get more contrast, also if the package has an app, whose windows aren't there.
    assert!(script.contains("prefers-contrast:more"), "{script}");
    let both =
        format!("{LIBRARY}\napp Small {{\n  window Main {{ Counter(on counted(_) {{}}) }}\n}}\n");
    folder.write("my-counter.mos", &both);
    let ran = folder.run(&["build", "my-counter.mos", "--lib", "-t", "web"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert!(read("index.js").contains("prefers-contrast:more"));
}

/// What a part of another page can't have yet is an error with its place, and nothing is written.
#[test]
fn says_what_elements_cant_have() {
    let folder = Folder::package(
        "import std.ui.{Button}\n\nexport component Note {\n  consume notifications\n  Button(on click => await notifications.show(\"a\", to: \"/b\")) { \"a\" }\n}\n",
    );
    let ran = folder.run(&["build", "--lib", "-t", "web"]);
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
    let said = [&*ran.out, &*ran.err].concat();
    assert!(said.contains("main.mos:5:"), "{said}");
    assert!(
        said.contains("can't have this yet: the place of a message"),
        "{said}"
    );
    assert!(said.contains("send it an event"), "{said}");
    assert!(!folder.path().join("dist/lib-web/index.js").exists());
}

/// As [`makes_programs`], with another library: `MOSAIC_EMBED_LIBRARY`.
#[test]
#[ignore = "takes some minutes the first time, and needs a C compiler"]
fn makes_libraries() {
    let folder = Folder::new(&[("my-counter.mos", LIBRARY), ("user.c", USER)]);
    let ran = folder.run(&["build", "my-counter.mos", "--lib", "-o", "lib"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    let lib = folder.path().join("lib");
    let (shared, fixed) = match std::env::consts::OS {
        "macos" => ("libmy_counter.dylib", "libmy_counter.a"),
        "windows" => ("my_counter.lib", "my_counter_static.lib"),
        _ => ("libmy_counter.so", "libmy_counter.a"),
    };
    let header = folder.read("lib/my_counter.h");
    let needs = header
        .lines()
        .next()
        .and_then(|line| line.split_once("linked with this too: "))
        .expect("what a program with it needs")
        .1;
    let needs: Vec<String> = needs
        .split(' ')
        .map(|part| match part.strip_suffix(".lib") {
            Some(name) => format!("-l{name}"),
            None => part.to_owned(),
        })
        .collect();
    for (library, needs) in [(shared, &[][..]), (fixed, &needs[..])] {
        // Windows looks for the library beside the program.
        let program = lib.join(format!("user{}", std::env::consts::EXE_SUFFIX));
        let mut compiler = Command::new("clang");
        compiler
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-I"])
            .arg(&lib)
            .arg(folder.path().join("user.c"))
            .arg(lib.join(library))
            .args(needs)
            .arg("-o")
            .arg(&program);
        if cfg!(unix) {
            compiler.arg(format!("-Wl,-rpath,{}", lib.display()));
        }
        let done = compiler.output().expect("clang");
        let said = String::from_utf8_lossy(&done.stderr);
        assert!(done.status.success(), "{library}: {said}");
        let done = Command::new(&program).output().expect("it starts");
        let said = String::from_utf8_lossy(&done.stdout).replace('\r', "");
        assert_eq!(
            said, "counted 4\ncounted 8\n",
            "{library}: {:?}",
            done.status
        );
    }
}

/// What a board's project needs: the program, its letters, the runtime and what to fill in.
#[test]
fn makes_files_for_a_device() {
    let folder = Folder::package(&APP.replace("web, terminal", "device"));
    let text = folder.run(&["build", "--target", "device"]).ended(0);
    assert!(text.starts_with("device dist/device\n"), "{text}");
    assert!(text.contains("\n  Memory: about "), "{text}");
    assert!(text.contains("kB, measured on this computer"), "{text}");
    for path in ["program/assets.c", "device/board.h", "device/paint.c"] {
        assert!(!folder.read(&format!("dist/device/{path}")).is_empty());
    }
    let text = folder.run(&["build", "--target", "device", "--lib"]);
    assert!(text.ended(2).contains("`--lib`"));
}

#[test]
fn what_a_device_cant_do_is_an_error() {
    let app = "app Small {\n  window Main { Box(blur: 4px, size: 9px) }\n}\n";
    let folder = Folder::package(app);
    let text = folder.run(&["build", "--target", "device"]).ended(1);
    assert!(
        text.contains("a device can't do this: it can't do `blur`"),
        "{text}"
    );
    assert!(text.contains("src/main.mos:2:"), "{text}");
    assert!(!folder.path().join("dist/device").exists());
}
