//! The look of the library: whatever hue an app chooses, everybody can read it. And the list of all tokens for tools.

mod common;

use common::{check_all, project};
use mosaic_check::{Project, check, token_values};
use mosaic_ir::const_intrinsics::{contrast, covered};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::{Const, ExprKind, ThemeId, print};

/// A program that uses a theme for each combination, light and dark.
fn sample(hues: impl Iterator<Item = u32> + Clone, vividness: &[f64], tints: &[f64]) -> String {
    let mut source = String::new();
    let mut names = Vec::new();
    for hue in hues {
        for (i, vivid) in vividness.iter().enumerate() {
            for (j, tint) in tints.iter().enumerate() {
                for dark in [false, true] {
                    let name = format!("Look{hue}x{i}x{j}{}", if dark { "Dark" } else { "" });
                    source.push_str(&format!(
                        "theme {name} {{ look {{ hue = {hue}.0; vividness = {vivid:?}; tint = {tint:?}; dark = {dark} }} }}\n"
                    ));
                    names.push(name);
                }
            }
        }
    }
    source.push_str("component Page {\n  property index: int = 0\n");
    source.push_str("  computed all: List<Theme> = [");
    source.push_str(&names.join(", "));
    source.push_str("]\n  Column(theme: all[index]) { Text(\"a\") }\n}\n");
    source
}

fn assert_readable(source: &str) {
    let project = project(source);
    let checked = check_all(&project);
    let shown = checked.diagnostics.iter().take(5);
    let shown: Vec<String> = shown
        .map(|d| mosaic_base::render::text(project.sources(), d, false))
        .collect();
    let count = checked.diagnostics.len();
    assert!(count == 0, "{count} diagnostics\n{}", shown.concat());
}

#[test]
fn every_hue_can_be_read() {
    assert_readable(&sample(
        (0..360).step_by(15),
        &[0.0, 0.2, 1.0, 1.4, 4.0],
        &[1.0],
    ));
}

#[test]
fn every_tint_can_be_read() {
    assert_readable(&sample((0..360).step_by(45), &[1.0], &[0.0, 0.5, 2.0, 4.0]));
}

/// `Code` shows its colors on `color.fill`, which lets through the surface behind it.
#[test]
fn code_can_be_read_with_every_hue() {
    let source = sample((0..360).step_by(15), &[0.0, 0.5, 1.0, 1.5], &[1.0]);
    let project = project(&source);
    let checked = check_all(&project);
    let program = &checked.program;
    let themes: Vec<ThemeId> = program.themes.indices().collect();
    let tokens = token_values(program, &themes);
    let color = |name: &str, theme: usize| {
        let token = tokens.iter().find(|t| t.name == name).expect("the token");
        let value = token.values[theme].value.as_ref();
        match value.map(|value| &value.kind) {
            Some(ExprKind::Const(Const::Color(color))) => *color,
            other => panic!("{name} is {other:?}"),
        }
    };
    let names = tokens.iter().map(|token| token.name.as_str());
    let mut names: Vec<&str> = names.filter(|name| name.starts_with("code.")).collect();
    // Lines that came and lines that went.
    names.extend(["color.text_success", "color.text_danger"]);
    assert_eq!(names.len(), 10);
    for (i, theme) in themes.iter().enumerate() {
        for surface in [
            "color.surface",
            "color.surface_raised",
            "color.surface_sunken",
        ] {
            let behind = covered(color(surface, i), color("color.fill", i));
            for name in &names {
                let found = contrast(covered(behind, color(name, i)), behind);
                let theme = &program.themes[*theme].name;
                assert!(found >= 4.5, "{name} on {surface} in {theme}: {found}");
            }
        }
    }
}

/// What a theme says stays with colors of `Base` that are others where people want more contrast. Without mistakes in the usual form it is told.
#[test]
fn themes_can_be_read_with_more_contrast() {
    let told = |color: &str| -> Vec<(&'static str, String)> {
        let project = project(&format!(
            "theme Tide {{ look {{ dark = true }}; color {{ on_accent = {color} }} }}\n\
             component Page {{ Column(theme: Tide) {{ Text(\"a\") }} }}"
        ));
        let found = check_all(&project).diagnostics;
        (found.into_iter())
            .map(|found| (found.code, found.message))
            .collect()
    };
    let found = told("#ffffff");
    assert_eq!(found.len(), 1, "{found:?}");
    // It is right for everybody else, so it only warns.
    assert_eq!(found[0].0, "theme.high_contrast");
    assert!(
        found[0].1.contains("where people want more contrast"),
        "{found:?}"
    );
    let own = "if look.high_contrast { color.accent.readable() } else { #ffffff }";
    assert_eq!(told(own), []);
    let wrong = told("#404040");
    assert_eq!(wrong[0].0, "theme.contrast");
}

