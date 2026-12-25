//! Every component of `std/ui`, as `gallery.mos` shows them, used with keys and with the mouse.

use std::path::PathBuf;

use super::emulator::{Color, Emulator};
use super::play::{KINDS, Kind, Play};

const DARK: Kind = KINDS[0];
const LIGHT: Kind = KINDS[1];
const SIZE: (u16, u16) = (120, 48);

fn gallery() -> PathBuf {
    PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/terminal/gallery.mos"
    ))
}

/// The gallery with a page open: the key for it, and words that are on it.
fn open(kind: Kind, size: (u16, u16), key: &str, words: &str) -> Play {
    let mut play = Play::new(&gallery(), kind, size);
    play.wait_for("Layers");
    play.press(&format!("Ctrl+{key}"));
    play.wait_for(words);
    play.rest(200);
    play
}

/// The column where some words begin, and their line.
#[track_caller]
fn at(screen: &Emulator, words: &str) -> (usize, usize) {
    screen
        .find(words)
        .unwrap_or_else(|| panic!("no {words:?} in\n{}", screen.text()))
}

/// What is behind the first letter of some words.
#[track_caller]
fn behind(play: &Play, words: &str) -> (Color, bool) {
    let (x, y) = at(play.screen(), words);
    let pen = &play.screen().cell(x, y).pen;
    (pen.bg, pen.reverse)
}

/// The rest of a line, from where some words begin.
#[track_caller]
fn from(play: &Play, words: &str) -> String {
    let (x, y) = at(play.screen(), words);
    (x..play.screen().width)
        .map(|x| play.screen().cell(x, y).text.clone())
        .collect::<String>()
        .trim_end()
        .to_owned()
}

/// Presses a key until something has the focus, which is where a line looks different from before.
#[track_caller]
fn tab_to(play: &mut Play, words: &str) {
    let looks = |play: &Play| {
        let (_, y) = at(play.screen(), words);
        let cells = (0..play.screen().width).map(|x| {
            let cell = play.screen().cell(x, y);
            (cell.text.clone(), cell.pen.clone())
        });
        cells.collect::<Vec<_>>()
    };
    let before = looks(play);
    for _ in 0..40 {
        play.press("Tab");
        if looks(play) != before {
            return;
        }
    }
    panic!(
        "nothing in the line of {words:?} gets the focus\n{}",
        play.screen().text()
    );
}

/// Every page in every kind of terminal. With `MOSAIC_PICTURES`, there is a picture of each.
#[test]
fn pages() {
    let pages = [
        ("B", "basics", "The largest heading"),
        ("N", "notes", "Good to know"),
        ("F", "fields", "As in your passport"),
        ("O", "choices", "Remember me"),
        ("L", "lists", "Chosen:"),
        ("P", "panes", "plan.md"),
        ("T", "charts", "This week"),
        ("D", "dates", "Departure"),
        ("Y", "layers", "Said: nothing"),
        ("R", "rows", "Also at night"),
        // Last, because the details beside it take the keys.
        ("E", "events", "About Kyoto"),
    ];
    let show = |kind: Kind| {
        let mut play = Play::new(&gallery(), kind, SIZE);
        play.wait_for("Layers");
        for (key, name, words) in pages {
            play.press(&format!("Ctrl+{key}"));
            play.wait_for(words);
            play.rest(300);
            if std::env::var_os("MOSAIC_PICTURES").is_some() {
                play.save(&format!("gallery-{name}"));
            }
            // Every icon has a character of its own.
            let text = play.screen().text();
            assert!(!text.contains('▪'), "{name}\n{text}");
        }
        assert_eq!(play.quit(), "");
    };
    std::thread::scope(|scope| {
        for kind in KINDS {
            scope.spawn(move || show(kind));
        }
    });
}

#[test]
fn buttons() {
    let mut play = open(DARK, SIZE, "B", "Primary 0");
    play.click("Primary 0", 2);
    play.wait_for("Primary 1");
    // Neither the disabled one nor the one that is busy does anything.
    play.click("Disabled", 1);
    play.click("Main, disabled", 1);
    play.click("Quiet", 1);
    play.wait_for("Primary 2");
    tab_to(&mut play, "Primary 2");
    play.press("Tab Tab Tab Enter Space");
    play.wait_for("Primary 4");
    // The pointer changes how a button looks.
    let before = behind(&play, "Plain");
    play.point("Plain");
    play.rest(300);
    assert_ne!(behind(&play, "Plain"), before);
    play.point("The largest");
    play.rest(300);
    assert_eq!(behind(&play, "Plain"), before);
    play.click("A card to press", 1);
    play.wait_for("Primary 5");
    assert_eq!(play.quit(), "");
}

