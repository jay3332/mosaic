//! `mosaic build`.

use std::fs;
use std::process::Command;

use mosaic_base::json::Json;

#[cfg(target_os = "linux")]
use crate::common::MOSAIC;
use crate::common::{Folder, MANIFEST, Ran};

const APP: &str = "app Small {\n  targets { web, terminal }\n  window Main { Hello() }\n}\ncomponent Hello {\n  state n = 0\n  Column {\n    \"Hello\"\n    Button(on click => n += 1) { \"More\" }\n    \"$n\"\n  }\n}\n";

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
        ("ui/twice.js", "export const twice = text => text + text;\n"),
    ]);
    let ran = folder.run(&["build", "-t", "web"]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
    assert_eq!(folder.read("dist/web/assets/a b.svg"), picture);
    assert!(
        folder
            .read("dist/web/scripts/ui/twice.js")
            .contains("export const twice")
    );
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

/// Where memory is limited, systems refuse threads. With fewer of them the same is made and said.
#[cfg(target_os = "linux")]
#[test]
fn works_with_little_memory() {
    use std::os::unix::fs::PermissionsExt;

    /// Stands for a C compiler: it keeps what it is given, and all that it makes is a program that does nothing.
    const COMPILER: &str = r#"#!/bin/sh
if [ "$1" = --version ]; then echo "gcc 13.2.0"; exit; fi
while [ $# -gt 0 ]; do
  case $1 in
    -o) made=$2 ;;
    *.c) cp "$1" "$KEPT" ;;
  esac
  shift
done
cp /bin/true "$made"
"#;
    let app = APP.replace("targets { web, terminal }", "title = \"Small\"");
    let folder = Folder::package(&format!("{app}\ntest \"adds\" {{ expect 1 + 1 == 2 }}\n"));
    folder.write("tools/stand-in", COMPILER);
    folder.write("tools/library.a", "");
    let tools = folder.path().join("tools");
    fs::set_permissions(tools.join("stand-in"), PermissionsExt::from_mode(0o755))
        .expect("it is ours");
    // The name of a compiler can't have spaces, but the places where it is looked for can.
    let mut path = tools.clone().into_os_string();
    path.push(":");
    path.push(std::env::var_os("PATH").unwrap_or_default());

    // In KB. The command alone has 128 MB for its stack.
    let run = |limit: &str, words: &[&str]| {
        let kept = folder.path().join(format!("kept-{limit}"));
        fs::create_dir_all(&kept).expect("a folder");
        let ran = Command::new("sh")
            .args(["-c", "ulimit -d \"$0\" && exec \"$@\"", limit, MOSAIC])
            .args(words)
            .current_dir(folder.path())
            .env("KEPT", &kept)
            .env("PATH", &path)
            .env("MOSAIC_CC", "stand-in")
            .env("MOSAIC_LIBRARY", tools.join("library.a"))
            .env(
                "XDG_CACHE_HOME",
                folder.path().join(format!("cache-{limit}")),
            )
            .env_remove("RUST_BACKTRACE")
            .output()
            .expect("there is a shell");
        assert_eq!(
            ran.status.code(),
            Some(0),
            "{words:?} with {limit}: {ran:?}"
        );
        let mut files: Vec<_> = fs::read_dir(&kept)
            .expect("the folder")
            .map(|entry| entry.expect("an entry").file_name())
            .collect();
        files.sort();
        let read = |name: &std::ffi::OsString| fs::read(kept.join(name)).expect("a file");
        let texts: Vec<_> = files.iter().map(read).collect();
        (files, texts)
    };
    let build = ["build", "-t", "linux", "--offline"];
    let usual = run("unlimited", &build);
    assert!(usual.1.concat().len() > 10_000, "it made no C");
    for limit in ["400000", "700000"] {
        assert!(run(limit, &build) == usual, "with {limit} there is other C");
        for words in [&["check"][..], &["fmt", "--check"], &["test"]] {
            run(limit, words);
        }
    }
}

/// Compiles the library with windows and text the first time, unless `MOSAIC_LIBRARY` or the cache has it.
#[test]
#[ignore = "takes some minutes the first time, and needs a C compiler"]
fn makes_programs() {
    let publish =
        "[publish]\nmaintainer = \"Ada Example <ada@example.com>\"\nsummary = \"Says hello\"\n";
    let folder = Folder::new(&[
        ("mosaic.toml", &[MANIFEST, publish].concat()),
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
    }
    let system = std::env::consts::OS;
    let ran = folder.run(&["build", "-t", system]);
    assert_eq!(ran.code, Some(0), "{}{}", ran.out, ran.err);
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
fn takes_packages_along() {
    let main = "app Small {\n  window Main { Hello() }\n}\nextern js \"twice\" version \"1\" {\n  pure func twice(text: string) -> string\n}\n\
                component Hello {\n  state n = \"a\"\n  Button(on click => n = twice(n)) { n }\n}\n";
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

const LIBRARY: &str = "\
export component Counter {
  property step: int = 1
  event counted(total: int)
  state total = 0
  Button(\"Count\", on click => { total += step; counted(total) })
}

export func twice(n: int) -> int = n * 2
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
    assert!(ran.err.contains("can't be made yet"), "{}", ran.err);
    folder.write("src/main.mos", "export func f() -> int = \"no\"\n");
    let ran = folder.run(&["build", "--lib"]);
    assert_eq!(ran.code, Some(1), "{}{}", ran.out, ran.err);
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
