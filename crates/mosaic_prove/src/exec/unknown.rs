//! Values from outside, and values that are one of two.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;

use mosaic_ir::{Dim, Enum, Func, IntTy, Ty, TyId};
use mosaic_solver::{Formula, Rational, Term};

use super::expr::whole;
use super::{Issue, IssueKind, LARGEST_TRUTH, Machine};
use crate::math::{LONGEST_INPUT, LooseId, Range, is_false, is_larger_than, is_true};
use crate::text::Text;
use crate::value::{Case, Choice, Fragment, Function, Later, List, UnknownList, Value};

/// How often one of two values can be one of two values before they are joined at once.
const DEEPEST_CHOICE: u32 = 64;

/// How many values one can be, if they can't be joined.
const MOST_CHOICES: u32 = 4096;

/// How many strings one can be. Two of them are compared one by one.
const MOST_STRINGS: u32 = 256;

/// Looking through this many positions counts as a step.
const COMPARED_IN_A_STEP: u64 = 16;

/// Where values from outside come from.
#[derive(Clone, Debug)]
pub enum Origin {
    /// They can be anything that their type allows.
    Unknown,
    /// They are those of an example. What it doesn't mention is as small as possible.
    Example(Rc<Leaves>),
}

/// The values of an example by path: `person.name`, `people[3].age`.
pub type Leaves = HashMap<String, Leaf>;

/// The part of a value that has no parts itself.
#[derive(Clone, PartialEq, Debug)]
pub enum Leaf {
    /// `bool`
    Truth(bool),
    /// A number of any kind.
    Number(Rational),
    /// `string`
    Text(String),
    /// Which case an enum or optional is.
    Case(u32),
    /// How many items a list has.
    Count(i64),
}

/// What a run needs from an example.
#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    /// [`Leaf::Truth`]
    Truth,
    /// [`Leaf::Number`] within these limits.
    Number {
        /// Only whole ones.
        whole: bool,
        /// The limits.
        range: Range,
    },
    /// [`Leaf::Text`]
    Text,
    /// [`Leaf::Case`] below this number.
    Case(u32),
    /// [`Leaf::Count`]
    Count,
}

/// How deep values are compared.
const DEEPEST: u32 = 8;

/// The longest list of an example.
const LONGEST: i64 = 10_000;

