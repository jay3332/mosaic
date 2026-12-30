//! `docs`, `icons`, `explain`, `share`, `outline` and `doctor`.

use mosaic_base::json::Json;

use crate::common::{Folder, MANIFEST};

#[test]
fn documentation_with_and_without_a_package() {
    let folder = Folder::new(&[]);
    let page = folder.run(&["docs", "Button"]).ended(0);
    assert!(
        page.starts_with("import std.ui.{Button}\n\ncomponent Button\nDoes something when pressed"),
        "{page}"
    );
    assert!(page.contains("\n  on click()"), "{page}");
    let found = folder.run(&["docs", "pick", "a", "date"]).ended(0);
    assert!(
        found.lines().take(3).any(|line| line.contains("DateField")),
        "{found}"
    );
    let json = folder.run(&["docs", "--json", "Button"]).json(0);
    assert_eq!(json.at("ok").and_then(Json::as_bool), Some(true));
    let guide = folder.run(&["docs", "references/state.md"]).ended(0);
    assert!(
        guide.starts_with("# ") && guide.contains("storage"),
        "{guide}"
    );
    let first = folder.run(&["docs", "mosaic"]).ended(0);
    assert!(first.contains("name: mosaic\n"), "{first}");
    let text = folder.run(&["docs", "references/nothing.md"]).ended(2);
    assert!(text.starts_with("error: there is no guide"), "{text}");
    let text = folder.run(&["docs", "qwrtzpsdf"]).ended(2);
    assert!(text.starts_with("error: nothing"), "{text}");

    // The package that is open is searched too, also when it has mistakes.
    folder.write("mosaic.toml", MANIFEST);
    folder.write(
        "src/a.mos",
        "/// Shows a walrus.\nexport component Sea { Text(1 +) }\n",
    );
    let found = folder.run(&["docs", "walrus"]).ended(0);
    assert!(found.contains("Sea"), "{found}");
}

#[test]
fn icons_and_codes() {
    let folder = Folder::new(&[]);
    let icons = folder.run(&["icons", "delete"]).ended(0);
    assert!(
        icons
            .lines()
            .take(3)
            .any(|line| line.starts_with(".trash ")),
        "{icons}"
    );
    let text = folder.run(&["explain", "type.mismatch"]).ended(0);
    assert!(
        text.contains("The value has another type than expected"),
        "{text}"
    );
    let text = folder.run(&["explain", "type.mismach"]).ended(2);
    assert!(text.contains("type.mismatch"), "{text}");
}

/// `playground/test/address.test.mjs` reads such a link.
#[test]
fn links_to_the_playground() {
    let folder = Folder::new(&[("a.mos", "component A { Text(\"é 😀\") }\n")]);
    let link = folder.run(&["share", "a.mos"]).ended(0);
    let packed = link.strip_prefix("https://jay3332.github.io/mosaic/play/#1.");
    let packed = packed.and_then(|packed| packed.strip_suffix('\n'));
    let is_letter = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_');
    assert!(packed.is_some_and(|p| p.chars().all(is_letter)), "{link}");
    let json = folder.run(&["share", "--json", "a.mos"]).json(0);
    assert_eq!(json.at("link").and_then(Json::as_str), Some(link.trim()));
    let text = folder.run(&["share", "."]).ended(2);
    assert!(text.contains("is a folder"), "{text}");
    folder.write("c.mos", "import cards.row.{Row}\ncomponent C { Row() }\n");
    let text = folder.run(&["share", "c.mos"]).ended(3);
    let message = "`c.mos` imports `cards.row`, and a link holds one file";
    assert!(text.contains(message), "{text}");
    folder.write("d.mos", format!("// {}\n", "a".repeat(300_000)));
    let text = folder.run(&["share", "d.mos"]).ended(3);
    assert!(text.contains("`d.mos` is too long for a link"), "{text}");
    let text = folder.run(&["share", "b.mos"]).ended(3);
    assert!(
        text.contains("`b.mos` can't be read: it isn't there"),
        "{text}"
    );
}

#[test]
fn outline_of_a_package_and_a_file() {
    let folder = Folder::package(
        "/// All of it.\nexport component App {\n  property size: px = 4px\n  event close()\n  Text(\"\")\n}\n",
    );
    folder.write(
        "src/other.mos",
        "export func double(of: int) -> int = of * 2\n",
    );
    let text = folder.run(&["outline"]).ended(0);
    for part in [
        "src/main.mos",
        "component App",
        "size: px = 4px",
        "close()",
        "func double(of: int) -> int",
    ] {
        assert!(text.contains(part), "{part} is missing in\n{text}");
    }
    assert!(!text.contains("of * 2"), "{text}");
    let text = folder.run(&["outline", "src/other.mos"]).ended(0);
    assert!(text.contains("double") && !text.contains("App"), "{text}");
}

#[test]
fn doctor_always_answers() {
    let folder = Folder::new(&[]);
    // Also when nothing at all is installed.
    let output = folder
        .command(&["doctor"])
        .env("PATH", "")
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(0));
    assert!(text.contains("web") && text.contains("android"), "{text}");
    let json = folder.run(&["doctor", "--json"]).json(0);
    assert_eq!(json.at("ok").and_then(Json::as_bool), Some(true));
}
