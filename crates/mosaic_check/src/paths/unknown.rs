//! What is said about a path that isn't known while the program is built.

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::opt::paths::{Unknown, What};
use mosaic_ir::{CellId, CellKind, CompId};

use super::is_around;
use crate::assets::Wanted;
use crate::checker::Checker;

impl Checker<'_> {
    /// Nothing if it is wrong for another reason.
    pub(super) fn unknown_path(&self, unknown: &Unknown) -> Option<Diagnostic> {
        let computed = self.opener.calls.get(&unknown.call)?;
        let wanted = computed.wanted;
        let is_own = |place: &Span| !self.project.is_std(place.file);
        let calls = unknown.way.iter().map(|(_, call)| *call);
        let mut places = [unknown.at].into_iter().chain(calls);
        let at = places.find(is_own).unwrap_or(unknown.at);
        let is_inside = matches!(
            unknown.what,
            What::Work | What::Constant(_) | What::Language | What::Inside
        );
        if is_inside && self.diagnostics.iter().any(Diagnostic::is_error) {
            // A mistake elsewhere can be the reason.
            return None;
        }
        let message = self.why_unknown(&unknown.what)?;
        let mut diagnostic = Diagnostic::error("asset.constant", at, message);
        // The way down to the call that opens the file.
        for (func, call) in unknown.way.iter().rev() {
            let name = self.func_name(*func);
            let is_lambda =
                self.program.funcs[*func].captures > 0 || is_around(*call, unknown.call);
            if is_own(call) && !is_lambda {
                diagnostic = diagnostic.label(*call, format!("it goes to `{name}` here"));
            }
        }
        if is_own(&unknown.call) && !is_around(unknown.call, at) {
            let opens = match wanted {
                Wanted::Names | Wanted::Texts => "the folder is read here",
                _ => "the file is opened here",
            };
            diagnostic = diagnostic.label(unknown.call, opens);
        }
        let is_choice = computed.is_choice && is_around(computed.path, unknown.at);
        Some(diagnostic.note(self.instead(&unknown.what, wanted, is_choice)))
    }

    fn why_unknown(&self, what: &What) -> Option<String> {
        let why = match what {
            What::Cell(comp, cell) => self.why_unknown_cell(*comp, *cell),
            What::Given(func, local) => {
                let name = self.program.funcs[*func].locals.get(*local);
                let name = name.map_or("", |local| local.name.as_str());
                (!name.is_empty()).then(|| format!("it is made of `{name}`"))
            }
            What::Func(func) => Some(format!("it is made with `{}`", self.func_name(*func))),
            What::Language => Some("it depends on the language".to_owned()),
            What::Other | What::Inside => None,
            What::Constant(_) | What::Many | What::Work => {
                let why = match what {
                    What::Constant(id) => {
                        let name = self.program.globals[*id].name;
                        format!(
                            "the constant `{name}` is too much work, or depends on the language"
                        )
                    }
                    What::Many => "there are too many".to_owned(),
                    _ => "it is too much work".to_owned(),
                };
                return Some(format!(
                    "this path can't be computed while the program is built: {why}"
                ));
            }
            What::Wrong => return None,
        };
        let why = why.map_or_else(String::new, |why| format!(": {why}"));
        Some(format!(
            "this path is only known when the program runs{why}"
        ))
    }

    fn why_unknown_cell(&self, comp: CompId, cell: CellId) -> Option<String> {
        let cell = &self.program.comps[comp].cells[cell];
        let name = cell.name;
        Some(match &cell.kind {
            CellKind::State(_) => format!("`{name}` is state"),
            CellKind::Prop => format!("`{name}` is a property"),
            _ if name.as_str().is_empty() => return None,
            _ => format!("it is made of `{name}`"),
        })
    }

    /// What to write instead.
    fn instead(&self, what: &What, wanted: Wanted, is_choice: bool) -> String {
        let call = super::called(wanted);
        let (given, one, other) = match wanted {
            Wanted::Picture | Wanted::Icon => ("picture", "night.png", "day.png"),
            Wanted::Model => ("model", "chair.glb", "table.glb"),
            Wanted::Media => ("recording", "rain.mp3", "wind.mp3"),
            Wanted::Text => ("text", "long.md", "short.md"),
            Wanted::Bytes => ("bytes", "long.pdf", "short.pdf"),
            Wanted::Value => ("value", "summer.json", "winter.json"),
            Wanted::Names => ("list of names", "new", "old"),
            Wanted::Texts => ("list of texts", "new", "old"),
        };
        match what {
            What::Constant(_) | What::Work | What::Many => {
                "a constant with nothing but the names is little work; keep it apart from what is made of the files".to_owned()
            }
            What::Language => {
                "a text for people, such as `n.text()`, is in the language of whoever reads it; in a path, `\"$n\"` is the same everywhere".to_owned()
            }
            _ if is_choice => format!(
                "files are read when the program is built; to choose between several, write each: `if … {{ {call}(\"{one}\") }} else {{ {call}(\"{other}\") }}`"
            ),
            What::Cell(comp, cell)
                if matches!(self.program.comps[*comp].cells[*cell].kind, CellKind::Prop) =>
            {
                format!(
                    "files are read when the program is built; give the component the {given} itself, with `{call}(…)` where it is used"
                )
            }
            _ => format!(
                "files are read when the program is built; read all of them in a constant and choose from it: `const all = names.map(name => (name, {call}(name)))`"
            ),
        }
    }
}
