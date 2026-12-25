//! Changes, mistakes and ends of programs that `mosaic run` shows in a terminal, and what it does where there is none.

use std::fs;

use super::common::Folder;
use super::play::{KINDS, Play};

const COUNTER: &str = "app Counter {
  title = \"Counts\"

  window Main {
    Counts()
  }
}

component Counts {
  state count = 0
  state name = \"\"

  Column(gap: space.md) {
    Text(\"It is $count\")
    Button(on click => count += 1) { \"Add\" }
    TextField(label: \"Name\", value: bind name)
  }
}
";

fn play(folder: &Folder) -> Play {
    Play::new(folder.path(), KINDS[0], (90, 30))
}

#[test]
fn a_change_shows_at_once_and_state_stays() {
    let folder = Folder::package(COUNTER);
    let mut play = play(&folder);
    play.wait_for("It is 0");
    play.click("Add", 0);
    play.click("Add", 0);
    play.wait_for("It is 2");
    folder.write("src/main.mos", COUNTER.replace("It is", "Now it is"));
    play.wait_for("Now it is 2");
    // Editors write another file and put it in the place of the old one, and some do that twice.
    let main = folder.path().join("src/main.mos");
    for words in ["Then it was", "At last it is"] {
        let new = folder.path().join("src/main.mos.new");
        fs::write(&new, COUNTER.replace("It is", words)).unwrap();
        fs::rename(&new, &main).unwrap();
    }
    play.wait_for("At last it is 2");
    // A new file, before the program uses it and after.
    folder.write(
        "src/parts.mos",
        "export component Part {\n  Text(\"A part\")\n}\n",
    );
    let with_part = COUNTER.replace("    Text(\"It", "    Part()\n    Text(\"It");
    folder.write(
        "src/main.mos",
        format!("import parts.{{Part}}\n\n{with_part}"),
    );
    play.wait_for("A part");
    play.sees("It is 2");
    play.quit();
}

#[test]
fn a_mistake_lies_over_the_program_until_it_is_corrected() {
    let folder = Folder::package(COUNTER);
    let mut play = play(&folder);
    play.wait_for("It is 0");
    play.click("Add", 0);
    play.wait_for("It is 1");
    folder.write("src/main.mos", COUNTER.replace("$count", "$cuont"));
    play.wait_for("There is a mistake");
    play.sees("src/main.mos:14:18");
    play.sees("behind this");
    // It isn't in the way of somebody who wants to see the program.
    play.press("Escape");
    play.wait_without("There is a mistake");
    play.click("Add", 0);
    play.wait_for("It is 2");
    // Another mistake shows again, and one that can be corrected with certainty has a button.
    let wrong = COUNTER.replace("$count", "${name.length}");
    folder.write("src/main.mos", wrong);
    play.wait_for("Fix it");
    play.click("Fix it", 1);
    play.wait_without("Fix it");
    play.wait_for("It is 0");
    assert!(!folder.read("src/main.mos").contains("length"));
    folder.write("src/main.mos", COUNTER);
    play.wait_for("It is 2");
    play.quit();
}

#[test]
fn a_program_that_begins_with_a_mistake_waits_for_its_correction() {
    let folder = Folder::package(&COUNTER.replace("count += 1", "cuont += 1"));
    let mut play = play(&folder);
    play.wait_for("It starts as soon as this is corrected");
    play.sees("src/main.mos:15:");
    folder.write("src/main.mos", COUNTER);
    play.wait_for("It is 0");
    play.quit();
}

#[test]
fn a_program_that_stops_says_why_and_starts_again() {
    let folder = Folder::package(&COUNTER.replace("count += 1", "count = 1 / count"));
    let mut play = play(&folder);
    play.wait_for("It is 0");
    play.click("Add", 0);
    play.wait_for("The program has stopped");
    play.sees("src/main.mos:15:");
    play.click("Start again", 0);
    play.wait_without("The program has stopped");
    play.click("Add", 0);
    play.wait_for("The program has stopped");
    folder.write("src/main.mos", COUNTER);
    play.wait_without("The program has stopped");
    play.click("Add", 0);
    play.wait_for("It is 1");
    play.quit();
}

#[test]
fn code_without_an_end_is_stopped() {
    let folder =
        Folder::package(&COUNTER.replace("on click => count += 1", "on click { while true {} }"));
    let mut play = play(&folder);
    play.wait_for("It is 0");
    play.click("Add", 0);
    play.wait_for("The program has stopped");
    play.sees("still running after 10 seconds");
    play.sees("src/main.mos:15:");
    play.press("r");
    play.wait_without("The program has stopped");
    play.quit();
}

#[cfg(unix)]
#[test]
fn ctrl_c_ends_code_without_an_end() {
    let folder =
        Folder::package(&COUNTER.replace("on click => count += 1", "on click { while true {} }"));
    let mut play = play(&folder);
    play.wait_for("It is 0");
    play.press("Tab");
    play.press("Enter");
    let begun = std::time::Instant::now();
    let text = play.quit();
    assert!(
        text.contains("still running when it was ended") && text.contains("while true {}"),
        "{text}"
    );
    // Long before it would have been stopped.
    assert!(begun.elapsed().as_secs() < 9);
}

#[test]
fn q_ends_what_has_no_use_for_it() {
    let printing = COUNTER.replace("count += 1", "{ count += 1; print(\"Now $count\") }");
    let printing = printing.replace("on click => { count += 1; ", "on click { count += 1; ");
    let folder = Folder::package(&printing);
    let mut play = play(&folder);
    play.wait_for("It is 0");
    play.click("Add", 0);
    play.wait_for("It is 1");
    // It is a letter for a text field.
    let (x, y) = play.screen().find("Name").unwrap();
    play.click_at((x + 2, y + 1));
    play.press("\"quiet\"");
    play.wait_for("quiet");
    // It is one for the program again on a button.
    play.press("Shift+Tab \"q\"");
    let status = play.session.end();
    assert!(status.success());
    play.session.is_clean();
    // What was printed is there afterwards.
    play.sees("Now 1");
}

#[test]
fn without_a_terminal_there_is_one_picture() {
    let folder = Folder::package(COUNTER);
    let run = |words: &[&str]| {
        let mut command = folder.command(words);
        for name in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
            command.env_remove(name);
        }
        command.env("MOSAIC_DATA", folder.path().join("data"));
        command.output().unwrap()
    };
    let ran = run(&["run"]);
    let text = String::from_utf8_lossy(&ran.stdout).into_owned();
    let told = String::from_utf8_lossy(&ran.stderr).into_owned();
    if cfg!(target_os = "linux") {
        assert!(text.contains("It is 0"), "{text}{told}");
        assert!(told.contains("There is no display here"), "{told}");
        assert!(ran.status.success());
        let ran = run(&["run", "--target", "native"]);
        assert_eq!(ran.status.code(), Some(2));
    }
    folder.write("src/main.mos", COUNTER.replace("$count", "$cuont"));
    let ran = run(&["run", "--target", "terminal"]);
    let told = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert_eq!((ran.status.code(), ran.stdout.len()), (Some(1), 0));
    assert!(told.contains("main.mos:14:18"), "{told}");
    let ran = run(&["run", "--target", "web"]);
    let told = String::from_utf8_lossy(&ran.stderr).into_owned();
    assert_eq!(ran.status.code(), Some(2));
    assert!(told.contains("in a window"), "{told}");
}

#[test]
fn one_component_with_values() {
    let folder = Folder::new(&[]);
    folder.write(
        "cards.mos",
        "export component Card {\n  property name: string\n  Text(\"Hello $name\")\n}\n\nexport component Other {\n  Text(\"Other\")\n}\n",
    );
    let file = format!("{}:Card", folder.path().join("cards.mos").display());
    let mut play = Play::with_words(
        &[
            "run",
            &file,
            "--target",
            "terminal",
            "--props",
            "{\"name\": \"Ada\"}",
        ],
        KINDS[1],
        (60, 10),
        Folder::new(&[]),
    );
    play.wait_for("Hello Ada");
    play.quit();
}

#[test]
fn a_service_that_nothing_provides() {
    let folder = Folder::new(&[]);
    let shop = "service bank {\n  func rate() -> int\n}\n\nservice Fixed for bank {\n  func rate() -> int = 7\n}\n\nexport component Shop {\n  consume bank\n  state rate = 0\n  mount { rate = bank.rate() }\n  Text(\"The rate is $rate\")\n}\n";
    folder.write("shop.mos", shop);
    let run = |words: &[&str]| {
        let data = folder.path().join("data");
        let mut command = folder.command(words);
        let ran = command.env("MOSAIC_DATA", data).output().unwrap();
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        (ran.status.code(), text(&ran.stdout), text(&ran.stderr))
    };
    let (code, _, told) = run(&["run", "shop.mos", "--target", "terminal"]);
    assert_eq!(code, Some(1));
    assert!(told.contains("--with bank=Fixed"), "{told}");
    let with = [
        "run",
        "shop.mos",
        "--target",
        "terminal",
        "--with",
        "bank=Fixed",
    ];
    let (code, text, told) = run(&with);
    assert_eq!(code, Some(0), "{told}");
    assert!(text.contains("The rate is 7"), "{text}");
}

#[test]
fn a_new_package_runs_as_it_is() {
    let folder = Folder::new(&[]);
    folder.run(&["new", "garden"]).ended(0);
    let garden = folder.path().join("garden");
    let mut play = Play::new(&garden, KINDS[0], (80, 24));
    play.wait_for("Water today");
    play.sees("8 to go");
    play.click("Drink a glass", 0);
    play.wait_for("7 to go");
    let main = folder.read("garden/src/main.mos");
    folder.write("garden/src/main.mos", main.replace("goal = 8", "goal = 5"));
    play.wait_for("4 to go");
    play.quit();
}

#[test]
fn files_of_a_dependency_count_too() {
    let main = "import parts.{Part}\n\nexport component App {\n  Part()\n}\n";
    let part = "export component Part {\n  Text(\"The first\")\n}\n";
    let folder = Folder::new(&[
        (
            "app/mosaic.toml",
            "name = \"small\"\nversion = \"1.0.0\"\n\n[dependencies]\nparts = { path = \"../parts\" }\n",
        ),
        ("app/src/main.mos", main),
        (
            "parts/mosaic.toml",
            "name = \"parts\"\nversion = \"1.0.0\"\n",
        ),
        ("parts/src/parts.mos", part),
    ]);
    let mut play = Play::new(&folder.path().join("app"), KINDS[0], (80, 24));
    play.wait_for("The first");
    folder.write("parts/src/parts.mos", part.replace("first", "second"));
    play.wait_for("The second");
    play.quit();
}
