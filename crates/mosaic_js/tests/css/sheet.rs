//! What is written for a few small pages, word for word.

use mosaic_abi::{Align, Extent, Interaction, NodeKind, PropId, ValueKind};
use mosaic_base::Symbol;
use mosaic_ir::builder::{Builder, boolean, color, float, int, make, string};
use mosaic_ir::style::{Cond, Slot, Source, Style, StyleRule, StyleValue, Widths};
use mosaic_ir::{
    App, CellId, Code, Expr, ExprKind, Fidelity, Optimize, Program, Sides, Theme, ThemeId, Token,
    TokenId, Ty, TypeTable,
};
use mosaic_js::css::{Count, Css, Meaning, Options, Played, Sheet, Target, ViewCss, ViewId};

use super::browser;
use super::style::{extent, structure, value, variant};

/// The rules for views and tokens, without the layout style sheet.
pub fn own(sheet: &Sheet) -> &str {
    let text = &sheet.text;
    let mut depth = 0;
    let end = text.char_indices().find(|(_, c)| {
        match c {
            '{' => depth += 1,
            '}' => depth -= 1,
            _ => {}
        }
        *c == '}' && depth == 0
    });
    text[end.expect("the layout style sheet").0 + 1..].trim_start()
}

/// The themes `Base`, `BaseDark` and `Night`, or only the first of them, with these tokens. The values come after each other.
fn program<const N: usize>(tokens: &[(&str, [Expr; N])]) -> Program {
    let mut program = Program::default();
    let names = ["Base", "BaseDark", "Night"];
    for (i, name) in names.into_iter().take(N).enumerate() {
        program.themes.push(Theme {
            name: Symbol::new(name),
            values: tokens.iter().map(|(_, values)| values[i].clone()).collect(),
            spans: tokens.iter().map(|_| Default::default()).collect(),
            span: Default::default(),
        });
    }
    program.usual.dark = ThemeId(u32::from(N > 1));
    for (name, values) in tokens {
        let (name, ty) = (Symbol::new(name), values[0].ty);
        program.tokens.push(Token {
            name,
            ty,
            derived: None,
        });
    }
    program
}