#[test]
fn text_fields() {
    let mut play = open(LIGHT, SIZE, "F", "As in your passport");
    tab_to(&mut play, "Your name");
    play.press("\"Zoë\"");
    play.wait_for("Zoë");
    assert!(play.screen().find("Your name").is_none());
    // Several lines become one here, and stay lines in a note.
    play.paste(" van \nDijk");
    play.wait_for("Zoë van Dijk");
    play.press("Home Delete \"C\" End Backspace");
    play.wait_for("Coë van Dij,");
    // The password isn't shown.
    assert!(play.screen().find("secret").is_none());
    play.click("First line", 5);
    play.press("Enter");
    play.wait_for("First");
    play.wait_without("First line");
    play.paste("one\ntwo ");
    play.wait_for("two  line");
    play.sees("one");
    // Undo and redo.
    play.press("Ctrl+Z");
    play.wait_without("two  line");
    play.press("Ctrl+Shift+Z");
    play.wait_for("two  line");
    assert_eq!(play.quit(), "");
}

#[test]
fn choices() {
    let mut play = open(DARK, SIZE, "O", "Remember me");
    tab_to(&mut play, "Send news");
    assert!(from(&play, "[ ]").starts_with("[ ] Send news"));
    play.press("Space");
    play.wait_for("▐✓▌ Send news");
    play.click("Send news", 2);
    play.wait_for("[ ] Send news");
    // Arrows move within a group, and Enter or Space choose.
    tab_to(&mut play, "◉ Medium");
    play.press("Down Space");
    play.wait_for("◉ Large");
    play.sees("○ Medium");
    play.press("Up Up Space");
    play.wait_for("◉ Small");
    // A slider by keys and with the mouse.
    let volume = |play: &Play| {
        let (_, y) = at(play.screen(), "Volume");
        play.screen().line(y)
    };
    assert!(volume(&play).contains("30"), "{}", volume(&play));
    let (left, y) = at(play.screen(), "Volume");
    let start = (left..120)
        .find(|x| play.screen().cell(*x, y + 1).text == "●")
        .expect("a thumb");
    play.drag((start, y + 1), (start + 20, y + 1));
    play.rest(200);
    assert!(!volume(&play).contains("30"), "{}", volume(&play));
    play.press("End");
    play.wait_for("100");
    play.press("Home Right");
    play.rest(200);
    assert!(
        volume(&play).trim_end().ends_with(" 1"),
        "{}",
        volume(&play)
    );
    // A list that opens.
    play.click("Choose", 0);
    play.wait_for("Amsterdam");
    play.press("Down Down Enter");
    play.wait_without("Amsterdam");
    play.sees("Kyoto");
    // One that is searched while typing.
    play.click("Oslo", 1);
    play.press("Ctrl+A \"vie\"");
    play.wait_for("Vienna");
    play.press("Down Enter");
    play.rest(300);
    play.sees("Vienna");
    play.click("Costs", 1);
    play.wait_for("What Costs shows");
    play.press("Right Enter");
    play.wait_for("What People shows");
    assert_eq!(play.quit(), "");
}

#[test]
fn lists_and_panes() {
    let mut play = open(LIGHT, SIZE, "L", "Chosen:");
    let order = |play: &Play| {
        // The second time that each is there is in the table.
        let lines: Vec<String> = (0..48).map(|y| play.screen().line(y)).collect();
        let table = lines
            .iter()
            .position(|line| line.contains("City"))
            .expect("a table");
        let names = ["Ana", "Ben", "Chiyo", "Dmitri"];
        let rows = lines[table..].iter();
        rows.filter_map(|line| names.iter().find(|name| line.contains(*name)))
            .copied()
            .collect::<Vec<_>>()
    };
    assert_eq!(order(&play)[..4], ["Ana", "Ben", "Chiyo", "Dmitri"]);
    let (age, y) = at(play.screen(), "Age");
    play.click_at((age, y));
    play.rest(300);
    assert_eq!(order(&play)[..4], ["Ben", "Ana", "Chiyo", "Dmitri"]);
    play.click_at((age, y));
    play.rest(300);
    assert_eq!(order(&play)[..4], ["Dmitri", "Chiyo", "Ana", "Ben"]);
    play.click("58  ", 1);
    play.wait_for("Chosen: Dmitri Volkov");

    play.press("Ctrl+P");
    play.wait_for("What photos has inside");
    play.click("plan.md", 1);
    play.wait_for("What plan has inside");
    play.press("Up Left");
    play.wait_without("plan.md");
    play.press("Right");
    play.wait_for("plan.md");
    // The line between the panes can be moved.
    let (inside, y) = at(play.screen(), "What plan");
    let line = (0..inside)
        .rev()
        .find(|x| {
            "│┃▌▐▏▕".contains(play.screen().cell(*x, y).text.trim())
                && !play.screen().cell(*x, y).text.trim().is_empty()
        })
        .expect("a line between the panes");
    play.drag((line, y), (line + 10, y));
    play.rest(300);
    assert_eq!(at(play.screen(), "What plan").0, inside + 10);
    play.click("More about this trip", 1);
    play.wait_for("The train leaves at nine.");
    assert_eq!(play.quit(), "");
}

