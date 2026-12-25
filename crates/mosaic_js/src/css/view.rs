//! Views as the rest of the module sees them: values under conditions, the weakest first.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use mosaic_abi::{Interaction, NodeKind, PropId, ValueKind};
use mosaic_base::define_index;
use mosaic_ir::style::{Cond, Constant, Slot, Source, Style, StyleValue, Widths};
use mosaic_ir::{CompId, Const, Conversion, Expr, ExprKind, Program, Ty};

use super::slot::{Test, each_result, tests, underlying};
use super::state::{Reader, Val, matters};
use super::value::{self, case, goes_outward, parts, token_in};
use super::when::{Fact, Marker, Switch, What, When};

define_index! {
    /// A view that was given to [`super::Css`]: a node of the program, or such a node with what a call adds to it.
    ViewId;
}

impl ViewId {
    pub(crate) const fn marker(self) -> Marker {
        self.0
    }
}

/// What the HTML of a view says about its state. It decides which selectors conditions become.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meaning {
    /// `disabled` is an attribute of the element, as on `<button>` and `<fieldset>`. Otherwise it is `aria-disabled=true`.
    pub has_disabled: bool,
    /// Something around the view can be disabled.
    pub disabled_around: bool,
    /// Something inside can have the focus.
    pub focus_inside: bool,
    /// Something can be dropped on it, so the runtime sets `data-over`.
    pub takes_drops: bool,
    /// People click, drag or press it, and it isn't a `<button>`, so its text can't be selected.
    pub is_pressed: bool,
    /// It has a `theme`, so its element has `data-theme`.
    pub has_theme: bool,
    /// Something directly in it has an `exit`, which the runtime shows in this element.
    pub has_leaving: bool,
    /// The selector for `checked`.
    pub checked: &'static str,
    /// The selector for `selected`.
    pub selected: &'static str,
}

impl Default for Meaning {
    fn default() -> Self {
        Self {
            has_disabled: false,
            disabled_around: false,
            focus_inside: true,
            takes_drops: false,
            is_pressed: false,
            has_theme: false,
            has_leaving: false,
            checked: "[aria-checked=true]",
            selected: "[aria-selected=true]",
        }
    }
}

/// What is known about a value that the program computes.
#[derive(Clone, Debug)]
pub(crate) struct Known {
    /// Everything it can be, if that matters for the property.
    pub tests: Vec<Test>,
    /// A number stands for itself.
    pub plain: bool,
}

/// What a view has by itself, or what a call adds to one.
#[derive(Clone, Debug)]
pub(crate) struct Own {
    pub style: Style,
    pub known: HashMap<(u8, PropId), Known>,
    /// For each slot that says whether another one has a value, that one.
    pub some: HashMap<u8, u8>,
    /// Slots with the width of the component. The style has them as conditions.
    pub widths: HashMap<u8, Widths>,
    /// The component whose width `self.width` is.
    pub comp: Option<CompId>,
    /// The ends of the expression in each slot. `None` is one that is neither a constant nor a token.
    pub leaves: HashMap<u8, Vec<Option<Expr>>>,
    /// Slots that can have `none`.
    pub optional: HashSet<u8>,
    /// It has a text, and that is never without letters.
    pub has_letters: bool,
    /// For a slot with the same expression as an earlier one, that one: `border` is written once and sets four colors.
    pub same: HashMap<u8, u8>,
}