/// Pages have other colors for people who want more contrast: only those that differ, after the ones for the dark.
#[test]
fn more_contrast_changes_only_what_differs() {
    let tokens = [
        ("color.text", colors([0x1122_33ff, 0xffff_ffff])),
        ("color.line", colors([0xff00_00ff, 0x00ff_00ff])),
        ("color.accent", colors([0x0000_ff80, 0x0000_ff80])),
    ];
    let mut both = program(&tokens);
    let mut more: Vec<Theme> = both.themes.iter().cloned().collect();
    // Another line in the light, and another accent in the dark.
    more[0].values[TokenId(1)] = color(0x1100_00ff);
    more[1].values[TokenId(2)] = color(0x0000_99ff);
    more.into_iter().for_each(|theme| {
        both.themes.push(theme);
    });
    both.app = Some(App {
        name: Symbol::new("Demo"),
        id: String::new(),
        title: String::new(),
        titles: Vec::new(),
        version: String::new(),
        icon: None,
        targets: Vec::new(),
        theme: ThemeId(0),
        dark_theme: ThemeId(1),
        terminal_theme: ThemeId(0),
        terminal_dark_theme: ThemeId(0),
        follows_text_size: false,
        size_themes: 0,
        contrast_themes: Some(2),
        fidelity: Fidelity::Balanced,
        optimize: Optimize::Balanced,
        windows: Vec::new(),
        routes: Vec::new(),
        files: Vec::new(),
        own_answer: None,
        site: None,
        schemes: Vec::new(),
        file_types: Vec::new(),
        once: None,
        reasons: Vec::new(),
        provides: Vec::new(),
        contexts: Vec::new(),
        on_stop: None,
        is_command: false,
        span: Default::default(),
    });
    let options = Options {
        is_readable: true,
        ..Options::default()
    };
    let text = sheet(&both, options, &colored());
    assert_eq!(
        own(&text),
        r#":root { --color-accent: #0000ff80; --color-line: red; --color-text: #123; color-scheme: light dark; }
@media(prefers-color-scheme:dark) {
  :root { --color-accent: #0000ff80; --color-line: #0f0; --color-text: #fff; }
}
@media(prefers-contrast:more) {
  :root { --color-line: #100; }
}
@media(prefers-contrast:more) and (prefers-color-scheme:dark) {
  :root { --color-accent: #009; --color-line: #0f0; }
}
body { color: var(--color-text); }
.view { background: var(--color-line); }
@media(hover:hover) {
  .view:hover { background: var(--color-accent); }
}
"#
    );
}

/// The point that a view turns around can come from a theme, and the direction of text is known there too.
#[test]
fn tokens_know_the_direction_of_text() {
    let points = program(&[("look.point", [0, 2].map(|point| variant(point, Vec::new())))]);
    let base = vec![(PropId::TransformOrigin, StyleValue::Token(TokenId(0)))];
    let rules = Vec::new();
    let options = Options {
        can_mirror: true,
        ..Options::default()
    };
    let text = sheet(&points, options, &[(NodeKind::Box, Style { base, rules })]);
    for part in ["var(--dir,1)", "[dir=rtl]{--dir:-1;"] {
        assert!(own(&text).contains(part), "{part} in {}", own(&text));
    }
}

fn when(cond: Cond, values: Vec<(PropId, StyleValue)>) -> StyleRule {
    StyleRule { cond, values }
}

/// The sheet of views that are next to each other in the window.
pub fn sheet(program: &Program, options: Options<'_>, views: &[(NodeKind, Style)]) -> Sheet {
    let mut css = Css::new(program, options);
    for (kind, style) in views {
        let view = css.view(*kind, (style, &[]), None, Meaning::default(), "view");
        css.put_in_window(view);
    }
    css.finish()
}

fn colors<const N: usize>(values: [u32; N]) -> [Expr; N] {
    values.map(color)
}

/// A column in the color of `color.line` and, under the mouse, in that of `color.accent`.
fn colored() -> Vec<(NodeKind, Style)> {
    let base = vec![(PropId::Background, StyleValue::Token(TokenId(1)))];
    let hovered = vec![(PropId::Background, StyleValue::Token(TokenId(2)))];
    let rules = vec![when(Cond::Interaction(Interaction::Hovered), hovered)];
    vec![(NodeKind::Column, Style { base, rules })]
}

#[test]
fn only_used_tokens_that_differ_are_custom_properties() {
    let one = program(&[
        ("color.text", colors([0x1122_33ff])),
        ("color.line", colors([0xff00_00ff])),
        ("color.accent", colors([0x0000_ff80])),
        ("color.unused", colors([0x0102_03ff])),
    ]);
    let text = sheet(&one, Options::default(), &colored());
    assert_eq!(
        own(&text),
        "body{color:#123}.a{background:red}@media(hover:hover){.a:hover{background:#0000ff80}}"
    );

    let three = program(&[
        (
            "color.text",
            colors([0x1122_33ff, 0xffff_ffff, 0xffff_ffff]),
        ),
        (
            "color.line",
            colors([0xff00_00ff, 0x00ff_00ff, 0xff00_00ff]),
        ),
        (
            "color.accent",
            colors([0x0000_ff80, 0x0000_ff80, 0x0000_ff80]),
        ),
        (
            "color.unused",
            colors([0x0102_03ff, 0x0302_01ff, 0x0302_01ff]),
        ),
        ("look.dark", [false, true, true].map(boolean)),
    ]);
    let text = sheet(&three, Options::default(), &colored());
    assert_eq!(
        own(&text),
        ":root{--a:red;--b:#123;color-scheme:light dark}\
         @media(prefers-color-scheme:dark){:root{--a:#0f0;--b:#fff}}\
         body{color:var(--b)}\
         .a{background:var(--a)}@media(hover:hover){.a:hover{background:#0000ff80}}"
    );
    // Animations can have the names of tokens.
    let turning = vec![(
        PropId::Enter,
        value(&transition(1.0, 1.0, -360.0, 1, false)),
    )];
    let mut views = colored();
    views.push((
        NodeKind::Icon,
        Style {
            base: turning,
            rules: Vec::new(),
        },
    ));
    let text = sheet(&three, Options::default(), &views);
    for part in [
        ":root{--a:red;--b:#123;",
        "background:var(--a)",
        "@keyframes a{",
    ] {
        assert!(own(&text).contains(part), "{part} in {}", own(&text));
    }
    let options = Options {
        sets_dark: true,
        themes: vec![ThemeId(2).into()],
        is_readable: true,
        ..Options::default()
    };
    let text = sheet(&three, options, &colored());
    assert_eq!(
        own(&text),
        r#":root { --color-line: red; --color-text: #123; color-scheme: light dark; }
@media(prefers-color-scheme:dark) {
  :root:where(:not([data-dark="0"])) { --color-line: #0f0; --color-text: #fff; color-scheme: dark; }
}
[data-dark="1"] { --color-line: #0f0; --color-text: #fff; color-scheme: dark; }
[data-dark="0"] { color-scheme: light; }
[data-theme=Night] { --color-line: red; --color-text: #fff; color: var(--color-text); color-scheme: dark; }
body { color: var(--color-text); }
.view { background: var(--color-line); }
@media(hover:hover) {
  .view:hover { background: #0000ff80; }
}
"#
    );
}

/// `Transition(…)`
/// The shorthand `font` sets ligatures back, and they are inherited, so every font says what it has once one is without them.
#[test]
fn fonts_can_be_without_ligatures() {
    let font = |ligatures| {
        let off = || boolean(false);
        let sizes = [string("system_mono"), float(13.0), float(20.0)];
        let mut parts = Vec::from(sizes);
        parts.extend([int(400), float(0.0), off(), off(), boolean(ligatures)]);
        structure(parts)
    };
    let of = |code| {
        let program = program(&[("font.body", [font(true)]), ("font.code", [font(code)])]);
        let text = |token| Style {
            base: vec![(PropId::Font, StyleValue::Token(TokenId(token)))],
            rules: Vec::new(),
        };
        let views = [(NodeKind::Text, text(1))];
        own(&sheet(&program, Options::default(), &views)).to_owned()
    };
    let family = "font:13px/20px ui-monospace,Menlo,Consolas,monospace";
    assert_eq!(of(true), format!("body{{{family}}}.a{{{family}}}"));
    assert_eq!(
        of(false),
        format!(
            "body{{{family};font-variant-ligatures:normal}}.a{{{family};font-variant-ligatures:none}}"
        )
    );
}

fn transition(opacity: f64, scale: f64, rotate: f64, repeats: u32, with_parent: bool) -> Expr {
    let motion = variant(1, [300.0, 0.0, 0.0, 1.0, 1.0, 0.0].map(float).to_vec());
    let mut parts = [opacity, 0.0, 0.0, scale, rotate].map(float).to_vec();
    parts.extend([
        boolean(false),
        motion,
        float(0.0),
        variant(repeats, vec![]),
        boolean(with_parent),
    ]);
    structure(parts)
}

#[test]
fn icons_are_filled_by_their_rule() {
    let icon = |stroke: f64, rule: u32| {
        let name = || string("x");
        let data = structure(vec![
            name(),
            float(24.0),
            name(),
            float(stroke),
            variant(rule, vec![]),
        ]);
        let base = vec![(PropId::Data, value(&data))];
        let style = Style {
            base,
            rules: Vec::new(),
        };
        (NodeKind::Icon, style)
    };
    let look = |stroke, rule| {
        let program = Program::default();
        let sheet = sheet(&program, Options::default(), &[icon(stroke, rule)]);
        own(&sheet).to_owned()
    };
    assert!(
        look(0.0, 1).contains("fill-rule:evenodd"),
        "{}",
        look(0.0, 1)
    );
    assert!(look(0.0, 0).contains("fill:currentColor"));
    // Nothing is written where it changes nothing.
    assert!(!look(0.0, 0).contains("fill-rule") && !look(2.0, 1).contains("fill-rule"));
}

#[test]
fn motions_are_played_by_the_sheet_where_they_can_be() {
    let program = Program::default();
    let with = |list: Vec<(PropId, Expr)>| Style {
        base: list.iter().map(|(prop, e)| (*prop, value(e))).collect(),
        rules: Vec::new(),
    };
    let none = make(ExprKind::None, TypeTable::VOID);
    let quick = || variant(1, [120.0, 0.0, 0.0, 1.0, 1.0, 0.0].map(float).to_vec());
    let views = [
        // Turns forever.
        (
            NodeKind::Icon,
            with(vec![(
                PropId::Enter,
                transition(1.0, 1.0, -360.0, 1, false),
            )]),
        ),
        // Fades, back and forth. The sheet has these keyframes twice.
        (
            NodeKind::Box,
            with(vec![(PropId::Enter, transition(0.5, 1.0, 0.0, 2, false))]),
        ),
        (
            NodeKind::Row,
            with(vec![(PropId::Enter, transition(0.5, 1.0, 0.0, 0, true))]),
        ),
        // The runtime has to see when it comes and goes. Nothing about it changes by itself.
        (
            NodeKind::Column,
            with(vec![
                (PropId::Animate, quick()),
                (PropId::Enter, transition(0.0, 1.0, 0.0, 0, false)),
                (PropId::Exit, transition(0.0, 0.5, 0.0, 0, true)),
            ]),
        ),
        // Only what changes moves, and `z` never does.
        (
            NodeKind::Column,
            Style {
                rules: vec![StyleRule {
                    cond: Cond::Interaction(Interaction::Hovered),
                    values: vec![
                        (PropId::Opacity, value(&float(0.5))),
                        (PropId::Z, value(&int(2))),
                        (PropId::Scale, value(&float(2.0))),
                    ],
                }],
                ..with(vec![
                    (PropId::Opacity, float(0.8)),
                    (PropId::Animate, quick()),
                ])
            },
        ),
        (NodeKind::Column, with(vec![(PropId::Enter, none)])),
    ];
    let sheet = sheet(&program, Options::default(), &views);
    assert_eq!(
        own(&sheet),
        "@media(prefers-reduced-motion:reduce){*{transition-property:opacity!important}}\
         .a{height:1lh;width:1lh;--icon:1lh}\
         @media(prefers-reduced-motion:no-preference){\
         .a{animation:.3s linear infinite b}.c{animation:.3s linear infinite alternate a}}\
         .d{animation:.3s linear a}\
         .b{opacity:.8;transition:.12s linear;transition-property:opacity,scale}\
         @media(hover:hover){.b:hover{opacity:.5;scale:2;z-index:2}}\
         @keyframes a{0%{opacity:.5}}@keyframes b{0%{transform:rotate(-360deg)}}"
    );
    let played = |view: &ViewCss| [&view.enter, &view.exit, &view.animate].map(Clone::clone);
    let [first @ .., column, _, last] = sheet.views.raw.as_slice() else {
        panic!("six views")
    };
    for view in first.iter().chain([last]) {
        assert_eq!(played(view), [None, None, None]);
    }
    let script = |look: &str, with_parent| {
        let motion = "{_ease:'linear',_ms:300,_wait:0,_spring:void 0}";
        let text = format!("{{_look:{{{look}}},_motion:{motion},_collapse:false}}");
        Some(Played::Script { text, with_parent })
    };
    let animate = "{_ease:'linear',_ms:120,_wait:0,_spring:void 0}".into();
    assert_eq!(
        played(column),
        [
            script("opacity:0", false),
            script("opacity:0,transform:'scale(.5)'", true),
            Some(Played::Script {
                text: animate,
                with_parent: false
            }),
        ]
    );
}

#[test]
fn each_part_has_its_own_motion() {
    let program = Program::default();
    let linear = |ms: f64| variant(1, [ms, 0.0, 0.0, 1.0, 1.0, 0.0].map(float).to_vec());
    let none = || make(ExprKind::None, TypeTable::VOID);
    let view = |animate: Expr| {
        let base = vec![(PropId::Animate, value(&animate))];
        // Only what changes is moved.
        let hovered = vec![
            (PropId::Background, StyleValue::Token(TokenId(2))),
            (PropId::Opacity, value(&float(0.5))),
        ];
        let rules = vec![when(Cond::Interaction(Interaction::Hovered), hovered)];
        (NodeKind::Column, Style { base, rules })
    };
    let views = [
        view(structure(vec![
            linear(120.0),
            none(),
            none(),
            linear(60.0),
            none(),
        ])),
        view(structure(vec![
            none(),
            none(),
            none(),
            none(),
            linear(60.0),
        ])),
        // The same as without parts.
        view(structure(vec![
            linear(120.0),
            none(),
            none(),
            none(),
            none(),
        ])),
    ];
    let sheet = sheet(&program, Options::default(), &views);
    let text = own(&sheet);
    for wanted in [
        "background .06s linear",
        "opacity .12s linear",
        "background 0s",
        "opacity .06s linear",
        "transition:.12s linear;transition-property:",
    ] {
        assert!(text.contains(wanted), "{wanted} isn't in {text}");
    }
    let Some(Played::Script { text, .. }) = &sheet.views.raw[0].animate else {
        panic!("the runtime moves its place")
    };
    assert!(text.starts_with("{_ease:'linear',_ms:120,") && text.contains("_parts:[{"));
}

#[test]
fn equal_rules_are_shared() {
    let program = Program::default();
    let style = |list: &[(PropId, f64)]| Style {
        base: list
            .iter()
            .map(|(prop, v)| (*prop, value(&float(*v))))
            .collect(),
        rules: Vec::new(),
    };
    let padded = [
        (PropId::PadTop, 4.0),
        (PropId::PadEnd, 8.0),
        (PropId::PadBottom, 4.0),
        (PropId::PadStart, 8.0),
    ];
    let mut pressed = style(&padded);
    pressed.rules.push(when(
        Cond::Interaction(Interaction::Pressed),
        vec![
            (PropId::PadTop, value(&float(6.0))),
            (PropId::Opacity, value(&float(0.5))),
        ],
    ));
    let views = [
        (NodeKind::Row, style(&padded)),
        (NodeKind::Column, style(&padded)),
        (NodeKind::Row, pressed),
        (
            NodeKind::Row,
            Style {
                base: Vec::new(),
                rules: Vec::new(),
            },
        ),
    ];
    let sheet = sheet(&program, Options::default(), &views);
    assert_eq!(
        own(&sheet),
        ".a,.b{padding:4px 8px}.b:active{opacity:.5;padding-top:6px}"
    );
    let classes: Vec<&str> = sheet
        .views
        .iter()
        .map(|view| view.classes[0].as_str())
        .collect();
    assert_eq!(classes, ["m R a", "m C a", "m R b", "m R"]);
}

/// Without `fit` a picture covers, and without a style a border is solid. Browsers begin with other values.
#[test]
fn values_that_are_missing_are_those_of_mosaic() {
    let mut program = Program::default();
    let ty = program.types.intern(Ty::Optional(TypeTable::VOID));
    let style = |base, rules| Style { base, rules };
    let optional = mosaic_ir::builder::cell(CellId(0), ty);
    let code = Code {
        locals: Default::default(),
        deps: Default::default(),
        needs_size: false,
        expr: make(
            ExprKind::If(
                Box::new(boolean(true)),
                Box::new(make(ExprKind::None, ty)),
                Some(Box::new(optional)),
            ),
            ty,
        ),
    };
    let slot = Slot {
        index: 0,
        source: Source::Code {
            code: &code,
            expr: &code.expr,
        },
        kind: ValueKind::Enum,
        some: None,
    };
    let mut css = Css::new(&program, Options::default());
    for (kind, prop) in [
        (NodeKind::Image, PropId::Fit),
        (NodeKind::Box, PropId::BorderTopStyle),
    ] {
        let hovered = when(
            Cond::Interaction(Interaction::Hovered),
            vec![(prop, StyleValue::Slot(0))],
        );
        let style = style(vec![], vec![hovered]);
        let view = css.view(kind, (&style, &[slot]), None, Meaning::default(), "view");
        css.put_in_window(view);
    }
    let sheet = css.finish();
    assert!(sheet.text.contains("img{object-fit:cover}"));
    let unset: Vec<_> = sheet
        .views
        .iter()
        .flat_map(|view| &view.values)
        .map(|value| (&value.target, value.can_be_none, value.unset()))
        .collect();
    let variable = Target::Variable("--0".into());
    assert_eq!(
        unset,
        [(&variable, true, "cover"), (&variable, true, "solid")]
    );

    // Without a thickness an icon has that of its data, so nothing about it is said then.
    let mut css = Css::new(&program, Options::default());
    let thick = style(vec![(PropId::StrokeWidth, StyleValue::Slot(0))], vec![]);
    let view = css.view(
        NodeKind::Icon,
        (&thick, &[slot]),
        None,
        Meaning::default(),
        "view",
    );
    css.put_in_window(view);
    let sheet = css.finish();
    let [toggle] = sheet.views[view].toggles.as_slice() else {
        panic!("{:?}", sheet.views[view].toggles);
    };
    let rule = format!(".{}{{stroke-width:", toggle.class);
    assert!(own(&sheet).contains(&rule), "{}", own(&sheet));
}

/// Firefox knows no height of the content as a limit, so the height and the limit change places.
#[test]
fn a_height_is_the_limit_of_the_content() {
    let program = Program::default();
    for (prop, size, part) in [
        (PropId::MaxHeight, PropId::MaxHeightSize, "max-height:300px"),
        (PropId::MinHeight, PropId::MinHeightSize, "min-height:300px"),
    ] {
        let base = vec![
            (PropId::Height, value(&extent(Extent::Px(300.0)))),
            (prop, value(&float(f64::NAN))),
            (size, value(&extent(Extent::Hug))),
        ];
        let rules = Vec::new();
        let views = [(NodeKind::Column, Style { base, rules })];
        let sheet = sheet(&program, Options::default(), &views);
        let own = own(&sheet);
        assert!(own.contains(part), "{part} in {own}");
        for wrong in ["-height:fit-content", ";height:300px", "{height:300px"] {
            assert!(!own.contains(wrong), "{wrong} in {own}");
        }
    }
}

/// The height of an icon that is as wide as what it is in comes from `::before`, and that has to know the size too when a condition brings it.
#[test]
fn an_icon_that_begins_to_fill_has_its_size() {
    let program = Program::default();
    let filled = when(
        Cond::Interaction(Interaction::Hovered),
        vec![
            (
                PropId::Width,
                value(&super::style::extent(mosaic_abi::Extent::Fill(1.0))),
            ),
            (PropId::MinHeight, value(&float(40.0))),
        ],
    );
    let style = Style {
        base: Vec::new(),
        rules: vec![filled],
    };
    let sheet = sheet(&program, Options::default(), &[(NodeKind::Icon, style)]);
    let (_, hovered) = own(&sheet).split_once(":hover{").expect("a rule");
    for part in ["--by:100%", "--icon:max(1lh,40px)"] {
        assert!(hovered.contains(part), "{part} in {hovered}");
    }
}

#[test]
fn a_ring_that_cant_be_seen_stays_with_its_view() {
    let one = program(&[("color.text", colors([0x1122_33ff]))]);
    let ring = |rgba| vec![(PropId::FocusRing, value(&color(rgba)))];
    let hovered = |rgba| {
        let style = Style {
            base: ring(0xff00_00ff),
            rules: vec![when(Cond::Interaction(Interaction::Focused), ring(rgba))],
        };
        let text = sheet(&one, Options::default(), &[(NodeKind::Column, style)]);
        own(&text).to_owned()
    };
    assert_eq!(
        hovered(0x0000_ffff),
        "body{color:#123}.a{--ring:red}.a:focus-within{--ring:#00f}"
    );
    // What is inside has the one from around the view then.
    assert_eq!(
        hovered(0),
        "body{color:#123}.a{--ring:red}.a:focus-within{outline-color:#0000;--ring:inherit}"
    );
}

/// Each theme says for itself whether its ring can be seen. Where it can't, what is inside has the one from around the view.
#[test]
fn a_ring_can_be_clear_in_one_theme_only() {
    let two = program(&[
        ("color.text", colors([0x1122_33ff, 0xffff_ffff])),
        ("color.outer", colors([0x0000_ffff, 0x00ff_00ff])),
        ("color.ring", colors([0xff00_00ff, 0])),
    ]);
    let mut css = Css::new(&two, Options::default());
    css.element("button");
    let mut column = |token| {
        let style = Style {
            base: vec![(PropId::FocusRing, StyleValue::Token(TokenId(token)))],
            rules: Vec::new(),
        };
        let kind = (NodeKind::Column, (&style, &[][..]));
        css.view(kind.0, kind.1, None, Meaning::default(), "view")
    };
    let (outer, inner) = (column(1), column(2));
    css.put_in_window(outer);
    css.put(outer, inner, Count::One);
    let sheet = css.finish();
    // The first rule is for light pages only.
    let rules = "--ring:red}}@media(prefers-color-scheme:dark){.a{outline-color:#0000}}";
    assert!(own(&sheet).ends_with(rules), "{}", own(&sheet));
    let class = |view: ViewId| &sheet.views[view].classes[0];
    let html = format!(
        "<!doctype html><meta charset=utf-8><style>{}</style><body class=C><div class=\"{}\"><button id=around>around</button><div class=\"{}\">\
         <button id=inside>inside</button></div></div>",
        sheet.text,
        class(outer),
        class(inner)
    );
    let ring = |selector: &str, is_dark: bool, color: &str| {
        format!(
            r##"[{{"dark":{is_dark},"focus":"{selector}"}},{{"{selector} outline-color":"{color}","{selector} outline-style":"solid"}}]"##
        )
    };
    let states = [
        ring("#around", false, "rgb(0, 0, 255)"),
        ring("#inside", false, "rgb(255, 0, 0)"),
        ring("#around", true, "rgb(0, 255, 0)"),
        ring("#inside", true, "rgb(0, 255, 0)"),
    ];
    seen("clear-ring", &html, &states);
}

/// Opens a page in a browser and compares what it shows, as `seen.js` says.
fn seen(name: &str, html: &str, states: &[String]) {
    if !browser::is_there() {
        return;
    }
    let folder = browser::folder(name);
    let states = states.join(",");
    let html = format!("{html}<script type=\"application/json\" id=expected>[{states}]</script>\n");
    std::fs::write(folder.join("page.html"), html).expect("a page");
    browser::run(&folder, "seen.js");
}

fn below(width: f32) -> Cond {
    let from = f32::NEG_INFINITY;
    Cond::SelfWidth(Widths { from, below: width })
}

/// What a view does can depend on the width of the component around it and on that of the component that it is given to.
#[test]
fn a_rule_can_ask_for_the_widths_of_two_components() {
    let mut builder = Builder::default();
    let [outer, inner] = ["Outer", "Inner"].map(|name| {
        let comp = builder.component(name);
        builder.program.comps[comp].uses_size = Some(Sides {
            width: true,
            height: false,
        });
        comp
    });
    let program = builder.program;
    let mut css = Css::new(&program, Options::default());
    let view = |css: &mut Css<'_>, kind, style: &Style, comp| {
        css.view(kind, (style, &[]), Some(comp), Meaning::default(), "view")
    };
    let length = |prop, of| vec![(prop, value(&extent(of)))];
    let wide = Style {
        base: length(PropId::Width, Extent::Fill(1.0)),
        rules: Vec::new(),
    };
    let sideways = vec![(PropId::Axis, value(&variant(1, vec![])))];
    let scroll = Style {
        base: length(PropId::Height, Extent::Px(100.0)),
        rules: vec![when(below(300.0), sideways)],
    };
    let filling = Style {
        base: Vec::new(),
        rules: vec![when(
            below(700.0),
            length(PropId::Height, Extent::Fill(1.0)),
        )],
    };
    let around = view(&mut css, NodeKind::Column, &wide, outer);
    let root = view(&mut css, NodeKind::Column, &wide, inner);
    let scroll = view(&mut css, NodeKind::Scroll, &scroll, inner);
    let filling = view(&mut css, NodeKind::Box, &filling, outer);
    css.put_in_window(around);
    css.put(around, root, Count::One);
    css.put(root, scroll, Count::One);
    css.put(scroll, filling, Count::One);
    css.root(outer, around);
    css.root(inner, root);
    let sheet = css.finish();
    assert_eq!(
        own(&sheet),
        ".c{container:a/inline-size}.d{container:b/inline-size}.a{height:100px}\
         @container a (width<700px){.a>*{min-height:100%}}\
         @container b (width<300px){.a{overflow:auto hidden;--kb:auto;--ke:0px;--ks:0px;--kt:auto}\
         .a>*{flex-direction:row;height:100%;min-width:100%;width:max-content}}\
         @container a (width<700px){@container b (width<300px){.a>*{min-height:auto}}.b{flex:1 0px}\
         @container b (width<300px){*>*>.b{align-self:stretch;flex:none}}}"
    );
}

/// A view of which every part of its size depends on conditions of its own has more cases than there can be rules. Nobody gets a wrong sheet then.
#[test]
fn too_many_conditions_are_told() {
    let program = Program::default();
    let sizes = [Extent::Fill(1.0), Extent::Px(10.0), Extent::Hug].map(|of| value(&extent(of)));
    let style = |count: usize| Style {
        base: Vec::new(),
        rules: (0..count)
            .map(|i| {
                let prop = [PropId::Width, PropId::Height][i % 2];
                when(Cond::Slot(i as u8), vec![(prop, sizes[i / 2 % 3].clone())])
            })
            .collect(),
    };
    let told = |count: usize| {
        let mut css = Css::new(&program, Options::default());
        let around = css.view(
            NodeKind::Column,
            (&Style::default(), &[]),
            None,
            Meaning::default(),
            "view",
        );
        let view = css.view(
            NodeKind::Box,
            (&style(count), &[]),
            None,
            Meaning::default(),
            "view",
        );
        css.put_in_window(around);
        css.put(around, view, Count::One);
        css.finish().too_much
    };
    assert_eq!(told(8), []);
    assert_eq!(told(40), []);
    assert_eq!(told(200), [ViewId(1)]);
}

/// The value of a token can be all in a page that depends on the direction.
#[test]
fn a_token_can_depend_on_the_direction() {
    let origins = [Align::TopStart, Align::TopEnd].map(|align| variant(align as u32, Vec::new()));
    let program = program(&[("origin", origins)]);
    let origin = vec![(PropId::TransformOrigin, StyleValue::Token(TokenId(0)))];
    let style = Style {
        base: origin,
        rules: Vec::new(),
    };
    let views = [(NodeKind::Column, style)];
    let mirrored = Options {
        can_mirror: true,
        ..Options::default()
    };
    let text = sheet(&program, mirrored, &views);
    let rule = "[dir=rtl]{--dir:-1;";
    assert!(own(&text).contains(rule), "{}", own(&text));
    let text = sheet(&program, Options::default(), &views);
    assert!(!own(&text).contains("--dir"), "{}", own(&text));
}
