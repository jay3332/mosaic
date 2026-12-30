//! Programs with views do and show the same as in the interpreter: in Chromium, and as far as it goes in Node with a small DOM, for which nothing has to be installed.
//! Without Playwright, only that is tested.
//!
//! `MOSAIC_ALL=1` takes all examples and all modules of the standard library, which takes some minutes.

mod common;
#[path = "../../mosaic_interp/tests/library/sockets/joined.rs"]
mod joined;
#[path = "../../mosaic_interp/tests/library/media/joined.rs"]
mod media;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use std::sync::LazyLock;

use common::app::{
    App, Outcome, browser, build, compile, repository, run_tests, run_tests_in_node,
};
use mosaic_abi::{Role, Tristate};
use mosaic_base::json::Json;
use mosaic_interp::platform::Memory;
use mosaic_interp::tools::{Action, Session, Setup};
use mosaic_interp::{Runtime, Trap, Warning};
use mosaic_js::Entry;
use mosaic_scene::{AccessNode, NodeId, Size};

fn is_all() -> bool {
    std::env::var_os("MOSAIC_ALL").is_some_and(|value| value == "1")
}

/// Its rules ask for the width of a container, and in Node no such query is ever true.
const ASKS_CONTAINER: &str = "a_rule_in_a_view_that_is_given.mos";

/// The programs that check the model of the specification print what the model says, in both kinds of builds.
#[test]
fn scenarios() {
    if common::has_browser() {
        check_scenarios(run_tests, &[]);
    }
}

/// The same without a browser.
#[test]
fn scenarios_in_node() {
    check_scenarios(run_tests_in_node, &[ASKS_CONTAINER]);
}

fn check_scenarios(run: fn(&[App]) -> Vec<Vec<Outcome>>, without: &[&str]) {
    let folder = "spec/model/scenarios";
    let mut names: Vec<String> = std::fs::read_dir(repository().join(folder))
        .expect("the scenarios")
        .map(|file| {
            file.expect("a file")
                .file_name()
                .into_string()
                .expect("a name")
        })
        .filter(|name| name.ends_with(".mos") && !without.contains(&name.as_str()))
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
            if found.trim() != wanted.trim() {
                wrong.push(format!("{name}:\nfound\n{found}\nwanted\n{wanted}\n"));
            }
        }
        assert!(wrong.is_empty(), "is_dev: {is_dev}\n{}", wrong.join("\n"));
    }
}

