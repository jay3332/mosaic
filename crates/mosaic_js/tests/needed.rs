//! What a page has of the library depends on the whole program: a control that adapts to what is around it brings nothing for places that it is
//! never in, and a length that is the same in all themes of the page is a number.

mod common;

use mosaic_check::{Project, imports_for};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{ExprKind, Optimize, Program, visit::read};
use mosaic_js::{Entry, Options, generate};

/// The app of a file as a release build for the web has it, and its script.
#[track_caller]
fn compile(source: &str) -> (Program, String) {
    let project = Project::single("app.mos", source);
    let mut checked = mosaic_check::check(&project);
    let shown: String = (checked.diagnostics.iter())
        .filter(|found| found.is_error())
        .map(|found| mosaic_base::render::text(project.sources(), found, false))
        .collect();
    assert!(shown.is_empty(), "{shown}");
    mosaic_check::start(&project, &mut checked).unwrap_or_else(|found| panic!("{found:?}"));
    let wanted = MonoOptions {
        target: Some("web".into()),
        ..MonoOptions::app()
    };
    let program = mono_with(checked.program, &wanted).expect("a program that ends");
    let program = opt(program, &OptOptions::release(Optimize::Balanced));
    let output = generate(&program, None, &Options::release(Entry::App));
    let output = output.unwrap_or_else(|missing| panic!("{missing:?}"));
    let script = output.text("app.js").unwrap_or_default().to_owned();
    (program, script)
}

fn has(program: &Program, comp: &str) -> bool {
    program.comps.iter().any(|c| c.name.as_str() == comp)
}

/// Whether some code asks the theme for a token.
fn asks(program: &Program, token: &str) -> bool {
    struct Asks<'p>(&'p Program, &'p str, bool);
    impl read::Visitor for Asks<'_> {
        fn expr(&mut self, e: &mosaic_ir::Expr) {
            if let ExprKind::Token(id) = &e.kind {
                self.2 |= self.0.tokens[*id].name.as_str() == self.1;
            }
            read::walk_expr(self, e);
        }
    }
    let mut asks = Asks(program, token, false);
    let funcs = program.funcs.iter();
    funcs.for_each(|func| read::Visitor::func(&mut asks, func));
    let comps = program.comps.iter();
    comps.for_each(|comp| read::Visitor::component(&mut asks, comp));
    asks.2
}

const CONTROLS: [&str; 3] = [
    r#"Checkbox(label: "Agree", value: bind on)"#,
    r#"Switch(label: "Agree", value: bind on)"#,
    r#"Disclosure("More") { "All of it" }"#,
];

#[test]
fn a_control_alone_has_no_row() {
    for control in CONTROLS {
        let imports = imports_for(control);
        let (program, _) = compile(&format!(
            "export component App {{\n  state on = false\n  Column {{\n    {control}\n    Text(\"$on\")\n  }}\n}}\n{imports}"
        ));
        assert!(!has(&program, "ListRow"), "{control}");
        assert!(program.contexts.iter().all(|c| c.name != "in_row_group"));
    }
}

/// `Home` could be on a page of its own, but its `Switch` has the same code as the one in the group.
#[test]
fn a_group_anywhere_brings_the_row() {
    let routes = r#"
app Test {
  route "/" => Home()
  route "/settings" => Settings()
}
component Home {
  state on = false
  Switch(label: "Agree", value: bind on)
}
component Settings {
  state on = false
  RowGroup { Switch(label: "Agree", value: bind on) }
}
import std.ui.{RowGroup, Switch}
"#;
    let behind = r#"
export component App {
  state on = false
  Column {
    Switch(label: "Agree", value: bind on)
    if on {
      RowGroup { Switch(label: "Send news", value: bind on) }
    }
  }
}
import std.ui.{RowGroup, Switch}
"#;
    for source in [routes, behind] {
        assert!(has(&compile(source).0, "ListRow"), "{source}");
    }
}