impl Own {
    pub fn new(
        program: &Program,
        read: &Reader<'_>,
        style: &Style,
        slots: &[Slot<'_>],
        comp: Option<CompId>,
    ) -> Self {
        let mut own = Self {
            style: style.clone(),
            known: HashMap::new(),
            some: HashMap::new(),
            widths: HashMap::new(),
            comp,
            leaves: HashMap::new(),
            optional: HashSet::new(),
            has_letters: false,
            same: HashMap::new(),
        };
        let entries = style
            .rules
            .iter()
            .flat_map(|rule| &rule.values)
            .chain(&style.base);
        let expr_in = |index: u8| {
            let slot = slots.iter().find(|slot| slot.index == index)?;
            match slot.source {
                Source::Code { expr, .. } => Some(expr),
                Source::SelfWidth(_) => None,
            }
        };
        let texts = entries
            .clone()
            .filter(|(prop, _)| *prop == PropId::Text)
            .map(|(_, value)| match value {
                StyleValue::Const(constant) => has_letters(program, constant.expr()),
                StyleValue::Slot(slot) => expr_in(*slot).is_some_and(|e| has_letters(program, e)),
                StyleValue::Token(_) => false,
            });
        own.has_letters = texts.reduce(|a, b| a && b).unwrap_or(false);
        let uses: Vec<(u8, PropId)> = entries
            .filter_map(|(prop, value)| match value {
                StyleValue::Slot(slot) => Some((*slot, *prop)),
                _ => None,
            })
            .collect();
        for (i, slot) in slots.iter().enumerate() {
            let earlier = slots[..i].iter().find(|earlier| {
                let (Source::Code { expr: a, .. }, Source::Code { expr: b, .. }) =
                    (&earlier.source, &slot.source)
                else {
                    return false;
                };
                (earlier.kind, earlier.some.is_some()) == (slot.kind, slot.some.is_some())
                    && value::repeats(a, b)
            });
            if let Some(earlier) = earlier {
                own.same.insert(slot.index, earlier.index);
            }
            if let Some(some) = slot.some {
                own.some.insert(some, slot.index);
            }
            match slot.source {
                Source::SelfWidth(range) => {
                    own.widths.insert(slot.index, range);
                }
                Source::Code { expr, .. } => {
                    let mut leaves = Vec::new();
                    each_result(expr, &mut |e| {
                        let is_known = matches!(e.kind, ExprKind::Token(_) | ExprKind::None)
                            || Constant::new(e).is_some()
                            || token_in(e).is_some();
                        leaves.push(is_known.then(|| e.clone()));
                    });
                    own.leaves.insert(slot.index, leaves);
                    let ty = underlying(program, expr.ty);
                    if matches!(program.types.get(ty), Ty::Optional(_)) {
                        own.optional.insert(slot.index);
                    }
                    for (_, prop) in uses.iter().filter(|(index, _)| *index == slot.index) {
                        let known = know(program, read, *prop, expr, slot.some.is_some());
                        own.known.insert((slot.index, *prop), known);
                    }
                }
            }
        }
        own
    }

    /// For a class that the program switches, whether it is on for each end of the expression in its slot.
    pub fn leaves_for(&self, what: What) -> Vec<Option<bool>> {
        let What::Slot(slot, test) = what else {
            return Vec::new();
        };
        let leaves = self.leaves.get(&slot).into_iter().flatten();
        leaves.map(|leaf| test.holds(leaf.as_ref()?)).collect()
    }
}

/// Whether a text is never empty, as far as one can see. Numbers and the like always have a letter.
fn has_letters(program: &Program, text: &Expr) -> bool {
    let mut all = true;
    each_result(text, &mut |e| {
        all &= match &e.kind {
            ExprKind::Const(Const::Str(text)) => !text.as_str().is_empty(),
            ExprKind::Concat(parts) => parts.iter().any(|part| has_letters(program, part)),
            ExprKind::Convert(Conversion::ToString, inner) => {
                let ty = underlying(program, inner.ty);
                !matches!(program.types.get(ty), Ty::Str) || has_letters(program, inner)
            }
            _ => false,
        };
    });
    all
}

/// `is_there` says that the value counts only if there is one.
fn know(program: &Program, read: &Reader<'_>, prop: PropId, expr: &Expr, is_there: bool) -> Known {
    let mut ty = underlying(program, expr.ty);
    while let Ty::Optional(inner) = program.types.get(ty) {
        ty = underlying(program, *inner);
    }
    let plain = !matches!(program.types.get(ty), Ty::Enum(..));
    let values = |id| read.themes.values(id);
    let mut found: Vec<Test> = match matters(prop) {
        Some(kinds) => tests(program, prop, kinds, expr, &values)
            .into_iter()
            .collect(),
        None if prop.kind() == ValueKind::Paint && !plain => {
            // A gradient that goes outward needs an element of its own.
            let mut outward = false;
            each_result(expr, &mut |e| {
                outward |= match &e.kind {
                    ExprKind::Token(id) => values(*id).iter().any(goes_outward),
                    ExprKind::None | ExprKind::Variant(0 | 1 | 3 | 5, _) => false,
                    ExprKind::Variant(2, _) => goes_outward(e),
                    ExprKind::Variant(4, _) => {
                        let layers = case(e).map(|(_, layers)| layers).unwrap_or_default();
                        let layers = layers.first().map(parts).unwrap_or_default();
                        layers.is_empty()
                            || layers.iter().any(|e| case(e).is_none() || goes_outward(e))
                    }
                    _ => true,
                };
            });
            outward.then_some(Test::Tag(2)).into_iter().collect()
        }
        None => Vec::new(),
    };
    if is_there {
        found.retain(|test| *test != Test::None);
    }
    Known {
        tests: found,
        plain,
    }
}

/// A view as it was given.
#[derive(Clone, Debug)]
pub(crate) struct View {
    pub kind: NodeKind,
    /// The view without what the last call adds.
    pub base: Option<ViewId>,
    /// The view without what any call adds.
    pub node: ViewId,
    pub own: Own,
    pub meaning: Meaning,
    /// For readable names.
    pub name: String,
}

/// What a block changes besides values: what children do, or the place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    FillsX,
    FillsY,
    HoldsScroll,
    CutShort,
    CutStretched,
    OthersX,
    OthersY,
    /// The place is this one of those that are known for the view.
    Place(usize),
}

