//! Which programs have the renderer for graphics cards.
//!
//! It makes a program 100 to 200 kB larger, and its memory up to three times as large. Texts and boxes aren't painted much sooner with it, but a
//! function for each pixel is a hundred times as fast, and a blur over a whole window several times.

use mosaic_base::Span;
use mosaic_ir::Program;
use mosaic_ir::card::CardUse;

use crate::code::card::can_have;
use crate::context::{Options, Renderer};

/// Why a program has the renderer for graphics cards.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Card {
    /// `renderer = "gpu"` in `mosaic.toml`.
    Asked,
    /// It shows this, here.
    Shows(CardUse, Span),
}

impl Card {
    /// The reason that a program with a window has, after everything was taken out that it doesn't use.
    pub(super) fn of(program: &Program, options: &Options) -> Option<Self> {
        // See `mosaic_shell::gpu`.
        if !can_have(options.target.system) {
            return None;
        }
        match options.renderer {
            Renderer::Software => None,
            Renderer::Gpu => Some(Self::Asked),
            Renderer::Auto => CardUse::find(program).map(|(what, span)| Self::Shows(what, span)),
        }
    }
}

#[cfg(test)]
mod tests {
    use mosaic_base::{Severity, Symbol};
    use mosaic_check::{Project, check, imports_for};
    use mosaic_ir::Optimize;

    use super::*;
    use crate::target::Target;

    const APP: &str = "app Small {\n  window Main { App() }\n}\n";
    const GLOW: &str = "draw Glow {\n  func pixel(at: Point, size: Size) -> Color = #ff0000\n}\nimport std.drawing.{Point, Size}\n";

    const GLASS: &str =
        "template Glass for Button {\n  set backdrop_blur = 8px\n}\nimport std.ui.{Button}\n";

    /// The reason of a program with this in its window, and the text that it points to.
    fn of(content: &str, more: &str, options: &Options) -> Option<(Card, String)> {
        let mut text = format!(
            "{APP}component App {{\n  consume system\n  Column {{ {content} }}\n}}\n{more}"
        );
        text += &imports_for(&text);
        let project = Project::single("small.mos", text);
        let checked = check(&project);
        let mut errors = (checked.diagnostics.iter()).filter(|d| d.severity == Severity::Error);
        assert_eq!(errors.next().map(|d| &d.message), None);
        let system = Symbol::new(options.target.system.name());
        let (program, _) =
            crate::whole::ready(checked.program, options, Some(system)).expect("ready");
        let card = Card::of(&program, options)?;
        let text = match card {
            Card::Shows(_, span) => project.sources().slice(span).to_owned(),
            _ => String::new(),
        };
        Some((card, text))
    }

    fn on(target: &str, optimize: Optimize) -> Options {
        Options::release(Target::parse(target).expect("a target"), optimize)
    }

    #[test]
    fn only_what_needs_it() {
        let mac = on("aarch64-apple-darwin", Optimize::Balanced);
        let shows = |content: &str, more: &str| {
            of(content, more, &mac).map(|(card, text)| match card {
                Card::Shows(what, _) => (what.name(), text),
                card => panic!("{card:?}"),
            })
        };
        let small = "\"Hello\" Box(background: #ff000080, blur: 2px, shadow: shadow.md, opacity: 50%) Button(on click => print(\"\")) { \"Press\" }";
        assert_eq!(shows(small, GLOW), None);
        assert_eq!(shows("Box(backdrop_blur: 0px)", ""), None);
        assert_eq!(
            shows("Box(backdrop_blur: 12px)", ""),
            Some(("backdrop_blur", "12px".to_owned()))
        );
        assert_eq!(
            shows(
                "Button(use Glass, on click => print(\"\")) { \"Press\" }",
                GLASS
            ),
            Some(("backdrop_blur", "8px".to_owned()))
        );
        let (name, text) = shows("Glow(width: 10px, height: 10px)", GLOW).expect("a reason");
        assert_eq!(name, "pixel");
        assert!(text.contains("Glow"), "{text}");
        // Only another system shows it.
        let elsewhere = "if system.platform() == \"windows\" { Glow(width: 10px, height: 10px) }";
        assert_eq!(shows(elsewhere, GLOW), None);
        let here = elsewhere.replace("windows", "macos");
        assert!(shows(&here, GLOW).is_some());
    }

    #[test]
    fn scenes_need_it() {
        let mut mac = on("aarch64-apple-darwin", Optimize::Balanced);
        let ball = "scene3d.Scene3D(\"A ball\", size: 90px) { scene3d.Mesh(.sphere(1)) }";
        let (card, text) = of(ball, "import std.scene3d\n", &mac).expect("a reason");
        assert!(matches!(card, Card::Shows(CardUse::Scene, _)), "{card:?}");
        assert!(text.contains("Scene3D"), "{text}");
        mac.renderer = Renderer::Software;
        assert_eq!(of(ball, "import std.scene3d\n", &mac), None);
    }

    #[test]
    fn what_is_asked_for() {
        let of = |content: &str, options: &Options| of(content, "", options).map(|(card, _)| card);
        let levels = [
            Optimize::Speed,
            Optimize::Balanced,
            Optimize::Size,
            Optimize::Memory,
        ];
        for level in levels {
            let mut how = on("aarch64-apple-darwin", level);
            assert_eq!(of("\"Hello\"", &how), None);
            how.renderer = Renderer::Gpu;
            assert_eq!(of("\"Hello\"", &how), Some(Card::Asked));
            how.renderer = Renderer::Software;
            assert_eq!(of("Box(backdrop_blur: 12px)", &how), None);
        }
    }

    /// A finished library may have it, although the program has no use for it.
    #[test]
    fn programs_say_that_they_want_none() {
        let mac = on("aarch64-apple-darwin", Optimize::Balanced);
        for (content, has_window, card, says) in [
            ("\"Hello\"", true, false, true),
            ("\"Hello\"", false, false, false),
            ("Box(backdrop_blur: 12px)", true, true, false),
            ("Box(backdrop_blur: 12px)", false, false, false),
        ] {
            let text = format!("{APP}component App {{ {content} }}\n");
            let project = Project::single("small.mos", text);
            let program = check(&project).program;
            let (sources, system) = (project.sources(), Some(Symbol::new("macos")));
            let made =
                crate::whole::translate_for(program, sources, &mac, None, system, has_window)
                    .expect("C");
            assert_eq!(made.card.is_some(), card, "{content}");
            let mut files = made.files.iter();
            let says_so = files.any(|file| file.text.contains(".renderer = 1"));
            assert_eq!(says_so, says, "{content}");
        }
    }

    #[test]
    fn systems_that_never_have_it() {
        for (target, has_it) in [
            ("x86_64-unknown-linux-gnu", true),
            ("x86_64-pc-windows-gnu", true),
            ("aarch64-apple-ios", true),
            ("x86_64-unknown-linux-musl", false),
            ("aarch64-linux-android", false),
            ("wasm32-unknown-unknown", false),
        ] {
            for renderer in [Renderer::Auto, Renderer::Gpu] {
                let how = Options {
                    renderer,
                    ..on(target, Optimize::Speed)
                };
                let shown = of("Box(backdrop_blur: 12px)", "", &how);
                assert_eq!(shown.is_some(), has_it, "{target}");
            }
        }
    }
}
