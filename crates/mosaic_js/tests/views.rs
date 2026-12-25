//! Programs with views do and show the same as in the interpreter: in Chromium, and as far as it goes in Node with a small DOM, for which nothing has to be installed.
//! Without Playwright, only that is tested.
//!
//! `MOSAIC_ALL=1` takes all examples and all modules of the standard library, which takes some minutes.

mod common;

use std::rc::Rc;

use common::app::{App, Outcome, browser, build, repository, run_tests, run_tests_in_node};
use mosaic_abi::{Role, Tristate};
use mosaic_base::json::Json;
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Action, Session, Setup};
use mosaic_interp::{Runtime, Trap};
use mosaic_js::Entry;
use mosaic_scene::{AccessNode, NodeId, Size};

fn is_all() -> bool {
    std::env::var_os("MOSAIC_ALL").is_some_and(|value| value == "1")
}

/// The programs that check the model of the specification print what the model says, in both kinds of builds.
#[test]
fn scenarios() {
    if common::has_browser() {
        check_scenarios(run_tests);
    }
}

/// The same without a browser.
#[test]
fn scenarios_in_node() {
    check_scenarios(run_tests_in_node);
}

fn check_scenarios(run: fn(&[App]) -> Vec<Vec<Outcome>>) {
    let folder = "spec/model/scenarios";
    let mut names: Vec<String> = std::fs::read_dir(repository().join(folder))
        .expect("the scenarios")
        .map(|file| {
            file.expect("a file")
                .file_name()
                .into_string()
                .expect("a name")
        })
        .filter(|name| name.ends_with(".mos"))
        .collect();
    names.sort();
    assert!(!names.is_empty());
    for is_dev in [true, false] {
        let apps: Vec<App> = names
            .iter()
            .map(|name| build(&format!("{folder}/{name}"), &Entry::Tests, is_dev))
            .collect();
        let mut wrong = Vec::new();
        for (name, tests) in names.iter().zip(run(&apps)) {
            let source = std::fs::read_to_string(repository().join(folder).join(name)).unwrap();
            let (_, wanted) = source.split_once("/* log\n").expect("a log");
            let wanted = wanted.split("*/").next().unwrap_or("").trim_end();
            // Whatever stops the program is the last line.
            let mut found = tests[0].printed.clone();
            if tests[0].error.is_some() {
                found += &format!("\nstops: {}", tests[0].code());
            }
            if found.trim() != wanted.trim() && !is_known(name, &found, wanted) {
                wrong.push(format!("{name}:\nfound\n{found}\nwanted\n{wanted}\n"));
            }
        }
        assert!(wrong.is_empty(), "is_dev: {is_dev}\n{}", wrong.join("\n"));
    }
}

/// A view that only waits for a size can be made to find it out. The model leaves that open, and the interpreter does the same.
fn is_known(name: &str, found: &str, wanted: &str) -> bool {
    let without = |text: &str| {
        let lines = text
            .trim()
            .lines()
            .filter(|line| !line.contains("make cell 30"));
        lines.map(str::to_owned).collect::<Vec<_>>()
    };
    name == "things_that_wait_for_a_size.mos" && without(found) == without(wanted)
}

/// Examples and modules of the standard library whose `test` blocks are run.
const TESTED: &[&str] = &[
    "crates/mosaic_js/tests/programs/views.mos",
    "crates/mosaic_js/tests/programs/windows.mos",
    "crates/mosaic_interp/tests/library/direction.mos",
    "crates/mosaic_js/tests/programs/defaults.mos",
    "examples/counter.mos",
    "examples/todo.mos",
    "examples/apps/notes",
    "examples/apps/board",
    "examples/ports/seven_guis",
    "std/ui/pickers.mos",
    "crates/mosaic_interp/tests/library/tests.mos",
    "crates/mosaic_interp/tests/library/titles.mos",
    "crates/mosaic_c/tests/programs/blocks.mos",
];
const TESTED_TOO: &[&str] = &[
    "examples/checkout.mos",
    "examples/kernels.mos",
    "examples/pomodoro.mos",
    "examples/settings.mos",
    "examples/sketch.mos",
    "examples/apps/calendar",
    "examples/apps/chat",
    "examples/apps/commander",
    "examples/apps/player",
    "examples/apps/sheet",
    "examples/apps/stack",
    "examples/ports/compass",
    "examples/ports/conduit",
    "examples/ports/glow",
    "examples/ports/jetsnack",
    "examples/ports/jless",
    "examples/ports/kilo",
    "examples/ports/orca",
    "examples/ports/puzzles",
    "examples/ports/ray_weekend",
    "examples/ports/sonner",
    "examples/ports/syncups",
    "examples/ports/drawing_board",
    "examples/ports/fluid",
    "examples/ports/piano_roll",
    "examples/ports/uptime",
    "std",
];