/// Values that apply together.
#[derive(Clone, Debug, Default)]
pub(crate) struct Block {
    pub when: Option<When>,
    pub values: Vec<(PropId, Option<Val>)>,
    pub change: Option<Change>,
}

impl Block {
    pub fn when(&self) -> When {
        self.when.clone().unwrap_or_else(When::always)
    }

    /// Whether an earlier block makes no difference when this one applies.
    pub fn hides(&self, earlier: &Self) -> bool {
        let is_here = |prop: PropId| self.values.iter().any(|(own, _)| *own == prop);
        let is_hidden = match (earlier.change, self.change) {
            (None, _) | (Some(Change::Place(_)), Some(Change::Place(_))) => true,
            (one, other) => one == other,
        };
        is_hidden && earlier.values.iter().all(|(prop, _)| is_here(*prop))
    }

    pub const fn is_always(&self) -> bool {
        self.when.is_none()
    }

    pub fn change(when: When, change: Change) -> Self {
        Self {
            when: (!when.is_always()).then_some(when),
            values: Vec::new(),
            change: Some(change),
        }
    }
}

/// Turns styles into blocks.
pub(crate) struct Blocks<'a, 'p> {
    pub read: &'a Reader<'p>,
    /// How `self.width` of a component is asked for: the number of px that its padding and border take, or `None` by the program.
    pub query: &'a dyn Fn(CompId) -> Option<f32>,
}

impl Blocks<'_, '_> {
    /// The blocks of what a view has by itself, or of what a call adds. `owner` has the slots.
    pub fn of(&self, owner: ViewId, own: &Own, takes_drops: bool) -> Vec<Block> {
        let mut out = Vec::new();
        self.add(None, &own.style.base, owner, own, &mut out);
        for rule in &own.style.rules {
            let when = self.when(&rule.cond, owner, own, takes_drops);
            if !when.is_never() {
                self.add(Some(when), &rule.values, owner, own, &mut out);
            }
        }
        out
    }

