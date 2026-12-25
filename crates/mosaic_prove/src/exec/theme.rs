//! Which theme code uses: that of the window, or that of a part of the interface, from an argument `theme`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use mosaic_base::Idx;
use mosaic_ir::opt::evaluate::{Evaluator, MOST_WORK, TokenValues};
use mosaic_ir::stacks::{PileId, Stacks};
use mosaic_ir::{Program, ThemeId, TokenId};
use mosaic_solver::{Formula, Rational};

use super::expr::constant;
use super::{Frame, Machine};
use crate::math::is_false;
use crate::scope::Scope;
use crate::value::Value;

/// The theme of a part of the interface.
#[derive(Debug)]
pub struct PartTheme {
    /// What it may be, each with when it is. `None` if nothing is known about it.
    may_be: Option<Vec<(Formula, PileId)>>,
    /// Tokens that were looked at.
    tokens: RefCell<HashMap<TokenId, Value>>,
}

/// What tokens are in each theme, for all questions about a program.
#[derive(Default)]
pub(crate) struct WorkedOut(RefCell<HashMap<PileId, TokenValues>>);

impl WorkedOut {
    fn token(
        &self,
        program: &Program,
        stacks: &Stacks,
        pile: PileId,
        id: TokenId,
    ) -> Option<Value> {
        let mut known = self.0.borrow_mut();
        let table = known.entry(pile).or_insert_with(|| {
            stacks.table(program, &mut Evaluator::new(program, MOST_WORK), pile)
        });
        constant(&table.constant(id)?)
    }
}

/// The theme in force at a place. `None` for that of the window.
pub(crate) type InForce = Option<Rc<PartTheme>>;

