//! Which theme code uses: that of the window, or that of a part of the interface, from an argument `theme`.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use mosaic_abi::follows_text;
use mosaic_base::{BitSet, Idx, Span};
use mosaic_ir::opt::evaluate::{Evaluator, MOST_WORK, TokenValues};
use mosaic_ir::opt::growing;
use mosaic_ir::stacks::{PileId, Places, Stacks, Window};
use mosaic_ir::visit::read::{self, Visitor};
use mosaic_ir::{CompId, CompUse, Const, Expr, ExprKind, Program, ThemeId, TokenId, Ty};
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

/// What is found out once, for all questions about a program.
#[derive(Default)]
pub(crate) struct WorkedOut {
    /// What tokens are in each theme.
    tokens: RefCell<HashMap<PileId, TokenValues>>,
    named: OnceCell<Named>,
    laid: OnceCell<Vec<PileId>>,
    /// The tokens that aren't the same at all sizes of text.
    growing: OnceCell<BitSet>,
}

/// What code of the program names.
struct Named {
    /// The themes, for some `theme:`.
    themes: BTreeSet<u32>,
    /// The components that others use.
    comps: BTreeSet<u32>,
}

impl WorkedOut {
    /// The themes that a component may be in besides those of the window: any that a `theme:` in the program can name, on those that can be around it.
    /// A component that only a window shows has none around it.
    pub(super) fn themes_around(
        &self,
        program: &Program,
        stacks: &Stacks,
        comp: Option<CompId>,
    ) -> Vec<PileId> {
        let named = self.named.get_or_init(|| Named::in_program(program));
        let windows = program.app.iter().flat_map(|app| &app.windows);
        let mut windows = windows.map(|window| window.comp);
        if comp.is_none_or(|comp| {
            windows.any(|shown| shown == comp) && !named.comps.contains(&(comp.index() as u32))
        }) {
            return Vec::new();
        }
        let themes = named.themes.iter().map(|id| ThemeId(*id));
        let themes = themes.filter(|id| !program.hidden_themes.contains(id));
        if program.laid.is_empty() {
            return themes.map(|id| stacks.alone(id, None)).collect();
        }
        self.laid(program, stacks).to_vec()
    }

    /// Everything that a `theme:` of the program puts in force somewhere.
    pub(super) fn laid(&self, program: &Program, stacks: &Stacks) -> &[PileId] {
        self.laid.get_or_init(|| {
            let places = Places::of(program, stacks, &Window::ALL);
            let all = places.pairs().iter().map(|(_, inner)| *inner);
            all.collect::<BTreeSet<_>>().into_iter().collect()
        })
    }

    fn token(
        &self,
        program: &Program,
        stacks: &Stacks,
        pile: PileId,
        id: TokenId,
    ) -> Option<Value> {
        let mut known = self.tokens.borrow_mut();
        let table = known.entry(pile).or_insert_with(|| {
            stacks.table(program, &mut Evaluator::new(program, MOST_WORK), pile)
        });
        constant(&table.constant(id)?)
    }

    /// The value of a token in one of these themes as code that says it outright, also if it has parts, such as a font.
    fn written(
        &self,
        program: &Program,
        stacks: &Stacks,
        pile: PileId,
        id: TokenId,
    ) -> Option<Expr> {
        let evaluator = &mut Evaluator::new(program, MOST_WORK);
        let mut known = self.tokens.borrow_mut();
        let table = known.entry(pile);
        let table = table.or_insert_with(|| stacks.table(program, evaluator, pile));
        evaluator.written(table, id, Span::default())
    }
}

impl Named {
    fn in_program(program: &Program) -> Self {
        struct Finder<'p>(&'p Program, Named);
        impl Visitor for Finder<'_> {
            fn expr(&mut self, expr: &Expr) {
                if let ExprKind::Const(Const::Int(id)) = &expr.kind
                    && let Ty::Opaque(ty) = self.0.types.get(expr.ty)
                    && self.0.opaques[*ty].name == "Theme"
                {
                    self.1.themes.extend(u32::try_from(*id));
                }
                read::walk_expr(self, expr);
            }

            fn comp_use(&mut self, usage: &CompUse) {
                self.1.comps.insert(usage.comp.index() as u32);
                read::walk_comp_use(self, usage);
            }
        }
        let named = Self {
            themes: BTreeSet::new(),
            comps: BTreeSet::new(),
        };
        let mut finder = Finder(program, named);
        read::walk_program(&mut finder, program);
        finder.1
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

    /// Takes down whether a token that is looked at follows the size of text.
    pub(super) fn may_grow(&self, id: TokenId) {
        let all = self
            .worked_out
            .growing
            .get_or_init(|| growing(self.program));
        if all.contains(id.index()) {
            self.environment.grows.set(true);
        }
    }

    fn token_of(&mut self, part: &Rc<PartTheme>, id: TokenId) -> Value {
        self.may_grow(id);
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
        let known = self.worked_out.clone();
        let name = program.tokens[id].name;
        let values = themes.iter().map(|(_, pile)| {
            if stacks.step(*pile) > 0 && follows_text(name.as_str()) {
                // What the theme says is for text of the usual size.
                return match known.written(program, &stacks, *pile, id) {
                    Some(own) => self.expr(&own, &mut Frame::default()),
                    None => {
                        let what = format!("`{name}` with larger text");
                        self.any(&what, program.tokens[id].ty)
                    }
                };
            }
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