/// Examples and modules of the standard library whose `test` blocks are run.
const TESTED: &[&str] = &[
    "crates/mosaic_js/tests/programs/views.mos",
    "crates/mosaic_js/tests/programs/windows.mos",
    "crates/mosaic_js/tests/programs/states.mos",
    "crates/mosaic_interp/tests/library/background.mos",
    "crates/mosaic_interp/tests/library/arrivals.mos",
    "crates/mosaic_interp/tests/library/media.mos",
    "crates/mosaic_interp/tests/library/microphone.mos",
    "crates/mosaic_interp/tests/library/player_bar.mos",
    "crates/mosaic_interp/tests/library/video.mos",
    "crates/mosaic_interp/tests/library/camera.mos",
    "crates/mosaic_interp/tests/library/location.mos",
    "crates/mosaic_interp/tests/library/secrets.mos",
    "crates/mosaic_interp/tests/library/secrets_printed.mos",
    "crates/mosaic_interp/tests/library/sockets.mos",
    "crates/mosaic_interp/tests/library/answers_in_parts.mos",
    "crates/mosaic_interp/tests/library/streams_and_uploads.mos",
    "crates/mosaic_c/tests/programs/works.mos",
    "crates/mosaic_c/tests/programs/first.mos",
    "crates/mosaic_c/tests/programs/until.mos",
    "crates/mosaic_interp/tests/library/direction.mos",
    "crates/mosaic_interp/tests/library/options.mos",
    "crates/mosaic_interp/tests/library/own_sizes.mos",
    "crates/mosaic_js/tests/programs/defaults.mos",
    "examples/counter.mos",
    "examples/todo.mos",
    "examples/apps/notes",
    "examples/apps/board",
    "examples/ports/seven_guis",
    "std/ui/pickers.mos",
    "crates/mosaic_interp/tests/library/tests.mos",
    "crates/mosaic_interp/tests/library/titles.mos",
    "crates/mosaic_interp/tests/library/routes.mos",
    "crates/mosaic_interp/tests/library/binary.mos",
    "crates/mosaic_interp/tests/library/bodies.mos",
    "crates/mosaic_interp/tests/library/fixed_lists.mos",
    "crates/mosaic_interp/tests/library/keys.mos",
    "crates/mosaic_interp/tests/library/self_hovered.mos",
    "crates/mosaic_interp/tests/library/hover_moved.mos",
    "crates/mosaic_interp/tests/library/selfs.mos",
    "crates/mosaic_interp/tests/library/case_numbers.mos",
    "crates/mosaic_interp/tests/library/compression.mos",
    "crates/mosaic_interp/tests/library/csv.mos",
    "crates/mosaic_interp/tests/library/hash.mos",
    "crates/mosaic_interp/tests/library/lent.mos",
    "crates/mosaic_interp/tests/library/lent_places.mos",
    "crates/mosaic_interp/tests/library/lent_states.mos",
    "crates/mosaic_interp/tests/library/parts.mos",
    "crates/mosaic_interp/tests/library/paths.mos",
    "crates/mosaic_interp/tests/library/disk.mos",
    "crates/mosaic_interp/tests/library/site_files.mos",
    "crates/mosaic_interp/tests/library/guarded.mos",
    "crates/mosaic_interp/tests/library/presses.mos",
    "crates/mosaic_interp/tests/library/key_up.mos",
    "crates/mosaic_interp/tests/library/shortcuts.mos",
    "crates/mosaic_interp/tests/library/selections.mos",
    "crates/mosaic_interp/tests/library/pulled.mos",
    "crates/mosaic_interp/tests/library/said.mos",
    "crates/mosaic_interp/tests/library/full.mos",
    "crates/mosaic_interp/tests/library/full_each.mos",
    "crates/mosaic_interp/tests/library/awake.mos",
    "crates/mosaic_interp/tests/library/more_windows.mos",
    "crates/mosaic_interp/tests/library/felt.mos",
    "crates/mosaic_interp/tests/library/spoken.mos",
    "crates/mosaic_interp/tests/library/later.mos",
    "crates/mosaic_interp/tests/library/asked.mos",
    "crates/mosaic_interp/tests/library/opened.mos",
    "crates/mosaic_interp/tests/library/guards.mos",
    "crates/mosaic_interp/tests/library/keeping.mos",
    "crates/mosaic_interp/tests/library/passed_on.mos",
    "crates/mosaic_interp/tests/library/keyed.mos",
    "crates/mosaic_interp/tests/library/today.mos",
    "crates/mosaic_interp/tests/library/looking.mos",
    "crates/mosaic_interp/tests/library/waiting.mos",
    "crates/mosaic_interp/tests/library/trait_constants.mos",
    "crates/mosaic_interp/tests/library/trait_types.mos",
    "crates/mosaic_interp/tests/library/traits_above.mos",
    "crates/mosaic_interp/tests/library/sign_traits.mos",
    "crates/mosaic_interp/tests/library/view_lets.mos",
    "crates/mosaic_interp/tests/library/unread_lets.mos",
    "crates/mosaic_interp/tests/library/stops.mos",
    "crates/mosaic_c/tests/programs/blocks.mos",
];
/// These need a browser: most of them ask where something is.
const PLACED: &[&str] = &[
    "crates/mosaic_js/tests/programs/sizes.mos",
    "crates/mosaic_interp/tests/library/own_parts.mos",
    "crates/mosaic_interp/tests/library/scroll_places.mos",
    "crates/mosaic_interp/tests/library/holds.mos",
    "crates/mosaic_interp/tests/library/pressed_at.mos",
    "crates/mosaic_interp/tests/library/control_taps.mos",
    "crates/mosaic_interp/tests/library/zooming.mos",
    "crates/mosaic_interp/tests/library/page_scroll.mos",
    "crates/mosaic_interp/tests/library/carrying.mos",
    "crates/mosaic_interp/tests/library/waits_for_views.mos",
    "crates/mosaic_interp/tests/library/gamepad.mos",
    "crates/mosaic_interp/tests/library/table_keys.mos",
    "crates/mosaic_interp/tests/library/large_text.mos",
    // The browser reads the pictures.
    "crates/mosaic_interp/tests/library/pictures.mos",
    "crates/mosaic_interp/tests/library/pasting.mos",
];
/// The rest of what the interpreter tests of the library.
const OF_THE_LIBRARY: &[&str] = &[
    "crates/mosaic_interp/tests/library/answers.mos",
    "crates/mosaic_interp/tests/library/arms.mos",
    "crates/mosaic_interp/tests/library/ask.mos",
    "crates/mosaic_interp/tests/library/ask_alone.mos",
    "crates/mosaic_interp/tests/library/bits.mos",
    "crates/mosaic_interp/tests/library/braces.mos",
    "crates/mosaic_interp/tests/library/can_hover.mos",
    "crates/mosaic_interp/tests/library/contexts.mos",
    "crates/mosaic_interp/tests/library/focus.mos",
    "crates/mosaic_interp/tests/library/grids.mos",
    "crates/mosaic_interp/tests/library/handled.mos",
    "crates/mosaic_interp/tests/library/inline_lists.mos",
    "crates/mosaic_interp/tests/library/keys_in_gestures.mos",
    "crates/mosaic_interp/tests/library/lazy.mos",
    "crates/mosaic_interp/tests/library/locale_views.mos",
    "crates/mosaic_interp/tests/library/meanwhile.mos",
    "crates/mosaic_interp/tests/library/measure.mos",
    "crates/mosaic_interp/tests/library/moments.mos",
    "crates/mosaic_interp/tests/library/open_services.mos",
    "crates/mosaic_interp/tests/library/optional_views.mos",
    "crates/mosaic_interp/tests/library/other_themes.mos",
    "crates/mosaic_interp/tests/library/passwords.mos",
    "crates/mosaic_interp/tests/library/rest.mos",
    "crates/mosaic_interp/tests/library/seams.mos",
    "crates/mosaic_interp/tests/library/scrolls.mos",
    "crates/mosaic_interp/tests/library/service_generics.mos",
    "crates/mosaic_interp/tests/library/sorting.mos",
    "crates/mosaic_interp/tests/library/taken_apart.mos",
    "crates/mosaic_interp/tests/library/text_parts.mos",
    "crates/mosaic_interp/tests/library/tristate.mos",
    "crates/mosaic_interp/tests/library/views.mos",
    "crates/mosaic_interp/tests/library/without_a_view.mos",
    "crates/mosaic_interp/tests/library/written.mos",
];
const TESTED_TOO: &[&str] = &[
    "examples/checkout.mos",
    "examples/kernels.mos",
    "examples/memos.mos",
    "examples/mentions.mos",
    "examples/pomodoro.mos",
    "examples/receipts.mos",
    "examples/settings.mos",
    "examples/sketch.mos",
    "examples/apps/calendar",
    "examples/apps/chat",
    "examples/apps/commander",
    "examples/apps/orders",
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

/// Tests that print something else on a page because of what pages can't do: the file, the name, what is printed there, and why.
const OTHERWISE: &[(&str, &str, &str, &str)] = &[
    (
        "library/measure.mos",
        "the same as in a drawing",
        "",
        "a browser paints with its next frame, and a test doesn't wait for that",
    ),
    (
        "library/rest.mos",
        "a scroll that a key moves",
        "scroll: 80px 80px 80px",
        "a browser moves a scroll by itself, so in a test it is at its end at once",
    ),
    (
        "library/secrets_printed.mos",
        "a line that is printed",
        "Bearer tok_4f9a81, pin tok\ntok_of_a_test",
        "a page never keeps a secret, so what is given to `set` is a text like any other",
    ),
    (
        "library/views.mos",
        "a drawing",
        "",
        "a browser paints with its next frame, and a test doesn't wait for that",
    ),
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
    for path in TESTED.iter().chain(PLACED).chain(more) {
        for is_dev in [true, false] {
            wrong.extend(differences(path, is_dev, run_tests, &[]));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The rules of sockets, with connections that the tests play.
#[test]
fn socket_rules() {
    rules(&joined::socket_rules_file());
}

/// The rules of players and sounds, with recordings that the tests play.
#[test]
fn media_rules() {
    rules(&media::media_rules_file());
}

fn rules(path: &std::path::Path) {
    let path = path.to_str().expect("a path that is a text");
    let mut wrong = differences(path, true, run_tests_in_node, &[]);
    if common::has_browser() {
        for is_dev in [true, false] {
            wrong.extend(differences(path, is_dev, run_tests, &[]));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Any other programs, to look into something: `FILE=…,…`.
#[test]
#[ignore = "needs a file"]
fn test_blocks_of_a_file() {
    let files = std::env::var("FILE").expect("FILE has the paths of programs");
    let mut wrong = Vec::new();
    for path in files.split(',') {
        for is_dev in [true, false] {
            wrong.extend(differences(path, is_dev, run_tests, &[]));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Tests that ask for exact places or for sizes in `%`, for places in something that is rotated, or for what is on its way. Only a browser knows those.
const EXACT: &[&str] = &[
    "what a layout does with its children takes no time, also where they move",
    "the pointer in a view is where it is without what turns it, and arrows are steps",
    "a view with a direction lays out what is in it",
    "the pointer, keys, scrolling and places go by the direction of the view",
    "layers go beside a view by its direction, and have it inside",
    "children of a layout keep the widths that they have themselves",
    "a layout can make its children wider than they want to be",
    "the days of a week have the same width, also in a window that was wider",
    "whatever goes by the width, there is as much room beside it",
    "in a scroll, which has no height of its own, there is none",
    "padding counts, and the columns of a grid don't",
    "what is as high as its content gets nothing from what goes by its height",
    "a link with the focus is scrolled into sight",
    "limits of a child count more than the height that a layout gives",
    "moves a card with the keyboard, and takes it back",
    "drags a card between two others in another column",
    "a card goes to the end when it is let go below the others",
    "taking back that a card was moved keeps what came after it",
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

/// The message of an `expect` that asks for `none` has both sides, as in the interpreter.
#[test]
fn a_failure_says_what_is_there_instead_of_none() {
    let app = build(
        "crates/mosaic_c/tests/programs/blocks.mos",
        &Entry::Tests,
        true,
    );
    let found = run_tests_in_node(&[app]).remove(0);
    for (name, wanted) in [
        (
            "a text is there",
            "the left side is \"item 2\", the right side is none",
        ),
        (
            "an entry is there",
            "the left side is [1, 2], the right side is none",
        ),
        (
            "a value of a variable is there",
            "the left side is (3, \"three\"), the right side is none",
        ),
    ] {
        let test = found.iter().find(|test| test.name == name);
        let error = test.and_then(|test| test.error.as_deref());
        assert!(
            error.is_some_and(|error| error.contains(wanted)),
            "{name}: {error:?}"
        );
    }
}

/// Any other program, or all in a folder, to look into something: `FILE=…`.
#[test]
#[ignore = "needs a file"]
fn test_blocks_of_a_file_in_node() {
    let file = std::env::var("FILE").expect("FILE is the path of a program");
    let mut files = vec![file.clone()];
    if let Ok(folder) = std::fs::read_dir(&file) {
        let paths = folder.map(|file| file.expect("a file").path());
        let paths = paths.filter(|path| path.extension().is_some_and(|end| end == "mos"));
        files = paths.map(|path| path.display().to_string()).collect();
        files.sort();
    }
    let all = files.iter();
    let wrong: Vec<String> = all
        .flat_map(|path| differences(path, true, run_tests_in_node, &[]))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Any other program, to look into something: `FILE=…`, or several with commas between them.
#[test]
#[ignore = "needs a file"]
fn blocks_of_a_file() {
    let files = std::env::var("FILE").expect("FILE is the path of a program");
    let mut wrong = Vec::new();
    for path in files.split(',') {
        for is_dev in [true, false] {
            wrong.extend(differences(path, is_dev, run_tests, &[]));
        }
    }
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
        let warnings = runtime.warnings().to_vec();
        let platform: &mut dyn std::any::Any = runtime.platform();
        let memory: &mut Memory = platform.downcast_mut().expect("the one that was given");
        let mut printed = memory.printed.join("\n");
        let mut why = "";
        for (file, name, on_pages, reason) in OTHERWISE {
            if path.ends_with(file) && found.name == *name {
                (printed, why) = ((*on_pages).to_owned(), *reason);
            }
        }
        let wanted = end.as_ref().map_or_else(|trap| trap.code().name(), |()| "");
        let code = if only_warns(found, &warnings) {
            ""
        } else {
            found.code()
        };
        if code != wanted && !is_rounded(&end) || found.printed != printed {
            let error = found.error.as_deref().unwrap_or("it is right");
            let lines = |text: &str| -> Vec<String> { text.lines().map(str::to_owned).collect() };
            let (left, right) = (lines(&found.printed), lines(&printed));
            let mut both = (0..left.len().max(right.len())).map(|i| (left.get(i), right.get(i)));
            let other = both.find(|(found, wanted)| found != wanted);
            wrong.push(format!(
                "{path}, dev: {is_dev}, {:?}: {error}\nwanted: {end:?}\nprinted and wanted: {other:?} {why}\n",
                found.name
            ));
        }
    }
    wrong
}

/// Whether a page says nothing but what the interpreter warns of too, which a page writes with the code before it.
fn only_warns(found: &Outcome, warnings: &[Warning]) -> bool {
    let is_known = |line: &str| {
        let said = line
            .strip_prefix("warning: ")
            .and_then(|line| line.split_once(": "));
        said.is_some_and(|(_, said)| warnings.iter().any(|warning| warning.message == said))
    };
    found
        .error
        .as_deref()
        .is_some_and(|error| error.lines().all(is_known))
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

/// The same for the rest of the library's tests. All are reported, even if a page of one can't be built.
#[test]
fn test_blocks_of_the_library() {
    if !common::has_browser() {
        return;
    }
    let mut wrong = Vec::new();
    for path in OF_THE_LIBRARY {
        for is_dev in [true, false] {
            let run = || differences(path, is_dev, run_tests, &[]);
            match std::panic::catch_unwind(run) {
                Ok(found) => wrong.extend(found),
                Err(_) => wrong.push(format!("{path}, dev: {is_dev}: no page, see above")),
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Files of the library's tests that can't run on a page, and why.
const NOT_ON_PAGES: &[&str] = &[
    // A browser knows how large the pictures of a video are only when it has loaded them.
    "moving.mos",
];

/// A file of the library's tests that no test names never runs on a page.
#[test]
fn each_file_of_the_library_is_run() {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let tests = [
        include_str!("views.rs"),
        include_str!("tests.rs"),
        include_str!("library.rs"),
    ];
    let mut forgotten = Vec::new();
    for entry in std::fs::read_dir(here.join("../mosaic_interp/tests/library")).unwrap() {
        let name = entry.unwrap().file_name().into_string().unwrap();
        let ways = [format!("library/{name}\""), format!("\"{name}\"")];
        let is_named = tests
            .iter()
            .any(|test| ways.iter().any(|way| test.contains(way)));
        if name.ends_with(".mos") && !is_named && !NOT_ON_PAGES.contains(&name.as_str()) {
            forgotten.push(name);
        }
    }
    forgotten.sort();
    assert_eq!(forgotten, [""; 0], "add them to a list in `views.rs`");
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
    /// The labels of what is inside, if it is called what is written in it.
    inside: Vec<String>,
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

impl std::fmt::Display for Item {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [x, y, width, height] = self.at.map(f64::round);
        write!(f, "{} {:?}", self.role, self.label)?;
        if !self.value.is_empty() {
            write!(f, " = {:?}", self.value)?;
        }
        write!(
            f,
            " {} at {x} {y}, {width} by {height}",
            self.states.join(", ")
        )
    }
}

impl Item {
    /// `other` is what the interpreter shows.
    fn is_same(&self, other: &Self) -> bool {
        // Browsers also count everything inside that has a label of its own.
        let mut label = self.label.clone();
        for inside in self.inside.iter().filter(|inside| !inside.is_empty()) {
            if label.matches(inside).count() > other.label.matches(inside).count() {
                label = words(&label.replacen(inside, "", 1));
            }
        }
        (&self.role, &self.value, &self.states) == (&other.role, &other.value, &other.states)
            && label == other.label
            && self.is_at(other)
    }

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
        // WebKitGTK makes each letter a whole number of pixels wide, which moves what is beside it too.
        let is_rounded = common::engine() == "webkit";
        let near = |i: usize| {
            let is_wide = i == 2 && is_text || i.is_multiple_of(2) && is_rounded;
            (self.at[i] - other.at[i]).abs() <= if is_wide { 12.0 } else { 6.0 }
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
    // Their places in the list.
    let mut around: Vec<usize> = Vec::new();
    let mut out: Vec<Item> = Vec::new();
    for item in items {
        around.retain(|other| out[*other].has_inside(&item));
        if item.role != "text" {
            for other in &around {
                out[*other].inside.push(item.label.clone());
            }
        }
        let is_nothing = item.role == "group" && item.label.is_empty();
        let is_part = matches!(item.role.as_str(), "text" | "image") && !around.is_empty();
        if is_nothing || is_part || item.role == "text" && item.label.is_empty() {
            continue;
        }
        if NAMED.contains(&item.role.as_str()) && item.role != "text" {
            around.push(out.len());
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
            // A button that stays pressed is one that is checked.
            states: [
                "checked",
                "disabled",
                "expanded",
                "level",
                "multiselectable",
                "pressed",
                "selected",
            ]
            .into_iter()
            .filter_map(state)
            .map(|state| state.replace("pressed", "checked"))
            .collect(),
            inside: Vec::new(),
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
        // Browsers have one place for both.
        let is_described = item.value.is_empty() && matches!(item.role.name(), "image" | "group");
        let value = if is_described {
            &item.hint
        } else {
            &item.value
        };
        out.push(Item {
            role: item.role.name().to_owned(),
            label: words(&item.label),
            value: words(value),
            states,
            inside: Vec::new(),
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
        "crates/mosaic_js/tests/programs/functions.mos",
        [900, 700],
        r#"click button "More"; click button "More""#,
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
        "crates/mosaic_js/tests/programs/sometimes.mos",
        [900, 700],
        r#"click button "Problem"; click button "Wide"; click button "Problem"; click button "Wide""#,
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
    for (path, size, actions) in SHOWN {
        let app = build(path, &Entry::App, true);
        wrong.extend(shown_differently(path, &app, *size, actions));
    }
    if is_all() {
        // `MOSAIC_ONLY=player` takes only the programs with that in their paths.
        let part = std::env::var("MOSAIC_ONLY").unwrap_or_default();
        for path in EXAMPLES.iter().filter(|path| path.contains(&part)) {
            let app = AssertUnwindSafe(build(path, &Entry::App, true));
            for size in [[1100, 800], [390, 844]] {
                // One that can't be shown says nothing about the others.
                let shown = catch_unwind(|| shown_differently(path, &app, size, ""));
                wrong.extend(shown.unwrap_or_else(|problem| {
                    let text = problem.downcast_ref::<String>().cloned();
                    vec![format!("{path}: {}", text.unwrap_or_default())]
                }));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The compiler makes a page of each of them. Much of what it takes for granted about its own work is asked only here.
#[test]
fn every_example_is_a_page() {
    let threads = std::thread::available_parallelism().map_or(2, usize::from);
    let fails = |path: &str| catch_unwind(|| compile(path, &Entry::App, true)).is_err();
    let (all, fails) = (&*EXAMPLES, &fails);
    let wrong: Vec<&String> = std::thread::scope(|scope| {
        let part = |i: usize| all.iter().skip(i).step_by(threads);
        let some = |i: usize| move || part(i).filter(|path| fails(path)).collect::<Vec<_>>();
        let running: Vec<_> = (0..threads).map(|i| scope.spawn(some(i))).collect();
        let ends = running.into_iter().map(|one| one.join().expect("a list"));
        ends.flatten().collect()
    });
    assert!(wrong.is_empty(), "these can't be made: {wrong:?}");
}

/// Every program in `examples`, and a page with every component of the library.
static EXAMPLES: LazyLock<Vec<String>> = LazyLock::new(|| {
    let mut all = Vec::new();
    for folder in ["examples", "examples/apps", "examples/ports"] {
        let entries = std::fs::read_dir(repository().join(folder)).expect("a folder");
        for entry in entries {
            let path = entry.expect("a file").path();
            // Without an `app`, there is nothing to open.
            let is_app = |file: &std::path::Path| {
                std::fs::read_to_string(file).is_ok_and(|text| text.contains("\napp "))
            };
            if path.join("mosaic.toml").exists() || is_app(&path) {
                let path = path.strip_prefix(repository()).expect("a path in it");
                all.push(
                    path.to_str()
                        .expect("a path that is text")
                        .replace('\\', "/"),
                );
            }
        }
    }
    all.sort();
    let gallery = repository().join("crates/mosaic_tools/src/docs/gallery.mos");
    let gallery = std::fs::read_to_string(gallery).expect("a file");
    // Pages can't show things in space yet.
    let parts = (gallery.split("\n\n")).filter(|part| !part.contains(" Scene3D("));
    let gallery = parts.collect::<Vec<_>>().join("\n\n");
    let app = "\napp Shown {\n  window Main {\n    Scroll(size: .fill) { Gallery() }\n  }\n}\n";
    let file = common::folder("gallery").join("gallery.mos");
    std::fs::write(&file, gallery + app).expect("a file");
    all.push(file.to_str().expect("a path that is text").into());
    all
});

/// Where a browser shows something else than the interpreter in a window of this size, at the start and after each action: the first item of each step.
fn shown_differently(
    path: &str,
    app: &App,
    [width, height]: [u32; 2],
    actions: &str,
) -> Vec<String> {
    // This one is built without `navigator.storage`, which Safari has.
    if common::engine() == "webkit" && path.ends_with("files.mos") {
        return Vec::new();
    }
    let setup = Setup {
        size: Size::new(width as f32, height as f32),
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
    let mut wrong = Vec::new();
    for (step, (found, wanted)) in found.iter().map(read).zip(wanted).enumerate() {
        let mut found = found;
        // Where a program doesn't say which part is the main one, its page does, for people who jump to it.
        if !wanted.iter().any(|item| item.role == "main") {
            let at = (found.iter()).position(|item| item.role == "main" && item.label.is_empty());
            at.map(|at| found.remove(at));
        }
        let mut pairs = found.iter().zip(&wanted);
        let at = pairs.position(|(found, wanted)| !found.is_same(wanted));
        if at.is_some() || found.len() != wanted.len() {
            // Both lists as a whole are next to the page, for a tool that compares files.
            for (name, list) in [("found", &found), ("wanted", &wanted)] {
                let lines: String = list.iter().map(|item| format!("{item}\n")).collect();
                let name = format!("{width}x{height}_{step}.{name}");
                std::fs::write(app.folder.join(name), lines).expect("a file");
            }
            let at = at.unwrap_or(found.len().min(wanted.len()));
            wrong.push(format!(
                "{path} in {width}x{height}, step {step}, item {at}:\nfound  {:?}\nwanted {:?}\n",
                found.get(at),
                wanted.get(at)
            ));
        }
    }
    wrong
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

/// `on stop` of the app runs once, knows what has happened, and finds everything as the stop has left it. The page stays as it was.
#[test]
fn the_last_moment() {
    if !common::has_browser() {
        return;
    }
    for is_dev in [true, false] {
        let path = "crates/mosaic_js/tests/programs/stop.mos";
        let app = build(path, &Entry::App, is_dev);
        let folder = app.folder.to_str().expect("a path that is text");
        let found = browser("stop.mjs", &[folder]);
        let what = "6 is outside of a list with 3 items";
        let problem = format!("made late; list.index at true: {what}");
        let wanted = [
            Json::from("abcdef 1"),
            Json::from(problem),
            Json::from("abc"),
            Json::Arr(vec![Json::from(format!("Error: list.index: {what}"))]),
        ];
        assert_eq!(found, [Json::Arr(wanted.to_vec())], "dev: {is_dev}");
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

/// What needs the day or the size of a text is left out alone. Nothing moves when it comes, and the script keeps everything else.
#[test]
fn first_screens_with_places_left_out() {
    let path = "crates/mosaic_js/tests/programs/day.mos";
    let app = build(path, &Entry::App, false);
    if !common::has_browser() {
        return;
    }
    let folder = app.folder.to_str().expect("a path that is text");
    let found = browser("left_out.mjs", &[folder, "/", "/week", "/names", "/notes"]);
    let notes: Vec<String> = (1..=30).map(|i| format!("\"Note {i}\"")).collect();
    let seen = [
        "[\"Letters\",\"2 letters\",\"The week\"]".to_owned(),
        "[\"The week\",\"Shop\",\"at the canal\",\"The end\"]".to_owned(),
        "[\"Names\"]".to_owned(),
        format!("[\"Notes\",{}]", notes.join(",")),
    ];
    // Each in a wide and a small window.
    let seen: Vec<&String> = seen.iter().flat_map(|seen| [seen, seen]).collect();
    assert_eq!(found.len(), seen.len(), "{folder}: {found:?}");
    let mut wrong = Vec::new();
    for (page, seen) in found.iter().zip(seen) {
        let Json::Arr(parts) = page else {
            panic!("no list: {page}")
        };
        let [_, _, before, moved, kept, all, more, is_hidden, problems] = parts.as_slice() else {
            panic!("something else: {page}")
        };
        let is_right = &before.to_string() == seen
            && moved == &Json::Num(0.0)
            && kept == all
            && !matches!(more, Json::Arr(texts) if texts.is_empty())
            && is_hidden == &Json::Bool(false)
            && problems.to_string() == "[]";
        if !is_right {
            wrong.push(format!("{page}\n  has to show first: {seen}"));
        }
    }
    assert!(wrong.is_empty(), "{folder}:\n{}", wrong.join("\n"));
}

/// The runtime finds out what pressed, and tells of a full storage, only in programs that ask.
#[test]
fn a_page_has_only_what_it_asks_for() {
    let (kind, full) = ("e._kind = ", "setContext(keeping");
    for (path, asks) in [
        // Their fields ask what pressed them.
        ("examples/todo.mos", [true, false]),
        ("examples/pomodoro.mos", [true, false]),
        ("examples/counter.mos", [false, false]),
        ("crates/mosaic_js/tests/programs/asks.mos", [true, true]),
    ] {
        let app = build(path, &Entry::App, true);
        let script = std::fs::read_to_string(app.folder.join("app.js")).expect("a script");
        let keeps = path != "examples/counter.mos";
        assert_eq!(script.contains("localStorage"), keeps, "{path}");
        assert_eq!(
            [kind, full].map(|part| script.contains(part)),
            asks,
            "{path}"
        );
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