impl Machine<'_> {
    /// Runs code of a place, with the theme that is in force there. Functions that it calls use the same.
    pub(crate) fn with_theme<T>(&mut self, theme: InForce, f: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.theme_now.replace(theme);
        let result = f(self);
        self.theme_now = before;
        result
    }

    /// The theme for code of a block that runs now.
    pub(super) fn theme_here(&self, scope: Option<&Scope>) -> InForce {
        match &self.theme_now {
            Some(theme) => theme.clone(),
            None => scope.and_then(|scope| scope.0.theme.clone()),
        }
    }

    /// The theme that the value of an argument `theme` puts in force, and when it is none, so that nothing changes. `around` is in force
    /// where the argument is written.
    pub(crate) fn part_theme(&mut self, value: &Value, around: &InForce) -> (InForce, Formula) {
        let (value, none) = match self.settle(value) {
            Value::Cases(cases) => {
                let when = |tag: u32| {
                    let of_tag = cases.iter().filter(|case| case.tag == tag);
                    Formula::or(of_tag.map(|case| case.when.clone()))
                };
                let given = cases.iter().rfind(|case| case.tag == 1);
                let given = given.and_then(|case| case.parts.first().cloned());
                match given {
                    Some(value) => (self.settle(&value), when(0)),
                    None => return (around.clone(), Formula::TRUE),
                }
            }
            value => (value, Formula::FALSE),
        };
        let may_be = match &value {
            Value::Num(number) => self.g.cx.choices(number),
            _ => None,
        }
        .and_then(|choices| {
            let theme = |number: &Rational| {
                let number = usize::try_from(number.to_i64()?).ok()?;
                (number < self.program.themes.len()).then(|| ThemeId::new(number))
            };
            let all = choices.into_iter();
            all.map(|(when, number)| Some((when & !&none, theme(&number)?)))
                .collect::<Option<Vec<_>>>()
        });
        let others = match around {
            Some(around) => around.may_be.clone(),
            None => Some(self.themes().to_vec()).filter(|all| !all.is_empty()),
        };
        let mut may_be = may_be.and_then(|given| self.on_each(given, others.as_deref()?));
        if !is_false(&none) {
            may_be = may_be.zip(others).map(|(mut all, others)| {
                all.extend(
                    others
                        .into_iter()
                        .map(|(when, theme)| (when & &none, theme)),
                );
                all
            });
        }
        let part = PartTheme {
            may_be,
            tokens: RefCell::default(),
        };
        (Some(Rc::new(part)), none)
    }

    /// What each of these themes makes of each of the themes around it.
    fn on_each(
        &self,
        given: Vec<(Formula, ThemeId)>,
        around: &[(Formula, PileId)],
    ) -> Option<Vec<(Formula, PileId)>> {
        let mut found = Vec::new();
        for (when, theme) in given {
            let mut piles: Vec<(Vec<Formula>, PileId)> = Vec::new();
            for (is_around, pile) in around {
                let pile = self.stacks.on(*pile, theme, None);
                match piles.iter_mut().find(|(_, known)| *known == pile) {
                    Some((all, _)) => all.push(is_around.clone()),
                    None => piles.push((vec![is_around.clone()], pile)),
                }
            }
            // One of those around is always there.
            if let [(_, pile)] = piles[..] {
                found.push((when, pile));
                continue;
            }
            let each = piles.into_iter();
            found.extend(each.map(|(all, pile)| (Formula::or(all) & &when, pile)));
        }
        Some(found)
    }

    /// A token of the theme that is in force for code of this block.
    pub(crate) fn token_at(&mut self, scope: Option<&Scope>, id: TokenId) -> Value {
        match self.theme_here(scope) {
            Some(part) => self.token_of(&part, id),
            None => self.token(id),
        }
    }

    fn token_of(&mut self, part: &Rc<PartTheme>, id: TokenId) -> Value {
        if let Some(value) = part.tokens.borrow().get(&id) {
            return value.clone();
        }
        let program = self.program;
        let token = &program.tokens[id];
        let (value, issues) = self.with_theme(Some(part.clone()), |m| {
            m.isolated(|m| {
                let known = |may_be: &Vec<_>| m.known_token(may_be, id);
                if let Some(value) = part.may_be.as_ref().and_then(known) {
                    return value;
                }
                if let Some(derived) = &token.derived {
                    return m.expr(derived, &mut Frame::default());
                }
                let Some(may_be) = &part.may_be else {
                    return m.any(
                        &format!("`{}` of a theme that isn't known", token.name),
                        token.ty,
                    );
                };
                m.one_of_themes(may_be, id)
            })
        });
        self.raise(&issues);
        part.tokens.borrow_mut().insert(id, value.clone());
        value
    }

    /// The value of a token in one of these themes, whose conditions exclude each other and of which one holds.
    pub(super) fn one_of_themes(&mut self, themes: &[(Formula, PileId)], id: TokenId) -> Value {
        let (program, stacks) = (self.program, self.stacks.clone());
        let values = themes.iter().map(|(_, pile)| {
            let own = stacks.value(program, *pile, id).expect("it is checked");
            // It is made from other tokens of the same theme. With only that one in force these are constants, so a search for a color that
            // can be read ends where it does in a run. Otherwise each step of it would be a question about both themes.
            let theme = match themes {
                [_] => self.theme_now.clone(),
                _ => Some(Some(self.alone(*pile))),
            };
            let before = std::mem::replace(&mut self.theme_now, theme);
            let own = self.expr(own, &mut Frame::default());
            self.theme_now = before;
            own
        });
        let values = values.collect();
        self.one_of_values(themes, values)
    }

    /// A token that is constant in each of these themes. It is worked out without the solver: what the themes make of their colors, step by
    /// step, would be more than all else that a question is about.
    pub(super) fn known_token(
        &mut self,
        themes: &[(Formula, PileId)],
        id: TokenId,
    ) -> Option<Value> {
        let known = self.worked_out.clone();
        let one = |(_, pile): &(_, PileId)| known.token(self.program, &self.stacks, *pile, id);
        let values = themes.iter().map(one).collect::<Option<Vec<_>>>()?;
        (!values.is_empty()).then(|| self.one_of_values(themes, values))
    }

    /// The value for one of these themes, whose conditions exclude each other and of which one holds.
    fn one_of_values(&mut self, themes: &[(Formula, PileId)], values: Vec<Value>) -> Value {
        let mut value: Option<Value> = None;
        for ((when, _), own) in themes.iter().zip(values).rev() {
            value = Some(match value {
                None => own,
                Some(other) if other.is_same(&own) => own,
                Some(other) => self.join(when, own, other),
            });
        }
        value.expect("there is a theme")
    }

    /// A theme as if no other one could be in force.
    fn alone(&mut self, pile: PileId) -> Rc<PartTheme> {
        let part = || {
            Rc::new(PartTheme {
                may_be: Some(vec![(Formula::TRUE, pile)]),
                tokens: RefCell::default(),
            })
        };
        let known = self.environment.alone.entry(pile);
        known.or_insert_with(part).clone()
    }

    /// Whether the theme is dark that is in force for code of this block.
    pub(crate) fn dark_at(&mut self, scope: Option<&Scope>) -> Formula {
        let tokens = self.program.tokens.iter_enumerated();
        let token = tokens.into_iter().find(|(_, t)| t.name == "look.dark");
        match (self.theme_here(scope), token) {
            (Some(part), Some((id, _))) => {
                let value = self.token_of(&part, id);
                self.truth(&value)
            }
            _ => self.dark(),
        }
    }
}