    fn add(
        &self,
        when: Option<When>,
        values: &[(PropId, StyleValue)],
        owner: ViewId,
        own: &Own,
        out: &mut Vec<Block>,
    ) {
        let when = when.filter(|when| !when.is_always());
        let mut main = Block {
            when: when.clone(),
            ..Block::default()
        };
        // What depends on more than the condition comes after it.
        let mut more: Vec<Block> = Vec::new();
        let mut push = |also: When, prop: PropId, val: Option<Val>| {
            let when = when
                .clone()
                .map_or_else(|| also.clone(), |when| when.and(&also));
            if when.is_never() {
                return;
            }
            let when = (!when.is_always()).then_some(when);
            match more.iter_mut().find(|block| block.when == when) {
                Some(block) => block.values.push((prop, val)),
                None => more.push(Block {
                    when,
                    values: vec![(prop, val)],
                    change: None,
                }),
            }
        };
        for (prop, value) in values {
            match value {
                StyleValue::Const(constant) => {
                    let val = Val::Const(Rc::new(constant.clone()));
                    main.values.push((*prop, Some(val)));
                }
                StyleValue::Token(id) => {
                    let themes = &self.read.themes;
                    let values = themes.values(*id);
                    let is_same = matters(*prop).is_none_or(|kinds| {
                        let mut tests = values.iter().map(|e| super::slot::test(kinds, e));
                        let first = tests.next();
                        tests.all(|test| Some(test) == first)
                    });
                    if is_same {
                        let is_unset = values.iter().all(super::state::is_none);
                        main.values
                            .push((*prop, (!is_unset).then_some(Val::Token(*id))));
                        continue;
                    }
                    for mode in &themes.modes {
                        let constant = themes.value(mode, *id);
                        let constant = constant.filter(|e| !super::state::is_none(e));
                        let constant = constant.and_then(mosaic_ir::style::Constant::new);
                        let val = constant.map(|c| Val::Const(Rc::new(c)));
                        push(themes.when(mode), *prop, val);
                    }
                }
                StyleValue::Slot(slot) => {
                    let known = own.known.get(&(*slot, *prop));
                    let val = |test| Val::Slot {
                        owner: owner.marker(),
                        slot: *slot,
                        test,
                        plain: known.is_some_and(|known| known.plain),
                    };
                    let tests = known
                        .map(|known| known.tests.as_slice())
                        .unwrap_or_default();
                    let value = |test| (test != Test::None).then(|| val(Some(test)));
                    let Some(usual) = usual(tests) else {
                        main.values.push((*prop, Some(val(None))));
                        continue;
                    };
                    main.values.push((*prop, value(usual)));
                    let is_plain = known.is_some_and(|known| known.plain);
                    for &test in tests.iter().filter(|test| **test != usual) {
                        // A number has no case that the program could look at. It is there or not.
                        let is_case = is_plain && matches!(test, Test::Tag(_) | Test::Shared);
                        let what = What::Slot(*slot, if is_case { Test::Some } else { test });
                        push(is_on(owner, what), *prop, value(test));
                    }
                }
            }
        }
        if !main.values.is_empty() {
            out.push(main);
        }
        out.extend(more);
    }

    fn when(&self, cond: &Cond, owner: ViewId, own: &Own, takes_drops: bool) -> When {
        let inner = |cond: &Cond| self.when(cond, owner, own, takes_drops);
        match cond {
            Cond::Interaction(Interaction::Hovered) => {
                let hovered = When::fact(Fact::State(Interaction::Hovered));
                let hovered = When::fact(Fact::CanHover).and(&hovered);
                if takes_drops {
                    hovered.or(When::fact(Fact::Attribute("[data-over]")))
                } else {
                    hovered
                }
            }
            Cond::Interaction(what) => When::fact(Fact::State(*what)),
            Cond::Dark => self.read.themes.dark(),
            Cond::ReducedMotion => When::fact(Fact::ReducedMotion),
            Cond::WindowWidth(range) => When::fact(Fact::Window(*range)),
            Cond::SelfWidth(range) => {
                let query = own.comp.and_then(|comp| Some((comp, (self.query)(comp)?)));
                match query {
                    // The browser compares the width inside of the padding.
                    Some((comp, frame)) => When::fact(Fact::Container(
                        comp.0,
                        Widths {
                            from: range.from - frame,
                            below: range.below - frame,
                        },
                    )),
                    None => is_on(owner, What::SelfWidth(*range)),
                }
            }
            Cond::Slot(slot) => match (own.widths.get(slot), own.some.get(slot)) {
                (Some(range), _) => is_on(owner, What::SelfWidth(*range)),
                (_, Some(value)) => is_on(owner, What::Slot(*value, Test::Some)),
                _ => is_on(owner, What::Slot(*slot, Test::True)),
            },
            Cond::Not(cond) => inner(cond).not(),
            Cond::All(all) => {
                let all = all.iter().map(inner);
                all.fold(When::always(), |a, b| a.and(&b))
            }
            Cond::Any(any) => any.iter().map(inner).fold(When::never(), When::or),
        }
    }
}

/// Which of the things that a value can be needs no class.
fn usual(tests: &[Test]) -> Option<Test> {
    let quiet = [
        Test::None,
        Test::False,
        Test::Zero,
        Test::One,
        Test::Tag(0),
        Test::Shared,
        Test::Case(0),
    ];
    let quiet = quiet.into_iter().find(|test| tests.contains(test));
    quiet.or_else(|| tests.first().copied())
}

fn is_on(owner: ViewId, what: What) -> When {
    When::fact(Fact::Switch(Switch {
        owner: owner.marker(),
        what,
    }))
}
