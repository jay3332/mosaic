//! Tokens that need their own value.

use std::collections::BTreeSet;

use mosaic_base::{Diagnostic, Idx, Span, Symbol};
use mosaic_ir::visit::Visitor;
use mosaic_ir::{Expr, FuncBody, FuncId, ThemeId, TokenId};

use super::values::Used;
use crate::checker::Checker;
use crate::hash::Map;

/// Something on the way from a token to itself.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Step {
    Token(TokenId),
    Func(FuncId),
}

/// What the code of functions uses, which is the same in all themes.
#[derive(Default)]
pub(super) struct Uses(Map<FuncId, Vec<(Step, Span)>>);

impl Uses {
    fn of(e: &Expr) -> Vec<(Step, Span)> {
        let mut used = Used::default();
        used.expr(e);
        let tokens = used
            .tokens
            .into_iter()
            .map(|(id, at)| (Step::Token(id), at));
        let funcs = used.funcs.into_iter().map(|(id, at)| (Step::Func(id), at));
        let mut all: Vec<_> = tokens.chain(funcs).collect();
        all.sort_by_key(|(_, at)| (at.file, at.start));
        all
    }
}

impl Checker<'_> {
    /// Reports tokens that need their own value. Each circle is one mistake, whatever themes have it.
    ///
    /// Gives the tokens of each theme that are in a circle.
    pub(super) fn theme_circles(&mut self) -> Map<ThemeId, BTreeSet<TokenId>> {
        let mut uses = Uses::default();
        let mut known: BTreeSet<Vec<(TokenId, Option<ThemeId>)>> = BTreeSet::new();
        let mut in_circle: Map<ThemeId, BTreeSet<TokenId>> = Map::default();
        let mut found = Vec::new();
        for theme in self.themes.infos.indices() {
            for steps in self.circles_in(theme, &mut uses) {
                let tokens = steps.iter().filter_map(|(step, _)| match step {
                    Step::Token(id) => Some(*id),
                    Step::Func(_) => None,
                });
                let tokens: BTreeSet<TokenId> = tokens.collect();
                in_circle.entry(theme).or_default().extend(&tokens);
                // A theme can only have a circle with values that it has.
                if tokens.iter().any(|id| self.giver(theme, *id).is_none()) {
                    continue;
                }
                let given = tokens.iter().map(|id| (*id, self.giver(theme, *id)));
                if known.insert(given.collect()) {
                    found.push((theme, steps));
                }
            }
        }
        for (theme, steps) in found {
            self.report_theme_circle(theme, &steps);
        }
        in_circle
    }

    /// The circles of a theme: each a list of uses, the last one of the token whose value has the first one.
    fn circles_in(&self, theme: ThemeId, uses: &mut Uses) -> Vec<Vec<(Step, Span)>> {
        #[derive(Clone, Copy, PartialEq)]
        enum Mark {
            Open(usize),
            Done,
        }
        let values = &self.program.themes[theme].values;
        let of_tokens: Vec<_> = values.iter().map(Uses::of).collect();
        let mut marks: Map<Step, Mark> = Map::default();
        let mut found = Vec::new();
        for token in values.indices() {
            let start = Step::Token(token);
            if marks.contains_key(&start) {
                continue;
            }
            marks.insert(start, Mark::Open(0));
            let mut path = vec![(start, 0, values[token].span)];
            while let Some((at, next, _)) = path.last_mut() {
                let inside = match *at {
                    Step::Token(id) => &of_tokens[id.index()],
                    Step::Func(id) => {
                        uses.0
                            .entry(id)
                            .or_insert_with(|| match &self.program.funcs[id].body {
                                FuncBody::Expr(body) => Uses::of(body),
                                _ => Vec::new(),
                            })
                    }
                };
                let Some((to, span)) = inside.get(*next).copied() else {
                    marks.insert(*at, Mark::Done);
                    path.pop();
                    continue;
                };
                *next += 1;
                match marks.get(&to) {
                    Some(Mark::Done) => {}
                    Some(Mark::Open(from)) => {
                        // Functions that call each other are fine.
                        let circle = &path[*from..];
                        let first = circle.iter().position(|p| matches!(p.0, Step::Token(_)));
                        if let Some(first) = first {
                            let mut steps: Vec<(Step, Span)> =
                                circle.iter().skip(1).map(|p| (p.0, p.2)).collect();
                            steps.push((to, span));
                            let count = steps.len();
                            steps.rotate_left(first % count);
                            found.push(steps);
                        }
                    }
                    None => {
                        marks.insert(to, Mark::Open(path.len()));
                        path.push((to, 0, span));
                    }
                }
            }
        }
        found
    }

    fn report_theme_circle(&mut self, theme: ThemeId, steps: &[(Step, Span)]) {
        let Some((Step::Token(last), _)) = steps.last().copied() else {
            return;
        };
        let name = self.token_name(last);
        let shown = self.theme_shown(theme);
        let mut diagnostic = Diagnostic::error(
            "theme.cycle",
            steps[0].1,
            if steps.len() == 1 {
                format!("the token `{name}` can't be made from itself")
            } else {
                format!("the token `{name}` needs its own value in {shown}")
            },
        );
        let named = |step: Step| -> Symbol {
            match step {
                Step::Token(id) => self.token_name(id),
                Step::Func(id) => self.func_name(id),
            }
        };
        for pair in steps.windows(2) {
            let (from, to) = (named(pair[0].0), named(pair[1].0));
            diagnostic = diagnostic.label(pair[1].1, format!("`{from}` uses `{to}` here"));
        }
        // A theme can make a circle out of values that are right in the one that it extends.
        let inherited = steps.iter().any(
            |(step, _)| matches!(step, Step::Token(id) if self.giver(theme, *id) != Some(theme)),
        );
        if inherited {
            diagnostic =
                diagnostic.note("values that a theme takes over use the tokens that it has itself");
        }
        self.report(diagnostic);
    }
}