/// Rows that are chosen, rows with something in them, and tiles.
#[test]
fn rows() {
    let mut play = open(DARK, SIZE, "R", "1 selected");
    // The boxes in front of rows look like any other.
    play.sees("▐✓▌  Ben Okafor");
    play.sees("[ ]  Ana de Vries");
    play.click("[ ]  Ana de Vries", 1);
    play.wait_for("2 selected");
    play.sees("▐✓▌  Ana de Vries");
    play.click("All 4", 1);
    play.wait_for("4 selected");
    // Archive is a button that does something, and the cross in front of the words chooses nothing.
    play.click("Archive", 1);
    play.wait_for("Opened: archive");
    let (x, y) = at(play.screen(), "4 selected");
    let crossed = (0..x).rfind(|&x| play.screen().cell(x, y).text == "×");
    play.click_at((crossed.expect("a cross"), y));
    play.wait_for("0 selected");
    // The whole row is the switch, and what is below it shows the same.
    play.sees("▐✓▌ Also at night");
    play.click("Only while the app", 1);
    play.wait_for("[ ] Also at night");
    play.click("Also at night", 1);
    play.wait_for("▐✓▌ Also at night");
    play.click("Noon", 1);
    play.wait_for("Opened: Noon");
    assert_eq!(play.quit(), "");
}

/// A list that is always open, and details beside the content or over it.
#[test]
fn events() {
    let mut play = open(LIGHT, SIZE, "E", "About Kyoto");
    play.sees("Tue 07:45 ●  On its way");
    play.sees("minutes");
    // Beside the content, both can be used.
    play.click("Lisbon", 1);
    play.wait_for("About Lisbon");
    play.press("Down");
    play.wait_for("About Oslo");
    play.sees("Content for Oslo");
    // A narrow window has the details over it.
    play.resize((80, 40));
    play.rest(500);
    play.sees("About Oslo");
    play.press("Escape");
    play.wait_without("About Oslo");
    play.sees("Content for Oslo");
    assert_eq!(play.quit(), "");
}

/// Pictures over the whole window.
#[test]
fn photos() {
    let mut play = open(DARK, SIZE, "Y", "Said: nothing");
    play.click("Photos", 1);
    play.wait_for("Noon in Lisbon");
    play.press("Right");
    play.wait_for("Evening in Lisbon");
    play.press("End");
    play.wait_for("Night in Lisbon");
    // There is a sun in it.
    play.rest(500);
    let screen = play.screen();
    let is_yellow = |color: Color| matches!(color, Color::Rgb(c) if c >> 16 > 220 && (c >> 8 & 255) > 180 && c & 255 < 160);
    let cells = (0..screen.height).flat_map(|y| (0..screen.width).map(move |x| (x, y)));
    let yellow = cells.filter(|&(x, y)| {
        let pen = &screen.cell(x, y).pen;
        is_yellow(pen.fg) || is_yellow(pen.bg)
    });
    assert!(yellow.count() > 20, "{}", screen.text());
    play.press("Escape");
    play.wait_for("Said: nothing");
    assert_eq!(play.quit(), "");
}

#[test]
fn dates() {
    let mut play = open(DARK, SIZE, "D", "Departure");
    play.sees("2026-06-12");
    play.click("19", 0);
    play.wait_for("2026-06-19");
    play.press("Right Down Enter");
    play.wait_for("2026-06-27");
    play.press("PageDown");
    play.wait_for("July 2026");
    assert_eq!(play.quit(), "");
}