/// A row says that what is in it stands in no group.
#[test]
fn a_provide_of_the_usual_value_brings_nothing() {
    let (program, _) = compile(
        r#"
context dense: bool = false

component Mark {
  consume dense
  Text(if dense { "small mark" } else { "large mark" })
}

export component App {
  state count = 0
  Column {
    Mark()
    provide dense = false { Mark() }
    Button(on click => count += 1) { "$count" }
  }
}
import std.ui.{Button}
"#,
    );
    assert!(program.contexts.iter().all(|c| c.name != "dense"));
    let text = mosaic_ir::print::program(&program);
    assert!(text.contains("large mark"), "{text}");
    assert!(!text.contains("small mark"), "{text}");
}

const COUNTER: &str = r#"
component Main {
  state count = 0
  Column {
    Button(on click => count += 1) { "Count $count" }
    MORE
  }
}
import std.ui.{Button}
"#;

/// A `Button` compares its height with other sizes. In a terminal it has another one than in a window.
#[test]
fn themes_that_nobody_names_do_not_count() {
    let compile = |settings: &str, more: &str| {
        let own =
            "theme Low: Base { control { height = 28px } }\nimport std.ui.{Base, TerminalTheme}\n";
        let app = format!("app Test {{\n  {settings}\n  window Main {{ Main() }}\n}}\n");
        compile(&(app + own + &COUNTER.replace("MORE", more))).0
    };
    let height = "control.height";
    assert!(!asks(&compile("", ""), height));
    assert!(!asks(&compile("terminal_theme = Low", ""), height));
    assert!(!asks(&compile("theme = Low", ""), height));
    // Two for the same page.
    let named = "Row(theme: Low) { Button(on click => count = 0) { \"Reset\" } }";
    assert!(asks(&compile("", named), height));
    let terminal = named.replace("Low", "TerminalTheme");
    assert!(asks(&compile("", &terminal), height));
    assert!(asks(&compile("dark_theme = Low.dark", ""), height));
}

/// Whether a script compares two numbers that stand in it, as `36<20` does.
fn compares_numbers(script: &str) -> bool {
    let is_part = |c: char| c.is_ascii_alphanumeric() || "_$.".contains(c);
    let is_number = |text: &str| text.parse::<f64>().is_ok();
    script.match_indices(['<', '>']).any(|(at, _)| {
        let (before, after) = (&script[..at], &script[at + 1..]);
        let rest = before.trim_end_matches(is_part);
        let right = after.strip_prefix('=').unwrap_or(after);
        let right = &right[..right.len() - right.trim_start_matches(is_part).len()];
        // `a - 1 < 2`
        let is_whole = !rest.ends_with(['+', '-', '*', '/', '%']);
        is_whole && is_number(&before[rest.len()..]) && is_number(right)
    })
}

/// All that is left of a comparison is its answer.
#[test]
fn no_script_compares_two_constants() {
    assert!(compares_numbers("let e=36<20;") && compares_numbers("()=>36<=20.5?0:16"));
    assert!(!compares_numbers("a=>a<20||a-1<2||36<b") && !compares_numbers("<h2>2</h2>"));
    for control in CONTROLS {
        let imports = imports_for(control);
        let (_, script) = compile(&format!(
            "export component App {{\n  state on = false\n  Column(gap: space.md) {{\n    {control}\n    Button(on click => on = !on) {{ \"$on\" }}\n    TextField(label: \"Name\", value: bind name)\n  }}\n  state name = \"\"\n}}\n{imports}import std.ui.{{Button, TextField}}\n"
        ));
        assert!(!compares_numbers(&script), "{control}:\n{script}");
    }
}