impl Machine<'_> {
    /// A value that whoever runs the program decides.
    pub fn outside_value(&mut self, path: &str, ty: TyId) -> Value {
        self.later(path.into(), ty, Formula::TRUE, None, false)
    }

    /// The value of a property of the component that is looked at.
    pub(super) fn input(&mut self, path: &str, ty: TyId) -> Value {
        self.later(path.into(), ty, Formula::TRUE, None, true)
    }

    pub(super) fn fresh_loose(&mut self, what: &str, ty: TyId, why: LooseId) -> Value {
        if ty == mosaic_ir::TypeTable::VOID || *self.program.types.get(ty) == Ty::Never {
            return Value::Void;
        }
        self.later(what.into(), ty, Formula::TRUE, Some(why), false)
    }

    fn later(
        &mut self,
        path: Rc<str>,
        ty: TyId,
        exists: Formula,
        loose: Option<LooseId>,
        is_input: bool,
    ) -> Value {
        Value::Later(Rc::new(Later {
            ty,
            path,
            exists,
            loose,
            is_input,
            value: OnceCell::new(),
        }))
    }

    /// A value from outside whose shape somebody else has made.
    pub(super) fn known_later(
        &mut self,
        path: Rc<str>,
        ty: TyId,
        exists: Formula,
        value: Value,
    ) -> Value {
        let later = Rc::new(Later {
            ty,
            path,
            exists,
            loose: None,
            is_input: false,
            value: OnceCell::from(value),
        });
        self.seen.push(later.clone());
        Value::Later(later)
    }

    /// Another value of which nothing is known but its identity.
    pub fn opaque(&mut self) -> Value {
        self.opaques += 1;
        Value::Opaque(self.opaques)
    }

    /// The value in the example, if there is an example. `Some(None)` where it says nothing.
    pub(crate) fn leaf(
        &mut self,
        path: &str,
        loose: Option<LooseId>,
        ask: Ask,
    ) -> Option<Option<Leaf>> {
        match &self.origin {
            Origin::Example(leaves) if loose.is_none() => {
                self.asked.push((path.into(), ask));
                Some(leaves.get(path).cloned())
            }
            _ => None,
        }
    }

    /// The same for a part of a value that has no parts itself. A condition can say what it is, too.
    fn leaf_of(&mut self, later: &Later, path: &str, ask: Ask) -> Option<Option<Leaf>> {
        if later.is_input
            && let Some(leaf) = self.stated.get(path)
        {
            return Some(Some(leaf.clone()));
        }
        self.leaf(path, later.loose, ask)
    }

    /// The value with its shape.
    pub fn settle(&mut self, value: &Value) -> Value {
        match value {
            Value::Later(later) => {
                if let Some(known) = later.value.get() {
                    return known.clone();
                }
                let shape = self.shape(later);
                if later.value.set(shape.clone()).is_ok() && later.loose.is_none() {
                    self.seen.push(later.clone());
                }
                self.know_refined(later, &shape);
                shape
            }
            Value::Either(both) => {
                if let Some(known) = both.joined.get() {
                    return known.as_ref().unwrap_or(value).clone();
                }
                let (a, b) = (self.settle(&both.then), self.settle(&both.otherwise));
                let joined = self.join_settled(&both.when, a, b);
                both.joined.set(Some(joined.clone())).ok();
                joined
            }
            other => other.clone(),
        }
    }

    fn shape(&mut self, later: &Later) -> Value {
        let Later {
            ref path,
            ref exists,
            loose,
            is_input,
            ..
        } = *later;
        let program = self.program;
        let mut ty = later.ty;
        while let Ty::Refined(id) = program.types.get(ty) {
            ty = program.refined[*id].base;
        }
        let inner = |m: &mut Self, name: String, ty: TyId, exists: Formula| {
            m.later(name.into(), ty, exists, loose, is_input)
        };
        match program.types.get(ty) {
            Ty::Void | Ty::Never => Value::Void,
            Ty::Bool => match self.leaf_of(later, path, Ask::Truth) {
                Some(leaf) => Value::truth(leaf == Some(Leaf::Truth(true))),
                None => Value::Bool(match loose {
                    Some(why) => self.g.cx.loose_truth(why),
                    None => self.g.cx.boolean(path),
                }),
            },
            Ty::Char => {
                let term = self.number(later, true, Range::new(0, 0x10_ffff));
                // Halves of a pair in UTF-16 aren't characters.
                let half = term.ge(0xd800) & term.le(0xdfff);
                self.g.cx.fact(!half);
                Value::Num(term)
            }
            Ty::Color => Value::Num(self.number(later, true, Range::new(0, u32::MAX))),
            Ty::Int(int) => {
                let range = int_range(*int);
                Value::Num(self.number(later, true, range))
            }
            Ty::Dim(Dim::Bytes) => Value::Num(self.number(later, true, int_range(IntTy::I64))),
            Ty::Float | Ty::Float32 | Ty::Dim(_) => {
                let range = match loose {
                    Some(_) => Range::ANY,
                    None => {
                        let most = Rational::from(1i64 << 50) * Rational::from(1i64 << 50);
                        Range::new(-&most, most)
                    }
                };
                Value::Num(self.number(later, false, range))
            }
            Ty::Str => match self.leaf_of(later, path, Ask::Text) {
                Some(Some(Leaf::Text(text))) => Value::string(&text),
                Some(_) => Value::string(""),
                None if loose.is_some() => Value::Str(self.texts.unknown(&mut self.g.cx, path)),
                None => Value::Str(self.texts.outside(&mut self.g.cx, path)),
            },
            Ty::Optional(item) => {
                let some = match self.leaf_of(later, &optional_name(path), Ask::Case(2)) {
                    Some(leaf) => Formula::from(leaf == Some(Leaf::Case(1))),
                    None => match loose {
                        Some(why) => self.g.cx.loose_truth(why),
                        None => self.g.cx.boolean(&format!("{path} is there")),
                    },
                };
                let exists = exists.clone() & &some;
                let payload = inner(self, path.to_string(), *item, exists);
                Value::some_if(some, payload)
            }
            Ty::Enum(id, _) => {
                let cases = &program.enums[*id].cases;
                let conditions = match self.leaf_of(later, path, Ask::Case(cases.len() as u32)) {
                    Some(leaf) => {
                        let tag = match leaf {
                            Some(Leaf::Case(tag)) => tag,
                            _ => 0,
                        };
                        (0..cases.len() as u32)
                            .map(|i| Formula::from(i == tag))
                            .collect()
                    }
                    None => self.one_of(path, cases.len(), loose),
                };
                if loose.is_none() && self.is_share(&program.enums[*id], path) {
                    let share = cases.iter().zip(&conditions);
                    let share = share.filter(|(case, _)| case.name == "weight");
                    let share = Formula::or(share.map(|(_, when)| when.clone()));
                    self.g.cx.fact(exists.clone().implies(share));
                }
                let mut all = Vec::new();
                for (tag, (case, when)) in cases.iter().zip(conditions).enumerate() {
                    if is_false(&when) {
                        continue;
                    }
                    let exists = exists.clone() & &when;
                    let parts = case
                        .payload
                        .iter()
                        .enumerate()
                        .map(|(i, (name, ty))| {
                            let part = match name {
                                Some(name) => name.to_string(),
                                None => i.to_string(),
                            };
                            let name = format!("{path}.{}.{part}", case.name);
                            inner(self, name, *ty, exists.clone())
                        })
                        .collect();
                    all.push(Case {
                        when,
                        tag: tag as u32,
                        parts,
                    });
                }
                Value::Cases(Rc::new(all))
            }
            Ty::Struct(id, _) if loose.is_none() && self.is_locale(*id) => {
                self.any_locale(path, exists)
            }
            Ty::Struct(id, _) => {
                let fields = &program.structs[*id].fields;
                let parts = fields
                    .iter()
                    .map(|f| inner(self, format!("{path}.{}", f.name), f.ty, exists.clone()))
                    .collect();
                Value::parts(parts)
            }
            Ty::Tuple(items) => {
                let parts = items
                    .iter()
                    .enumerate()
                    .map(|(i, ty)| inner(self, format!("{path}.{i}"), *ty, exists.clone()))
                    .collect();
                Value::parts(parts)
            }
            Ty::List(item) | Ty::Set(item) => {
                if let Some(leaf) = self.leaf_of(later, path, Ask::Count) {
                    let count = match leaf {
                        Some(Leaf::Count(count)) => count.clamp(0, LONGEST),
                        _ => 0,
                    };
                    let items = (0..count)
                        .map(|i| inner(self, format!("{path}[{i}]"), *item, exists.clone()))
                        .collect();
                    return Value::list(items);
                }
                self.unknown_list(path, *item, exists.clone(), loose, None)
            }
            Ty::Map(..) if matches!(self.origin, Origin::Example(_)) && loose.is_none() => {
                Value::Map(Rc::default())
            }
            Ty::Func { .. } => {
                self.opaques += 1;
                Value::Func(Rc::new(Function::Unknown {
                    id: self.opaques,
                    path: path.clone(),
                    is_ours: loose.is_some(),
                }))
            }
            Ty::View => Value::View(Rc::new(Fragment::Unknown(path.clone()))),
            _ => self.opaque(),
        }
    }

    /// Whether this is an `Extent` that was passed to a component of which is known that such a one is a share.
    fn is_share(&self, of: &Enum, path: &str) -> bool {
        let rest = |passed: &Rc<str>| path.strip_prefix(&**passed);
        let is_part = |rest: &str| rest.is_empty() || rest.starts_with(['.', '[', ' ']);
        of.name == "Extent" && self.scene.passed.iter().filter_map(rest).any(is_part)
    }

    /// Conditions of which exactly one holds.
    pub(super) fn one_of(
        &mut self,
        path: &str,
        count: usize,
        loose: Option<LooseId>,
    ) -> Vec<Formula> {
        let mut all = vec![Formula::TRUE; count];
        let mut size = count.next_power_of_two();
        while size > 1 {
            size /= 2;
            let bit = match loose {
                Some(why) => self.g.cx.loose_truth(why),
                None => self.g.cx.boolean(path),
            };
            for (i, when) in all.iter_mut().enumerate() {
                // Where the other half is empty there is nothing to decide.
                let block = i / (size * 2) * (size * 2);
                if block + size >= count {
                    continue;
                }
                let first = i % (size * 2) < size;
                let side = if first { bit.clone() } else { !&bit };
                *when = when.clone() & side;
            }
        }
        all
    }

    fn number(&mut self, later: &Later, whole: bool, range: Range) -> Term {
        let (path, loose) = (&*later.path, later.loose);
        let ask = Ask::Number {
            whole,
            range: range.clone(),
        };
        if let Some(leaf) = self.leaf_of(later, path, ask) {
            return match leaf {
                Some(Leaf::Number(value)) => value.into(),
                _ => match (&range.lo, &range.hi) {
                    (Some(lo), _) if lo.is_positive() => lo.clone().into(),
                    (_, Some(hi)) if hi.is_negative() => hi.clone().into(),
                    _ => Term::zero(),
                },
            };
        }
        match (loose, whole) {
            (Some(why), true) => self.g.cx.loose_int(why, range),
            (Some(why), false) => self.g.cx.loose_real(why, range),
            (None, true) => self.g.cx.int(path, range),
            (None, false) => self.g.cx.real(path, range),
        }
    }

    /// What the type says about a value: it was checked when the value was made.
    fn know_refined(&mut self, later: &Later, value: &Value) {
        let mut ty = later.ty;
        while let Ty::Refined(id) = self.program.types.get(ty) {
            let refined = &self.program.refined[*id];
            ty = refined.base;
            let (holds, issues) = self.isolated(|m| {
                let holds = m.call(refined.condition, vec![value.clone()], None);
                m.truth(&holds)
            });
            let outside = issues
                .iter()
                .filter(|i| matches!(i.kind, IssueKind::Outside(_)))
                .map(|i| i.when.clone());
            let known = later.exists.clone() & !Formula::or(outside);
            self.g.cx.fact_when(&known, holds);
            for issue in issues {
                if matches!(issue.kind, IssueKind::Stop(_)) {
                    self.g.cx.fact_when(&known, !issue.when);
                }
            }
        }
    }

    /// A list with any items. `count` says how many if that is known.
    pub(crate) fn unknown_list(
        &mut self,
        path: &str,
        item: TyId,
        exists: Formula,
        loose: Option<LooseId>,
        count: Option<Term>,
    ) -> Value {
        let count = count.unwrap_or_else(|| match loose {
            Some(why) => self.g.cx.loose_int(why, Range::new(0, i32::MAX)),
            None => {
                let range = Range::new(0, LONGEST_INPUT);
                self.g.cx.int(&format!("{path}.count"), range)
            }
        });
        let list = Rc::new(UnknownList {
            count,
            item,
            path: path.into(),
            exists,
            loose,
            items: Default::default(),
            numbered: None,
            laws: Default::default(),
        });
        if loose.is_none() {
            self.lists.push(list.clone());
        }
        Value::List(List::Unknown(list))
    }

    /// A position as part of a path: `[3]`, or `[#5]` for one that isn't constant, which an example replaces by its value.
    pub(crate) fn position(&mut self, at: &Term) -> String {
        if let Some(at) = at.as_constant() {
            return format!("[{at}]");
        }
        self.steps += self.positions.len() as u64 / COMPARED_IN_A_STEP;
        let index = match self.positions.iter().position(|known| known == at) {
            Some(index) => index,
            None => {
                self.positions.push(at.clone());
                self.positions.len() - 1
            }
        };
        format!("[#{index}]")
    }

    /// An item of a list, for a position that is in it.
    pub fn item_of(&mut self, list: &UnknownList, at: &Term) -> Value {
        self.steps += list.items.borrow().len() as u64 / COMPARED_IN_A_STEP;
        if let Some((_, item)) = list.items.borrow().iter().find(|(i, _)| i == at) {
            return item.clone();
        }
        let item = if let Some(of) = &list.numbered {
            let item = self.item_of(of, at);
            Value::Parts(vec![Value::Num(at.clone()), item].into())
        } else {
            let path = format!("{}{}", list.path, self.position(at));
            let inside = at.ge(0) & at.lt(&list.count);
            let exists = list.exists.clone() & inside;
            self.later(path.into(), list.item, exists, list.loose, false)
        };
        list.items.borrow_mut().push((at.clone(), item.clone()));
        self.obey_laws(list, at, &item);
        item
    }

    /// What `List.enumerated` gives for a list with any number of items. Its loop would forget which items they are. No other member of a list can
    /// have this name.
    pub(super) fn enumerated(&mut self, func: &Func, args: &[Value]) -> Option<Value> {
        let name = func.name.as_str();
        let is_it = name == "List.enumerated" || name.starts_with("List.enumerated<");
        let (true, [list], Ty::List(item)) = (is_it, args, self.program.types.get(func.ret)) else {
            return None;
        };
        let Value::List(List::Unknown(of)) = self.settle(list) else {
            return None;
        };
        Some(Value::List(List::Unknown(Rc::new(UnknownList {
            count: of.count.clone(),
            item: *item,
            path: format!("{}.enumerated()", of.path).into(),
            exists: of.exists.clone(),
            loose: of.loose,
            items: Default::default(),
            numbered: Some(of),
            laws: Default::default(),
        }))))
    }

    /// How many items a list has.
    pub fn count(&mut self, list: &Value) -> Term {
        match self.settle(list) {
            Value::List(List::Known(items)) => (items.len() as i64).into(),
            Value::List(List::Unknown(list)) => list.count.clone(),
            Value::Map(entries) => (entries.len() as i64).into(),
            Value::Nodes(nodes) => self.count_nodes(&nodes),
            Value::Either(both) => {
                let (a, b) = (self.count(&both.then), self.count(&both.otherwise));
                self.g.cx.ite(&both.when, a, b)
            }
            _ => {
                let why = self.g.cx.note("the size of a map");
                self.g.cx.loose_int(why, Range::new(0, i32::MAX))
            }
        }
    }

    /// A condition.
    pub fn truth(&mut self, value: &Value) -> Formula {
        match self.settle(value) {
            Value::Bool(formula) => formula,
            // The value of code that isn't reached.
            Value::Void => Formula::FALSE,
            _ => {
                let why = self.g.cx.note("a value of an unknown type");
                self.g.cx.loose_truth(why)
            }
        }
    }

    /// A number.
    pub fn num(&mut self, value: &Value) -> Term {
        match self.settle(value) {
            Value::Num(term) => term,
            Value::Void => Term::zero(),
            _ => {
                let why = self.g.cx.note("a value of an unknown type");
                self.g.cx.loose_real(why, Range::ANY)
            }
        }
    }

    /// A string.
    pub fn text(&mut self, value: &Value) -> Text {
        match self.settle(value) {
            Value::Str(text) => text,
            Value::Void => Text::constant(""),
            _ => self
                .texts
                .unknown(&mut self.g.cx, "a value of an unknown type"),
        }
    }

    /// The cases of an enum or optional.
    pub fn cases(&mut self, value: &Value) -> Rc<Vec<Case>> {
        match self.settle(value) {
            Value::Cases(cases) => cases,
            _ => Rc::default(),
        }
    }

    /// When an enum or optional is some case, and its payload then.
    pub fn case_of(&mut self, value: &Value, tag: u32) -> (Formula, Vec<Value>) {
        let settled = self.settle(value);
        let Value::Cases(cases) = settled else {
            if matches!(settled, Value::Void) {
                return (Formula::FALSE, Vec::new());
            }
            let why = self.g.cx.note("a value of an unknown type");
            return (self.g.cx.loose_truth(why), Vec::new());
        };
        match cases.iter().find(|case| case.tag == tag) {
            Some(case) => (case.when.clone(), case.parts.clone()),
            None => (Formula::FALSE, Vec::new()),
        }
    }

    /// A field of a struct or tuple.
    pub fn part(&mut self, value: &Value, index: usize, ty: TyId) -> Value {
        match self.settle(value) {
            Value::Parts(parts) if index < parts.len() => parts[index].clone(),
            Value::Void => Value::Void,
            _ => self.any("a value of an unknown type", ty),
        }
    }

    /// The first value if the condition holds, otherwise the second.
    pub fn join(&mut self, when: &Formula, a: Value, b: Value) -> Value {
        match (&a, &b) {
            _ if is_true(when) => a,
            _ if is_false(when) => b,
            // What code gives that isn't reached.
            (Value::Void, _) => b,
            (_, Value::Void) => a,
            _ if a.is_same(&b) => a,
            (Value::Later(_) | Value::Either(_), _) | (_, Value::Later(_) | Value::Either(_)) => {
                if a.depth().max(b.depth()) >= DEEPEST_CHOICE {
                    let (a, b) = (self.settle(&a), self.settle(&b));
                    return self.join_settled(when, a, b);
                }
                Value::Either(Rc::new(Choice::new(when.clone(), a, b, true)))
            }
            _ => self.join_settled(when, a, b),
        }
    }

    fn join_settled(&mut self, when: &Formula, a: Value, b: Value) -> Value {
        match (a, b) {
            (Value::Void, b) => b,
            (a, Value::Void) => a,
            (Value::Bool(a), Value::Bool(b)) => {
                Value::Bool(self.short(Formula::ite(when.clone(), a, b)))
            }
            (Value::Num(a), Value::Num(b)) => Value::Num(self.g.cx.ite(when, a, b)),
            (Value::Str(a), Value::Str(b)) => {
                let text = Text::either(when, a, b);
                Value::Str(self.one_of_few(text))
            }
            (Value::Parts(a), Value::Parts(b)) if a.len() == b.len() => {
                let parts = self.join_all(when, &a, &b);
                Value::parts(parts)
            }
            (Value::List(List::Known(a)), Value::List(List::Known(b))) if a.len() == b.len() => {
                let items = self.join_all(when, &a, &b);
                Value::list(items)
            }
            (Value::Cases(a), Value::Cases(b)) => {
                let mut all = Vec::new();
                for case in a.iter() {
                    let holds = when.clone() & &case.when;
                    let other = b.iter().find(|other| other.tag == case.tag);
                    let (holds, parts) = match other {
                        Some(other) => {
                            let parts = self.join_all(when, &case.parts, &other.parts);
                            (holds | (!when & &other.when), parts)
                        }
                        None => (holds, case.parts.clone()),
                    };
                    all.push(Case {
                        when: self.short(holds),
                        tag: case.tag,
                        parts,
                    });
                }
                for case in b.iter() {
                    if a.iter().all(|other| other.tag != case.tag) {
                        all.push(Case {
                            when: self.short(!when & &case.when),
                            ..case.clone()
                        });
                    }
                }
                all.retain(|case| !is_false(&case.when));
                Value::Cases(Rc::new(all))
            }
            (a, b) if a.is_same(&b) => a,
            (a, b) => {
                if let Some(list) = self.by_length(when, &a, &b) {
                    return list;
                }
                if a.depth().max(b.depth()) < DEEPEST_CHOICE
                    && a.leaves().saturating_add(b.leaves()) <= MOST_CHOICES
                {
                    return Value::Either(Rc::new(Choice::new(when.clone(), a, b, false)));
                }
                self.issues.push(Issue {
                    // Not only where the code is now, since the value may be used elsewhere.
                    when: Formula::TRUE,
                    span: self.g.cx.at,
                    kind: IssueKind::Outside("one of many values".into()),
                });
                self.opaque()
            }
        }
    }

    /// The same string, or any if it is one of too many.
    pub(crate) fn one_of_few(&mut self, text: Text) -> Text {
        if text.depth() <= DEEPEST_CHOICE && text.leaves() <= MOST_STRINGS {
            return text;
        }
        let any = self.any("one of many strings", mosaic_ir::TypeTable::STR);
        self.text(&any)
    }

    /// Gives a large formula a name. Otherwise formulas would grow with every step that joins values.
    pub(super) fn short(&mut self, holds: Formula) -> Formula {
        if is_larger_than(&holds, LARGEST_TRUTH) {
            return self.g.cx.name(&holds);
        }
        holds
    }

    pub(super) fn join_all(&mut self, when: &Formula, a: &[Value], b: &[Value]) -> Vec<Value> {
        a.iter()
            .zip(b)
            .map(|(a, b)| self.join(when, a.clone(), b.clone()))
            .collect()
    }

    /// `==`
    pub fn equal(&mut self, a: &Value, b: &Value) -> Formula {
        self.equal_to(a, b, DEEPEST)
    }

    /// `==` for values of a type. For sets, the order of the items doesn't matter.
    pub(super) fn equal_as(&mut self, ty: TyId, a: &Value, b: &Value) -> Formula {
        if !self.has_set(ty, &mut Vec::new()) {
            return self.equal(a, b);
        }
        let (a, b) = (self.settle(a), self.settle(b));
        if a.is_same(&b) {
            return Formula::TRUE;
        }
        match (&a, &b) {
            (Value::Either(both), other) | (other, Value::Either(both)) => {
                let then = self.equal_as(ty, &both.then, other);
                let otherwise = self.equal_as(ty, &both.otherwise, other);
                Formula::ite(both.when.clone(), then, otherwise)
            }
            (Value::List(x), Value::List(y)) if matches!(self.base(ty), Ty::Set(_)) => {
                if let (List::Known(x), List::Known(y)) = (x, y) {
                    if x.len() != y.len() {
                        return Formula::FALSE;
                    }
                    // Items of a set differ, so with equal numbers of them one direction is enough.
                    let mut all = Vec::with_capacity(x.len());
                    for item in x.iter() {
                        let any: Vec<_> = y.iter().map(|other| self.equal(item, other)).collect();
                        all.push(Formula::or(any));
                    }
                    return Formula::and(all);
                }
                let (x, y) = (self.count(&a), self.count(&b));
                self.g.cx.eq(&x, &y) & self.unsure()
            }
            _ => {
                let in_order = self.equal(&a, &b);
                if is_true(&in_order) {
                    return in_order;
                }
                self.unsure()
            }
        }
    }

    /// Whether a value of the type can have a set in it.
    fn has_set(&self, ty: TyId, around: &mut Vec<TyId>) -> bool {
        if around.contains(&ty) {
            return false;
        }
        around.push(ty);
        let program = self.program;
        let mut any = |ty: TyId| self.has_set(ty, around);
        match self.base(ty) {
            Ty::Set(_) => true,
            Ty::Optional(of) | Ty::List(of) => any(*of),
            Ty::Tuple(parts) => parts.iter().any(|part| any(*part)),
            Ty::Struct(id, _) => program.structs[*id].fields.iter().any(|f| any(f.ty)),
            Ty::Enum(id, _) => {
                let cases = program.enums[*id].cases.iter();
                let mut parts = cases.flat_map(|case| &case.payload);
                parts.any(|(_, ty)| any(*ty))
            }
            _ => false,
        }
    }

    pub(super) fn unsure(&mut self) -> Formula {
        let why = self.g.cx.note("whether two values are equal");
        self.g.cx.loose_truth(why)
    }

    fn equal_to(&mut self, a: &Value, b: &Value, depth: u32) -> Formula {
        if a.is_same(b) && !matches!(a, Value::Map(_)) {
            return Formula::TRUE;
        }
        if depth == 0 {
            return self.unsure();
        }
        let (x, y) = (self.settle(a), self.settle(b));
        match (&x, &y) {
            (Value::Void, _) | (_, Value::Void) => Formula::TRUE,
            (Value::Bool(a), Value::Bool(b)) => a.clone().iff(b.clone()),
            (Value::Num(a), Value::Num(b)) => match self.order(a, b) {
                Some((_, is_equal)) => is_equal,
                None => self.g.cx.eq(a, b),
            },
            (Value::Node(_), Value::Node(_)) => Formula::FALSE,
            (Value::Time(a), Value::Time(b)) => {
                let more = self.more_facts.clone();
                let same = more.and_then(|more| more.is_same_time(self, *a, *b));
                same.unwrap_or_else(|| self.unsure())
            }
            (Value::Str(a), Value::Str(b)) => self.texts.equal(&mut self.g.cx, a, b),
            (Value::Parts(a), Value::Parts(b)) => self.all_equal(a, b, depth),
            (Value::Cases(a), Value::Cases(b)) => {
                let mut any = Vec::new();
                for case in a.iter() {
                    let Some(other) = b.iter().find(|other| other.tag == case.tag) else {
                        continue;
                    };
                    let both = case.when.clone() & &other.when;
                    if !is_false(&both) {
                        any.push(both & self.all_equal(&case.parts, &other.parts, depth));
                    }
                }
                Formula::or(any)
            }
            (Value::List(a), Value::List(b)) => self.lists_equal(a, b, depth),
            (Value::Either(both), _) => {
                let then = self.equal_to(&both.then, &y, depth - 1);
                let otherwise = self.equal_to(&both.otherwise, &y, depth - 1);
                Formula::ite(both.when.clone(), then, otherwise)
            }
            (_, Value::Either(both)) => {
                let then = self.equal_to(&x, &both.then, depth - 1);
                let otherwise = self.equal_to(&x, &both.otherwise, depth - 1);
                Formula::ite(both.when.clone(), then, otherwise)
            }
            _ => self.unsure(),
        }
    }

    fn all_equal(&mut self, a: &[Value], b: &[Value], depth: u32) -> Formula {
        if a.len() != b.len() {
            return Formula::FALSE;
        }
        let mut all = Vec::new();
        for (a, b) in a.iter().zip(b) {
            let equal = self.equal_to(a, b, depth - 1);
            if is_false(&equal) {
                return equal;
            }
            all.push(equal);
        }
        Formula::and(all)
    }

    fn lists_equal(&mut self, a: &List, b: &List, depth: u32) -> Formula {
        match (a, b) {
            (List::Known(a), List::Known(b)) => self.all_equal(a, b, depth),
            (List::Unknown(a), List::Unknown(b)) => {
                let same_count = self.g.cx.eq(&a.count, &b.count);
                same_count & self.unsure()
            }
            (List::Known(items), List::Unknown(list))
            | (List::Unknown(list), List::Known(items)) => {
                let same_count = self.g.cx.eq(&list.count, &(items.len() as i64).into());
                if is_false(&same_count) {
                    return same_count;
                }
                let mut all = vec![same_count];
                for (i, item) in items.iter().enumerate() {
                    let other = self.item_of(list, &(i as i64).into());
                    all.push(self.equal_to(item, &other, depth - 1));
                }
                Formula::and(all)
            }
        }
    }
}

/// What the choice between `none` and `some` is called. The value inside has the name of the optional itself.
pub(crate) fn optional_name(path: &str) -> String {
    format!("{path}?")
}

/// The values of an integer type.
pub(super) fn int_range(ty: IntTy) -> Range {
    let (least, greatest) = ty.range();
    Range::new(whole(least), whole(greatest))
}
