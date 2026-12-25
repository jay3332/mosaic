//! Titles of the program and its windows in all languages.
//!
//! Systems show them before the program runs, and stores without running it at all. So they are worked out here, as those in the program's
//! own language are.

use mosaic_ir::opt::evaluate::{Evaluator, Outcome};
use mosaic_ir::{Code, Const, ExprKind};

use crate::checker::Checker;
use crate::consts::STEPS;

/// A title, as it is written.
#[derive(Clone)]
pub(super) struct Title {
    pub code: Code,
    /// What it is, for translators.
    pub what: &'static str,
    /// The window that has it, by its number. Without one it is that of the program.
    pub window: Option<usize>,
}

impl Checker<'_> {
    /// Gives the program and its windows their titles. The code of the titles has the translations by now.
    pub(super) fn say_titles(&mut self, titles: &[Title]) {
        let mut found = Vec::new();
        for (i, tag) in self.program.languages.iter().enumerate() {
            let mut evaluator = Evaluator::new(&self.program, STEPS).in_language(tag.as_str());
            for title in titles {
                // One with a number or a date can be too much to work out here. It stays as it is.
                if let (Outcome::Done, Some(value)) = evaluator.code(&title.code)
                    && let ExprKind::Const(Const::Str(text)) = &value.kind
                {
                    found.push((i, *tag, title.window, text.to_string(), value));
                }
            }
        }
        let Some(app) = &mut self.program.app else {
            return;
        };
        for (i, tag, window, text, value) in found {
            let (own, others) = match window {
                None if i == 0 => {
                    app.title = text;
                    continue;
                }
                None => (Some(app.title.as_str()), &mut app.titles),
                Some(window) => {
                    let Some(window) = app.windows.get_mut(window) else {
                        continue;
                    };
                    let mut args = window.args.iter_mut();
                    let own = args.find(|(name, _)| *name == "title");
                    let own = own.map(|(_, own)| own);
                    if i == 0 {
                        if let Some(own) = own {
                            *own = value;
                        }
                        continue;
                    }
                    let own = own.and_then(|own| match &own.kind {
                        ExprKind::Const(Const::Str(own)) => Some(own.as_str()),
                        _ => None,
                    });
                    (own, &mut window.titles)
                }
            };
            if own != Some(text.as_str()) {
                others.push((tag, text));
            }
        }
    }
}