#[test]
fn layers() {
    let mut play = open(DARK, SIZE, "Y", "Said: nothing");
    // A menu by keys: it has the focus itself until an arrow key goes to its first command.
    tab_to(&mut play, "More");
    play.press("Enter");
    play.wait_for("Rename");
    let menu = from(&play, "╭");
    assert!(menu.chars().count() < 40, "as wide as the window: {menu}");
    assert_eq!(behind(&play, "Rename"), behind(&play, "By name"));
    play.press("Down");
    play.rest(200);
    let marked = behind(&play, "Rename");
    assert_ne!(marked, behind(&play, "By name"));
    play.press("Down");
    play.rest(200);
    assert_eq!(behind(&play, "By name"), marked);
    assert_ne!(behind(&play, "Rename"), marked);
    play.press("Enter");
    play.wait_for("Said: by name");
    play.press("Enter");
    play.wait_for("Rename");
    play.press("Escape");
    play.wait_without("Rename");

    // A dialog keeps the focus, and gives it back.
    play.click("Ask", 0);
    play.wait_for("Delete this trip?");
    play.press("Tab Tab Tab Escape");
    play.wait_without("Delete this trip?");
    play.sees("Said: by name");
    play.press("Enter");
    play.wait_for("Delete this trip?");
    play.click("Delete this trip?", 0);
    play.rest(200);
    play.sees("Delete this trip?");
    let (x, y) = at(play.screen(), "Cancel");
    play.click_at((x + 14, y));
    play.wait_for("Said: deleted");
    play.wait_without("Delete this trip?");

    play.click("Commands", 0);
    play.wait_for("Open a trip");
    play.press("Down Down Up Enter");
    play.wait_for("Said: open");
    play.click("Commands", 0);
    play.wait_for("Open a trip");
    play.press("\"sett\" Enter");
    play.wait_for("Said: settings");

    play.click("Details", 0);
    play.wait_for("Three days, two people");
    // Outside of it.
    play.click("Line 9", 0);
    play.wait_without("Three days, two people");

    play.click("Side", 0);
    play.wait_for("Three days in May.");
    tab_to(&mut play, "settings");
    play.press("End \"!\"");
    play.wait_for("settings!");
    play.click("Done", 0);
    play.wait_without("Three days in May.");
    play.sees("Said: settings!");

    play.click("Toast", 0);
    play.wait_for("Moved to the archive");
    play.click("Undo", 1);
    play.wait_for("Said: undone");
    play.point("Hint");
    play.wait_for("Saves to this device");
    play.point("Line 9");
    play.wait_without("Saves to this device");
    assert_eq!(play.quit(), "");
}

/// The entry where the arrow keys are is another color than the rest in every kind of terminal, without a hole behind its
/// shortcut. What a slider looks like with the focus stays in its line.
#[test]
fn marked_things() {
    for kind in KINDS {
        let mut play = open(kind, SIZE, "Y", "Said: nothing");
        play.click("Commands", 0);
        play.wait_for("Open a trip");
        play.rest(200);
        let marked = behind(&play, "New trip");
        assert_ne!(marked, behind(&play, "Open a trip"), "{kind:?}");
        assert_eq!(marked, behind(&play, "Ctrl+N"), "{kind:?}");
        play.press("Escape Ctrl+O");
        play.wait_for("Volume");
        play.rest(200);
        let (left, y) = at(play.screen(), "Volume");
        let thumb = |play: &Play| (left..120).find(|x| play.screen().cell(*x, y + 1).text == "●");
        play.click_at((thumb(&play).expect("a thumb"), y + 1));
        play.press("Right Right Tab Shift+Tab");
        play.rest(300);
        let x = thumb(&play).expect("a thumb");
        let page = behind(&play, "Volume");
        assert_ne!(play.screen().cell(x, y + 1).pen.bg, page.0, "{kind:?}");
        for x in x - 2..x + 3 {
            assert_eq!(play.screen().cell(x, y).pen.bg, page.0, "{kind:?}");
        }
        assert_eq!(play.quit(), "");
    }
}

/// Whether a character is part of a spinner.
fn is_turning(c: char) -> bool {
    ('\u{2800}'..'\u{2900}').contains(&c)
}

/// In a small window, everything can still be reached, and a large one is as before.
#[test]
fn sizes() {
    let mut play = open(DARK, SIZE, "B", "The largest heading");
    // Without what turns.
    let shown = |play: &Play| play.screen().text().replace(is_turning, "");
    let before = shown(&play);
    play.resize((40, 12));
    play.sees("The largest heading");
    play.wheel((20, 6), 80);
    play.rest(300);
    play.sees("It is one");
    // The next page is as far down.
    play.press("Ctrl+F");
    play.wait_for("Password");
    // What gets the focus comes into sight.
    for _ in 0..12 {
        play.press("Tab");
    }
    play.rest(300);
    play.resize((5, 2));
    play.resize((1, 1));
    play.resize(SIZE);
    play.press("Ctrl+B");
    play.wait_for("The largest heading");
    play.rest(1000);
    play.point("The largest heading");
    play.rest(300);
    assert_eq!(shown(&play), before);
    // The smallest size has left only this of what was there before.
    assert_eq!(play.quit(), "$");
}
