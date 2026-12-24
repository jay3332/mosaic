//! Random programs in random states, against the same views with the values that they should have then. The mouse and the keyboard are real ones: the browser
//! first says what is hovered, pressed and focused, and then what everything looks like.

use std::collections::{HashMap, HashSet};
use std::fmt::Write;
use std::path::Path;

use mosaic_abi::{Interaction, PropId};
use mosaic_base::json::Json;
use mosaic_ir::ThemeId;
use mosaic_js::css::{Css, Options, page};

use super::browser;
use super::program::{Made, WIDTHS};
use super::shown::{Page, State, Views, script, takes_drops};
use super::trees::Rng;

/// What a page needs besides its style sheet.
const HEAD: &str = "<!doctype html><meta charset=utf-8>";
const MORE: &str =
    "body{color:#123}[data-k=Layer]{position:fixed;inset-inline-start:0;inset-block-start:0}";
/// States of each page.
const STATES: usize = 4;

/// A state, and what the browser has to do for it.
struct Scene {
    state: State,
    /// For the script: `data-dark`, the mouse, how often the Tab key is pressed.
    orders: String,
}

fn scene(page: &Page<'_>, sets_dark: bool, can_claim: bool, rng: &mut Rng) -> Scene {
    let made = page.made;
    let width = rng.pick(&WIDTHS) - rng.pick(&[0.0, 1.0, 120.0]);
    let (device, less) = (rng.chance(40), rng.chance(20));
    let chosen = if sets_dark {
        rng.pick(&["null", "'0'", "'1'"])
    } else {
        "null"
    };
    let cells = page.instances.iter().map(|instance| {
        let own = made
            .cells
            .iter()
            .filter(|(comp, ..)| *comp == instance.comp);
        own.map(|(_, id, holds)| (*id, made.content(*holds, rng)))
            .collect::<HashMap<_, _>>()
    });
    let mut state = State {
        window: width,
        is_dark: device && chosen != "'0'" || chosen == "'1'",
        less_motion: less,
        cells: cells.collect(),
        ..State::default()
    };
    let mouse = if rng.chance(85) {
        let target = rng.below(page.shown.len());
        let part = [rng.pick(&[0.1, 0.5, 0.9]), rng.pick(&[0.1, 0.5, 0.9])];
        format!("[{target},{},{},{}]", part[0], part[1], rng.chance(40))
    } else {
        "null".into()
    };
    let flags = |prop| -> String {
        let all = (0..page.shown.len()).filter(|id| page.flag(*id, prop, &state));
        all.map(|id| format!("{id},")).collect()
    };
    // Something is dragged over a view, or a gesture has claimed the press.
    let dragged = if rng.chance(30) {
        rng.below(page.shown.len())
    } else {
        usize::MAX
    };
    let is_target = page
        .shown
        .get(dragged)
        .is_some_and(|shown| takes_drops(shown.node));
    let over = if is_target {
        dragged.to_string()
    } else {
        "null".into()
    };
    let held = if can_claim && rng.chance(60) {
        rng.below(page.shown.len()).to_string()
    } else {
        "null".into()
    };
    let tabs = if rng.chance(40) { 1 + rng.below(4) } else { 0 };
    let orders = format!(
        "{{width:{width},device:{device},less:{less},dark:{chosen},mouse:{mouse},over:{over},held:{held},tabs:{tabs},ends:{},disabled:[{}],selected:[{}],checked:[{}],slots:{}}}",
        rng.chance(50),
        flags(PropId::Disabled),
        flags(PropId::Selected),
        flags(PropId::Checked),
        page.slots(&state),
    );
    state.facts = vec![HashSet::new(); page.shown.len()];
    Scene { state, orders }
}

/// The functions of the runtime that turn values into text.
fn runtime() -> String {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("runtime/src");
    let mut out = String::new();
    for name in ["color", "motion", "style"] {
        let text = std::fs::read_to_string(folder.join(format!("{name}.js"))).expect("the runtime");
        for line in text.lines().filter(|line| !line.starts_with("import ")) {
            out.push_str(line.strip_prefix("export ").unwrap_or(line));
            out.push('\n');
        }
    }
    out
}