#[test]
fn a_list_of_all_tokens() {
    let project = project(
        "theme Sea {\n  \
           look { hue = 220.0 }\n  \
           color { accent = #0a5f7a }\n  \
           wave { height: px = crest(4px), deep: Color = color.accent, far: Color = if look.dark { #ffffff } else { #000000 } }\n  \
           func crest(size: px) -> px = size * look.density\n\
         }\n\
         theme Storm: Sea { wave { height = 12px }; look { density = 0.5 } }\n\
         template Calm(much: Ratio) for Panel { set opacity = much }\n\
         component Page {\n  Column {\n    \
           Column(theme: Storm) { Panel(width: wave.height); Box(background: wave.deep, border: wave.far) }\n    \
           Column(theme: Used) { Panel() }\n\
         } }\n\
         theme Used: Sea { use Calm(50%) for Panel }\n\
         component Panel { Box() }\n\
         app Main {\n  theme = Sea\n  window Main { Page() }\n}\n",
    );
    let checked = check_all(&project);
    assert!(checked.diagnostics.is_empty(), "{:?}", checked.diagnostics);
    let program = &checked.program;
    let theme = |name: &str| {
        let mut all = program.themes.iter_enumerated();
        all.find(|(_, t)| t.name == name).expect("the theme").0
    };
    let tokens = token_values(program, &[theme("Sea"), theme("SeaDark"), theme("Storm")]);
    let shown = |name: &str| {
        let token = tokens.iter().find(|t| t.name == name).expect("the token");
        let values = token.values.iter().map(|value| {
            let value = value.value.as_ref().expect("a value");
            print::expr(program, None, &Default::default(), value)
        });
        values.collect::<Vec<_>>().join(" ")
    };
    assert_eq!(shown("wave.height"), "4.0px 4.0px 12.0px");
    assert_eq!(shown("wave.deep"), "#0a5f7aff #0a5f7aff #0a5f7aff");
    assert_eq!(shown("wave.far"), "#000000ff #ffffffff #000000ff");
    assert_eq!(shown("space.lg"), "16.0px 16.0px 8.0px");
    // Only what is written in a theme.
    let written = |name: &str| name.split('.').count() == 2 && !name.starts_with("use.");
    assert!(tokens.iter().all(|t| written(t.name.as_str())));
    let height = tokens.iter().find(|t| t.name == "wave.height");
    let places = height.expect("the token").values.iter();
    let places: Vec<&str> = places
        .map(|value| {
            let text = &project.sources().file(value.span.file).text;
            &text[value.span.start as usize..value.span.end as usize]
        })
        .collect();
    assert_eq!(places, ["crest(4px)", "crest(4px)", "12px"]);
}

/// Whoever imports a design keeps the ground, the text and the ring that a bare program has.
#[test]
fn base_begins_with_the_values_of_plain() {
    let mut project = project(
        "import std.style.{Plain, Theme}\nimport std.ui.{Base}\n\n\
        component Page { property all: List<Theme> = [Plain, Plain.dark, Base, Base.dark]; Text(\"a\") }",
    );
    project.use_small_prelude();
    let program = check_all(&project).program;
    let theme = |name: &str| {
        let mut all = program.themes.iter_enumerated();
        all.find(|(_, t)| t.name == name).expect("the theme").0
    };
    let themes = ["Plain", "Base", "PlainDark", "BaseDark"].map(theme);
    let tokens = token_values(&program, &themes);
    for name in [
        "look.dark",
        "color.surface",
        "color.text",
        "color.focus",
        "font.body",
        "motion.settle",
        "motion.enter",
        "motion.exit",
    ] {
        let token = tokens.iter().find(|t| t.name == name).expect("the token");
        let shown = token.values.iter().map(|value| {
            let value = value.value.as_ref().expect("a value");
            print::expr(&program, None, &Default::default(), value)
        });
        let shown: Vec<String> = shown.collect();
        assert_eq!(shown[0], shown[1], "{name}");
        assert_eq!(shown[2], shown[3], "{name} in the dark");
    }
}

/// The themes of a finished program, and the one that its app has, by their names.
fn themes_of(source: &str, is_small: bool) -> (Vec<String>, String) {
    let mut project = project(source);
    if is_small {
        project.use_small_prelude();
    }
    let program = mono_with(check_all(&project).program, &MonoOptions::app()).expect("a program");
    let names: Vec<String> = program.themes.iter().map(|t| t.name.to_string()).collect();
    let app = program.app.expect("an app");
    let of_app = names[app.theme.0 as usize].clone();
    (names, of_app)
}