/// Tests about motion on its way, which only a browser has.
const MOVING: &[&str] = &["motion for all of a test, unless a view has none"];

/// `test` blocks end the same way and print the same as in the interpreter, whether they are right or not, in both kinds of builds.
#[test]
fn test_blocks() {
    if !common::has_browser() {
        return;
    }
    let more = if is_all() { TESTED_TOO } else { &[] };
    let mut wrong = Vec::new();
    for path in TESTED.iter().chain(more) {
        for is_dev in [true, false] {
            wrong.extend(differences(path, is_dev, run_tests, &[]));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Tests that ask for exact places, or for places in something that is rotated. Only a browser knows those.
const EXACT: &[&str] = &[
    "the pointer in a view is where it is without what turns it, and arrows are steps",
    "a view with a direction lays out what is in it",
    "the pointer, keys, scrolling and places go by the direction of the view",
    "layers go beside a view by its direction, and have it inside",
];

/// The same without a browser, where nothing has an exact place and nothing moves.
#[test]
fn test_blocks_in_node() {
    let mut wrong = Vec::new();
    for path in TESTED {
        wrong.extend(differences(path, true, run_tests_in_node, MOVING));
    }
    wrong.retain(|wrong| {
        !EXACT
            .iter()
            .any(|name| wrong.contains(&format!("{name:?}")))
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The tests of a program that end in another way than in the interpreter, or print something else. Without those that are `left_out`.
fn differences(
    path: &str,
    is_dev: bool,
    run: fn(&[App]) -> Vec<Vec<Outcome>>,
    left_out: &[&str],
) -> Vec<String> {
    let app = build(path, &Entry::Tests, is_dev);
    let program = Rc::clone(&app.program);
    let found = run(&[app]).remove(0);
    let error = found.first().and_then(|found| found.error.as_ref());
    assert_eq!(found.len(), program.tests.len(), "{path}: {error:?}");
    let mut wrong = Vec::new();
    for (i, found) in found.iter().enumerate() {
        if left_out.contains(&found.name.as_str()) {
            continue;
        }
        let platform = Box::new(Memory::default());
        let mut runtime = Runtime::new(Rc::clone(&program), platform, Default::default());
        let end = runtime.run_test(i);
        let platform: &mut dyn std::any::Any = runtime.platform();
        let memory: &mut Memory = platform.downcast_mut().expect("the one that was given");
        let wanted = end.as_ref().map_or_else(|trap| trap.code().name(), |()| "");
        if found.code() != wanted && !is_rounded(&end) || found.printed != memory.printed.join("\n")
        {
            let error = found.error.as_deref().unwrap_or("it is right");
            wrong.push(format!(
                "{path}, dev: {is_dev}, {:?}: {error}\nwanted: {end:?}\n",
                found.name
            ));
        }
    }
    wrong
}

/// A place that the interpreter gives as 1239.00006 px is 1239 px in Chromium, which counts in 64ths.
fn is_rounded(end: &Result<(), Trap>) -> bool {
    let Err(trap) = end else { return false };
    let text = format!("{trap:?}");
    let mut sides = text.split("side is ").skip(1).map(|rest| {
        let number: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '.')
            .collect();
        number.parse::<f64>().ok()
    });
    let [Some(Some(left)), Some(Some(right))] = [sides.next(), sides.next()] else {
        return false;
    };
    text.contains("px,") && (left - right).abs() < 0.01
}

/// One thing in the accessibility tree.
#[derive(Clone, Debug, PartialEq)]
struct Item {
    role: String,
    label: String,
    value: String,
    states: Vec<String>,
    /// left, top, width, height
    at: [f64; 4],
}

/// Roles whose label comes from the texts in them, which browsers and the interpreter then list or don't.
const NAMED: &[&str] = &[
    "button",
    "link",
    "heading",
    "checkbox",
    "switch",
    "radio",
    "option",
    "tab",
    "menu_item",
    "tree_item",
    "cell",
    "column_header",
    "text",
    "combo_box",
    "text_field",
    "search_field",
];

impl Item {
    fn has_inside(&self, other: &Self) -> bool {
        let [x, y, w, h] = self.at;
        let [left, top, width, height] = other.at;
        left >= x - 3.0
            && top >= y - 3.0
            && left + width <= x + w + 3.0
            && top + height <= y + h + 3.0
    }

    /// `other` is what the interpreter shows.
    fn is_at(&self, other: &Self) -> bool {
        // Glyphs are a little wider in one of them.
        let is_text = matches!(self.role.as_str(), "text" | "heading");
        let near = |i: usize| {
            (self.at[i] - other.at[i]).abs() <= if i == 2 && is_text { 12.0 } else { 6.0 }
        };
        // The interpreter gives the whole view for a text, and the browser only its letters: inside of it, and at its start or at its end if they stick out.
        let start = self.at[0] - other.at[0];
        let end = other.at[0] + other.at[2] - self.at[0] - self.at[2];
        let is_at_a_side = start.abs().min(end.abs()) <= 12.0;
        (0..4).all(near) || self.role == "text" && (is_at_a_side || other.has_inside(self))
    }
}

/// Without texts that belong to something around them.
fn clean(items: Vec<Item>) -> Vec<Item> {
    let mut around: Vec<Item> = Vec::new();
    let mut out = Vec::new();
    for item in items {
        around.retain(|other| other.has_inside(&item));
        let is_named = NAMED.contains(&item.role.as_str());
        let is_nothing = item.role == "group" && item.label.is_empty();
        if is_nothing || item.role == "text" && (!around.is_empty() || item.label.is_empty()) {
            continue;
        }
        if is_named && item.role != "text" {
            around.push(item.clone());
        }
        out.push(item);
    }
    out
}

fn words(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What Chromium tells assistive technology.
fn read(line: &Json) -> Vec<Item> {
    let items = line.as_arr().expect("a list").iter().map(|item| {
        let [role, label, value, states, at] = item.as_arr().expect("a list") else {
            panic!("five things: {item:?}")
        };
        let text = |json: &Json| words(json.as_str().unwrap_or(""));
        let role = text(role);
        let state = |name: &str| {
            let found = states.get(name)?;
            let found = found
                .as_str()
                .map_or_else(|| found.to_string(), str::to_owned);
            let is_unset =
                found == "false" && matches!(name, "selected" | "disabled" | "multiselectable");
            (!is_unset && (name != "level" || role == "heading"))
                .then(|| format!("{name}: {found}"))
        };
        let numbers = at.as_arr().unwrap_or(&[]);
        Item {
            label: text(label),
            value: text(value),
            states: [
                "checked",
                "disabled",
                "expanded",
                "level",
                "multiselectable",
                "selected",
            ]
            .into_iter()
            .filter_map(state)
            .collect(),
            at: std::array::from_fn(|i| numbers.get(i).and_then(Json::as_f64).unwrap_or(0.0)),
            role,
        }
    });
    clean(items.collect())
}

/// What the interpreter does.
fn shown(session: &mut Session) -> Vec<Item> {
    let tristate = |name: &str, value: Tristate| match value {
        Tristate::Unset => None,
        Tristate::Off => Some(format!("{name}: false")),
        Tristate::On => Some(format!("{name}: true")),
        Tristate::Mixed => Some(format!("{name}: mixed")),
    };
    // Tables of the web can't say it.
    let says_several = |item: &&AccessNode| item.several && item.role != Role::Table;
    let tree = session.scene().access_tree();
    let lists: Vec<NodeId> = tree
        .items
        .iter()
        .filter(says_several)
        .map(|item| item.node)
        .collect();
    let mut out = Vec::new();
    for item in session.items() {
        let (point, size) = session.scene().rect(item.node).unwrap_or_default();
        let mut states = Vec::new();
        states.extend(tristate("checked", item.checked));
        states.extend(item.disabled.then(|| "disabled: true".to_owned()));
        states.extend(tristate("expanded", item.expanded));
        states.extend(
            (item.level != 0 && item.role.name() == "heading")
                .then(|| format!("level: {}", item.level)),
        );
        let is_list = lists.contains(&item.node);
        states.extend(is_list.then(|| "multiselectable: true".to_owned()));
        states.extend(item.selected.then(|| "selected: true".to_owned()));
        out.push(Item {
            role: item.role.name().to_owned(),
            label: words(&item.label),
            value: words(&item.value),
            states,
            at: [point.x, point.y, size.width, size.height].map(f64::from),
        });
    }
    clean(out)
}

/// Programs, what is done with them, and the size of their window.
const SHOWN: &[(&str, [u32; 2], &str)] = &[
    ("examples/hello.mos", [900, 700], ""),
    (
        "examples/counter.mos",
        [900, 700],
        r#"click button "More"; click button "More"; click button "Less""#,
    ),
    (
        "examples/todo.mos",
        [900, 700],
        r#"type "New item" "Buy milk"; press enter; click checkbox "Buy milk"; click radio "Done"; click radio "All""#,
    ),
    // Its messages stick to the end.
    ("examples/chat.mos", [900, 700], ""),
    ("examples/files.mos", [900, 700], ""),
    (
        "crates/mosaic_js/tests/programs/entries.mos",
        [900, 700],
        r#"click option "Plum" 1; click option "Apple" 2; click option "Plum" 2; click menu_item "Grid"; click tree_item "Letters""#,
    ),
    (
        "crates/mosaic_c/tests/programs/cells.mos",
        [700, 900],
        r#"click button "Count 3"; click button "Count 4"; click button "Wide"; click button "Most 0"; click button "Most 1"; click button "Placed"; click button "Placed"; click button "Wide"; click button "Count 5"; click button "Count 6"; click button "Count 7""#,
    ),
    ("examples/dashboard.mos", [900, 700], ""),
    (
        "crates/mosaic_js/tests/programs/values.mos",
        [900, 700],
        r#"click button "Next""#,
    ),
    (
        "crates/mosaic_js/tests/from_the_right",
        [900, 700],
        r#"focus slider "Guests"; press left; press up; press right; focus tree_item "Home"; press left; press left; press right; focus tab "Tuesday"; press left; click button "Next page""#,
    ),
    (
        "crates/mosaic_js/tests/programs/both_ways.mos",
        [900, 900],
        r#"focus slider "Guests"; press left; press right; press right; focus slider "Volume"; press right; focus tab "Tuesday"; press left; click button "Next page"; click button "Back"; click combo_box "Size"; press escape; click button "From the left"; focus slider "Guests"; press left; click button "As around it"; click button "From the right""#,
    ),
    (
        "examples/settings.mos",
        [900, 700],
        r#"click radio "Dark"; press tab"#,
    ),
];

/// Assistive technology hears the same from Chromium as from the interpreter, and everything is at the same place, at first and after real clicks and keys.
#[test]
fn shows_the_same() {
    if !common::has_browser() {
        return;
    }
    let mut wrong = Vec::new();
    for (path, [width, height], actions) in SHOWN {
        let app = build(path, &Entry::App, true);
        let setup = Setup {
            size: Size::new(*width as f32, *height as f32),
            ..Setup::default()
        };
        let memory = Box::new(Memory::default());
        let session = Session::start(Rc::clone(&app.program), memory, setup, Default::default());
        let mut session = session.unwrap_or_else(|problem| panic!("{path}: {}", problem.0));
        let mut wanted = vec![shown(&mut session)];
        for action in Action::parse_all(actions).unwrap_or_else(|problem| panic!("{}", problem.0)) {
            session
                .act(&action)
                .unwrap_or_else(|trap| panic!("{path}: {trap:?}"));
            wanted.push(shown(&mut session));
        }
        let folder = app.folder.to_str().expect("a path that is text");
        let found = browser(
            "shows.mjs",
            &[folder, &format!("{width}x{height}"), actions],
        );
        assert_eq!(found.len(), wanted.len(), "{path}");
        for (step, (found, wanted)) in found.iter().map(read).zip(wanted).enumerate() {
            let is_same = |(a, b): (&Item, &Item)| {
                (&a.role, &a.label, &a.value, &a.states) == (&b.role, &b.label, &b.value, &b.states)
                    && a.is_at(b)
            };
            let at = found.iter().zip(&wanted).position(|pair| !is_same(pair));
            if at.is_some() || found.len() != wanted.len() {
                let at = at.unwrap_or(found.len().min(wanted.len()));
                wrong.push(format!(
                    "{path}, step {step}, item {at}:\nfound  {:?}\nwanted {:?}\n",
                    found.get(at),
                    wanted.get(at)
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What the class of a platform view is told and when, what its events do, how large it is, and that it goes with its node.
const PLATFORM: &str = include_str!("golden/platform.txt");

#[test]
fn platform_views() {
    if !common::has_browser() {
        return;
    }
    for is_dev in [true, false] {
        let app = build(
            "crates/mosaic_js/tests/programs/platform.mos",
            &Entry::App,
            is_dev,
        );
        let class = include_str!("programs/meter.mjs");
        std::fs::write(app.folder.join("meter.mjs"), class).expect("a file");
        let folder = app.folder.to_str().expect("a path that is text");
        let found = browser("platform.mjs", &[folder]);
        assert_eq!(found.len(), PLATFORM.lines().count());
        for (found, wanted) in found.iter().zip(PLATFORM.lines()) {
            let wanted = Json::parse(wanted).expect("a line of JSON");
            assert_eq!(*found, wanted, "dev: {is_dev}");
        }
    }
}

/// What visitors of several kinds see before the script runs, and how much of it the script keeps.
const PAGES: &str = include_str!("golden/pages.txt");

#[test]
fn first_screens() {
    let app = build(
        "crates/mosaic_js/tests/programs/pages.mos",
        &Entry::App,
        false,
    );
    // Nothing can ever happen in this one.
    let hello = build("examples/hello.mos", &Entry::App, false);
    let read = |app: &App| std::fs::read_to_string(app.folder.join("index.html")).expect("a page");
    assert!(read(&hello).contains("Hello, world</p>"));
    assert!(!read(&hello).contains("<script") && !hello.folder.join("app.js").exists());
    if !common::has_browser() {
        return;
    }
    let folder = app.folder.to_str().expect("a path that is text");
    let found = browser("first.mjs", &[folder, "/", "/about", "/bird/Wren"]);
    let wanted: Vec<_> = PAGES
        .lines()
        .map(|line| Json::parse(line).expect("a line of JSON"))
        .collect();
    assert_eq!(found, wanted, "{folder}");
}

/// The runtime finds out what pressed, and tells of a full storage, only in programs that ask.
#[test]
fn a_page_has_only_what_it_asks_for() {
    for (path, asks) in [
        ("examples/todo.mos", false),
        ("crates/mosaic_js/tests/programs/asks.mos", true),
    ] {
        let app = build(path, &Entry::App, true);
        let script = std::fs::read_to_string(app.folder.join("app.js")).expect("a script");
        assert!(script.contains("localStorage"), "{path}");
        for part in ["e._kind = ", "setContext(keeping"] {
            assert_eq!(script.contains(part), asks, "{path}: {part}");
        }
    }
}

/// The files in a folder, given from the folder of the project.
fn files_in(folder: &str) -> Vec<String> {
    let files = std::fs::read_dir(repository().join(folder)).expect("a folder");
    let name = |file: std::io::Result<std::fs::DirEntry>| file.expect("a file").file_name();
    files
        .map(|file| format!("{folder}/{}", name(file).to_string_lossy()))
        .collect()
}

/// The same function gives views in several places.
#[test]
fn views_from_a_function_start() {
    if !common::has_browser() {
        return;
    }
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/browser");
    let path = "crates/mosaic_js/tests/programs/again.mos";
    for is_dev in [true, false] {
        let app = build(path, &Entry::App, is_dev);
        let page = app.folder.to_str().expect("a path that is text");
        common::node(&folder, "run.mjs", &["open", page]);
    }
}

/// Every example starts without a message in the console, in the builds that people get.
#[test]
fn examples_start() {
    if !common::has_browser() {
        return;
    }
    let mut paths: Vec<String> = files_in("examples")
        .into_iter()
        .filter(|path| path.ends_with(".mos"))
        .collect();
    paths.extend(
        ["examples/apps", "examples/ports"]
            .into_iter()
            .flat_map(files_in),
    );
    // The first needs a library in C, the second a picture from the web. The others show nothing alone.
    let left_out = [
        "sqlime",
        "album.mos",
        "checkout.mos",
        "invite_row.mos",
        "kernels.mos",
    ];
    paths.retain(|path| !left_out.iter().any(|name| path.ends_with(name)));
    paths.sort();
    if !is_all() {
        paths.truncate(6);
    }
    let apps: Vec<App> = paths
        .iter()
        .map(|path| build(path, &Entry::App, false))
        .collect();
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/browser");
    let mut args = vec!["run.mjs", "open"];
    args.extend(
        apps.iter()
            .map(|app| app.folder.to_str().expect("a path that is text")),
    );
    // It fails if there is any message, and prints them.
    common::node(&folder, args[0], &args[1..]);
}