#[test]
fn states_look_as_if_written_down() {
    if !browser::is_there() {
        return;
    }
    let first = browser::setting("MOSAIC_SEED", 0);
    let count = browser::setting("MOSAIC_PAGES", 150);
    let folder = browser::folder("css_states");
    let put = |name: &str, text: &str| std::fs::write(folder.join(name), text).expect("a page");
    put("runtime.js", &runtime());

    let makes: Vec<Made> = (first..first + count)
        .map(|seed| Made::new(&mut Rng(seed)))
        .collect();
    let mut pages: Vec<(Page<'_>, Vec<Scene>, bool)> = Vec::new();
    for (seed, made) in (first..).zip(&makes) {
        let mut rng = Rng(!seed);
        let (can_mirror, sets_dark, can_claim) = (rng.chance(50), rng.chance(40), rng.chance(30));
        let options = Options {
            is_readable: seed % 2 == 0,
            can_mirror,
            sets_dark,
            can_claim,
            themes: if made.nights.is_empty() {
                Vec::new()
            } else {
                vec![ThemeId(2)]
            },
            ..Options::default()
        };
        let mut css = Css::new(&made.program, options);
        let mut views = Views::new(made);
        let root = views.component(&mut css, made.main);
        css.put_in_window(root);
        let sheet = css.finish();
        let page = views.page();
        let scenes: Vec<Scene> = (0..STATES)
            .map(|_| scene(&page, sets_dark, can_claim, &mut rng))
            .collect();
        if std::env::var("MOSAIC_STYLES").is_ok() {
            for (i, shown) in page.shown.iter().enumerate() {
                for worn in &shown.worn {
                    println!("{i} {:?} {:?}\n   {:?}", worn.view, worn.style, worn.slots);
                }
            }
            println!("{:?}", made.program.tokens);
        }
        let is_mirrored = can_mirror && rng.chance(50);
        let mut html = format!(
            "{HEAD}<html{}><style>\n{}\n{MORE}</style><body class=C>",
            if is_mirrored { " dir=rtl" } else { "" },
            sheet.text
        );
        page.html(0, &sheet, &mut html);
        let _ = write!(
            html,
            "<script src=runtime.js></script><script>\nviews={}\nelements={}\nscenes=[{}]\n</script>",
            script(&sheet.views),
            page.elements(),
            scenes
                .iter()
                .map(|scene| scene.orders.as_str())
                .collect::<Vec<_>>()
                .join(",\n"),
        );
        put(&format!("page-{seed}.html"), &html);
        pages.push((page, scenes, is_mirrored));
    }

    browser::run(&folder, "states.js");
    let facts = std::fs::read_to_string(folder.join("facts.json")).expect("what the browser says");
    let facts = Json::parse(&facts).expect("JSON");
    for (seed, (shown, scenes, is_mirrored)) in (first..).zip(&mut pages) {
        for (i, scene) in scenes.iter_mut().enumerate() {
            let found = facts
                .at(&format!("{seed}.{i}"))
                .expect("facts for each state");
            let numbers = |name: &str| -> Vec<f64> {
                let list = found.get(name).and_then(Json::as_arr).expect("a list");
                list.iter()
                    .map(|n| if let Json::Num(n) = n { *n } else { 0.0 })
                    .collect()
            };
            scene.state.widths = numbers("widths").iter().map(|w| *w as f32).collect();
            for (name, what) in [
                ("hovered", Interaction::Hovered),
                ("pressed", Interaction::Pressed),
                ("focused", Interaction::Focused),
                ("visible", Interaction::FocusVisible),
            ] {
                for id in numbers(name) {
                    scene.state.facts[id as usize].insert(what);
                }
            }
            let options = Options {
                is_readable: true,
                can_mirror: *is_mirrored,
                ..Options::default()
            };
            let (css, html) = page(&[shown.frozen(0, &scene.state)], options);
            let html = format!(
                "{HEAD}<html{}><style>\n{css}\n{MORE}</style><body class=C>{}",
                if *is_mirrored { " dir=rtl" } else { "" },
                html[0]
            );
            put(&format!("frozen-{seed}-{i}.html"), &html);
        }
    }
    print!("{}", browser::run(&folder, "states.js"));
    let _ = std::fs::remove_dir_all(&folder);
}