#[test]
fn plain_is_only_in_programs_that_use_it() {
    let app =
        |theme: &str| format!("app Small {{ theme = {theme}; window Main() {{ Text(\"a\") }} }}\n");
    let base = ["Base", "BaseDark", "TerminalTheme", "TerminalThemeDark"];

    let (themes, of_app) = themes_of(&app("Base"), false);
    assert_eq!(themes, base);
    assert_eq!(of_app, "Base");

    let source = format!("import std.ui.{{Base}}\n\n{}", app("Base"));
    let (themes, of_app) = themes_of(&source, true);
    assert!(!themes.iter().any(|t| t == "Plain"), "{themes:?}");
    assert_eq!(of_app, "Base");

    let source = format!("import std.style.{{Plain}}\n\n{}", app("Plain"));
    let (themes, of_app) = themes_of(&source, true);
    assert!(themes.iter().any(|t| t == "Plain"), "{themes:?}");
    assert_eq!(of_app, "Plain");

    // What the code names keeps its theme when the numbers move.
    let source = "import std.ui.{Base}\n\ntheme Sea: Base { look { hue = 200.0 } }\n\
        app Small { theme = Base; window Main() { Column(theme: Sea) { Text(\"a\") } } }\n";
    let (themes, of_app) = themes_of(source, true);
    assert!(themes.iter().any(|t| t == "Sea") && !themes.iter().any(|t| t == "Plain"));
    assert_eq!(of_app, "Base");
}

/// A group belongs to the package of its theme: those that depend on it know it, and it means nothing in those that it depends on.
#[test]
fn a_group_is_a_name_only_where_its_package_is_known() {
    let mut project = Project::new();
    let main = project.add_package("main", "main/");
    let charts = project.add_package("charts", "charts/");
    project.add_dependency(main, "charts", charts);
    let wave = "import charts.{Wave}\ntheme Site { size { title: px = 44px } }\n\
                component App { Wave(size: size.title, tint: chart.line) }\n";
    project.add_file(main, "main.mos", wave);
    let axis = "export theme Lines { chart { line: Color = color.accent } }\n\
                export component Wave {\n  property size: px\n  property tint: Color = chart.line\n  computed half = size / 2\n  \
                Box(width: half, height: size, background: tint)\n}\n";
    project.add_file(charts, "charts.mos", axis);
    let found = check(&project).diagnostics;
    assert!(found.is_empty(), "{found:?}");
}

/// Themes with an accent of their own, light and dark: `steps` values for red, green and blue each.
fn accents(steps: u32) -> (String, usize) {
    let mut source = String::new();
    let mut names = Vec::new();
    for i in 0..steps.pow(3) {
        let part = |n: u32| (i / steps.pow(n) % steps) * 255 / (steps - 1);
        let color = format!("#{:02x}{:02x}{:02x}", part(2), part(1), part(0));
        for dark in [false, true] {
            let name = format!("Look{i}{}", if dark { "Dark" } else { "" });
            source.push_str(&format!(
                "theme {name} {{ look {{ dark = {dark} }}; color {{ accent = {color}; danger = {color} }} }}\n"
            ));
            names.push(name);
        }
    }
    let count = names.len();
    source.push_str("component Page {\n  property index: int = 0\n");
    source.push_str("  computed all: List<Theme> = [");
    source.push_str(&names.join(", "));
    source.push_str("]\n  Column(theme: all[index]) { Text(\"a\") }\n}\n");
    (source, count)
}

/// Links, the ring, and what stands on the accent and on `danger` follow a color that a theme says alone.
#[test]
fn every_accent_can_be_read() {
    let (source, count) = accents(16);
    let project = project(&source);
    let checked = check_all(&project);
    let shown: Vec<&str> = (checked.diagnostics.iter().take(5))
        .map(|d| d.message.as_str())
        .collect();
    assert!(checked.diagnostics.is_empty(), "{shown:#?}");
    let program = &checked.program;
    let looks: Vec<ThemeId> = (program.themes.iter_enumerated())
        .filter(|(_, theme)| theme.name.as_str().starts_with("Look"))
        .map(|(id, _)| id)
        .collect();
    assert_eq!(looks.len(), count);
    // The words on a button keep their color under the pointer.
    let tokens = token_values(program, &looks);
    let values = |name: &str| {
        let token = tokens.iter().find(|t| t.name == name).expect("the token");
        let values = token.values.iter().map(|value| {
            let value = value.value.as_ref().expect("a value");
            print::expr(program, None, &Default::default(), value)
        });
        values.collect::<Vec<_>>()
    };
    for of in ["accent", "danger"] {
        let words = values(&format!("color.on_{of}"));
        let under_the_pointer = values(&format!("color.on_{of}_strong"));
        let accents = values(&format!("color.{of}"));
        for ((accent, words), strong) in accents.iter().zip(&words).zip(&under_the_pointer) {
            assert_eq!(words, strong, "on {accent}");
        }
    }
}