/// What writes gradients and pictures is only there for a background that can be one.
#[test]
fn a_color_brings_no_gradients() {
    let compile = |background: &str| {
        let source = r#"
export component App {
  state on = false
  state ink = #cc2200
  let looks: List<Paint> = [ink, gradient([ink, #ffffff])]
  Column {
    Row(background: BACKGROUND) { "Here" }
    Button(on click => { on = !on; ink = ink.darker(0.1) }) { "${looks.count}" }
  }
}
import std.style.{Paint, gradient}
import std.ui.{Button}
"#;
        compile(&source.replace("BACKGROUND", background)).1
    };
    for color in [
        "ink",
        "if on { ink } else { color.accent }",
        "if on { ink.faded(40%) } else { Paint.clear }",
        "Paint.solid(ink)",
    ] {
        let script = compile(color);
        assert!(!script.contains("gradient"), "{color}:\n{script}");
    }
    for paint in [
        "gradient([ink, #ffffff])",
        "if on { ink } else { gradient([ink, #ffffff]) }",
        "looks[if on { 0 } else { 1 }]",
        ".layers([ink.faded(40%), color.accent])",
    ] {
        let script = compile(paint);
        assert!(script.contains("-gradient("), "{paint}:\n{script}");
    }
}

/// Sound is in a page that plays, and the microphone in one that records.
#[test]
fn only_what_is_heard_has_sound() {
    let page = |uses: &str, press: &str| {
        let (_, script) = compile(&format!(
            "import std.media.{{Media, microphone, player, sounds}}\nimport std.ui.{{Button}}\n\
             export component App {{\n  {uses}\n  state n = 0\n  Button(\"Press $n\", on click {{\n    n += 1\n    {press}\n  }})\n}}\n"
        ));
        ["AudioContext", "mediaSession", "getUserMedia"].map(|name| script.contains(name))
    };
    assert_eq!(page("", ""), [false; 3]);
    let sound = "sounds.play(Media.url(\"/a.wav\"))";
    assert_eq!(page("consume sounds", sound), [true, false, false]);
    let music = "player.play(Media.url(\"/a.wav\"))";
    assert_eq!(page("consume player", music), [false, true, false]);
    let memo = "let _ = await microphone.record()";
    // It decodes what the browser has recorded.
    assert_eq!(page("consume microphone", memo), [true, false, true]);
}

/// Pictures that move are in a page that shows some: a player that is only heard has none, and neither has a photo that is only taken.
#[test]
fn only_what_is_seen_has_video() {
    let page = |uses: &str, press: &str, shows: &str| {
        let (_, script) = compile(&format!(
            "import std.media.{{CameraView, Media, Video, camera, player}}\nimport std.ui.{{Button}}\n\
             export component App {{\n  {uses}\n  state n = 0\n  Column {{\n    Button(\"Press $n\", on click {{\n      n += 1\n      {press}\n    }})\n    \
             Image(image.url(\"/photo$n.jpg\"), label: \"A photo\")\n    {shows}\n  }}\n}}\n"
        ));
        let names = ["requestVideoFrameCallback", "getUserMedia", "mediaSession"];
        // An image that only has addresses stays an <img>.
        let before = script.split("alt=\"A photo\"").next().expect("a part");
        let plain = (before.rsplit('<').next()).is_some_and(|tag| tag.starts_with("img "));
        (names.map(|name| script.contains(name)), plain)
    };
    let film = "player.play(Media.url(\"/a.mp4\"))";
    assert_eq!(page("", "", ""), ([false, false, false], true));
    assert_eq!(
        page("consume player", film, ""),
        ([false, false, true], true)
    );
    let seen = "Image(player.picture, label: \"The film\", width: 320px, aspect: 2.0)";
    assert_eq!(
        page("consume player", film, seen),
        ([true, false, true], true)
    );
    let whole = "Video(Media.url(\"/a.mp4\"), label: \"The film\", captions: none)";
    assert_eq!(page("", "", whole), ([true, false, true], true));
    let looks = "CameraView(label: \"The camera\")";
    assert_eq!(
        page("consume camera", "", looks),
        ([true, true, false], true)
    );
    let photo = "let _ = await camera.photo()";
    assert_eq!(
        page("consume camera", photo, ""),
        ([false, true, false], true)
    );
}

/// Escape closes whatever says what `dismiss` does, also if nothing else in the program hears keys.
#[test]
fn a_popover_hears_escape() {
    let (_, script) = compile(
        "export component App {\n  state open = false\n  Button(on click => open = true) {\n    \"Open\"\n    \
         if open { Popover(on close => open = false) { \"Text\" } }\n  }\n}\nimport std.ui.{Button, Popover}\n",
    );
    assert!(script.contains("Space,Escape"), "nobody asks for the key");
}
