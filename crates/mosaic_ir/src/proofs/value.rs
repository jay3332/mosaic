//! What is known about values.

use std::rc::Rc;

use mosaic_base::Idx;

use super::facts::{Bounds, Edge, Edges, Lin, State, ZERO};
use super::widen::{jump_down, jump_up};
use crate::{Dim, EnumId, IntTy, Program, RefinedId, StructId, Ty, TyId, types_util::underlying};

/// Most items of a list, map or set, and characters of a string.
pub(super) const MOST_ITEMS: i128 = i32::MAX as i128;

/// Most parts of a value that is put into another one, counting shared ones each time. The largest that made a difference for the code of an example
/// had between 60 and 70.
const MOST_PARTS: usize = 200;

/// A value at hand: a variable's, or what an expression gave.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Val {
    /// Nothing is known but its type. Of a cell: it has to be read again.
    Any,
    /// An integer.
    Num(Lin),
    Truth(bool),
    /// A list, set, map or string.
    Items {
        count: Lin,
        item: Rc<Loose>,
    },
    /// Struct fields or tuple parts.
    Parts(Rc<[Val]>),
    /// An optional (0 is `none`) or an enum: what is in it for every case that it can be.
    Cases(Cases),
}

/// For every case that is possible, its parts.
pub(super) type Cases = Rc<[Option<Rc<[Loose]>>]>;

/// What is known about something that isn't one value at hand: every item of a list, or what is in an optional if there is
/// something. Numbers in it have no symbols of their own, since there may be none or many.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Loose {
    /// There is no such value.
    Never,
    Any,
    Num(Rc<Bounds>),
    Truth(bool),
    Items {
        count: Rc<Bounds>,
        item: Rc<Self>,
    },
    Parts(Rc<[Self]>),
    Cases(Cases),
}

/// What kind of value a type has, as far as this analysis cares.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Shape {
    /// Nothing to know.
    Plain,
    Bool,
    /// Integers from the first to the second.
    Int(i128, i128),
    /// A list, set, map or string, with the type of the items that are followed.
    Items(Option<TyId>),
    Struct(StructId),
    Tuple,
    Enum(EnumId),
    Optional(TyId),
    /// With the shape of its base.
    Refined(RefinedId, TyId),
}

/// The shape of every type.
pub(super) fn shapes(program: &Program) -> Vec<Shape> {
    let shape = |(_, ty): (TyId, &Ty)| match ty {
        Ty::Bool => Shape::Bool,
        Ty::Int(ty) => Shape::Int(ty.range().0, ty.range().1),
        Ty::Dim(Dim::Bytes) => Shape::Int(IntTy::I64.range().0, IntTy::I64.range().1),
        Ty::List(item) | Ty::Set(item) => Shape::Items(Some(*item)),
        Ty::Map(..) | Ty::Str => Shape::Items(None),
        Ty::Struct(id, _) => Shape::Struct(*id),
        Ty::Tuple(_) => Shape::Tuple,
        Ty::Enum(id, _) => Shape::Enum(*id),
        Ty::Optional(inner) => Shape::Optional(*inner),
        Ty::Refined(id) => Shape::Refined(*id, underlying(program, program.refined[*id].base)),
        _ => Shape::Plain,
    };
    program.types.iter().map(shape).collect()
}

impl Loose {
    /// Without what it says about symbols, and not deeper than needed. For what is remembered outside of a body.
    pub fn closed(&self, depth: u32) -> Self {
        if depth == 0 && !matches!(self, Self::Never | Self::Num(_) | Self::Truth(_)) {
            return Self::Any;
        }
        match self {
            Self::Never | Self::Any | Self::Truth(_) => self.clone(),
            Self::Num(b) if b.is_closed() => self.clone(),
            Self::Num(b) => Self::Num(Rc::new(b.closed())),
            Self::Items { count, item } => Self::Items {
                count: Rc::new(count.closed()),
                item: Rc::new(item.closed(depth - 1)),
            },
            Self::Parts(parts) => Self::Parts(parts.iter().map(|p| p.closed(depth - 1)).collect()),
            Self::Cases(cases) => {
                let parts =
                    |parts: &Rc<[Self]>| parts.iter().map(|p| p.closed(depth - 1)).collect();
                Self::Cases(cases.iter().map(|c| c.as_ref().map(parts)).collect())
            }
        }
    }

    /// What holds for both, from the same state.
    pub fn or(&self, other: &Self) -> Self {
        let shared = |a: &Edges, b: &Edges| {
            let mut out = Edges::NONE;
            for e in a.as_slice() {
                if let Some(by) = b.get(e.to) {
                    out.add(Edge {
                        to: e.to,
                        by: by.max(e.by),
                    });
                }
            }
            out
        };
        let number = |a: &Rc<Bounds>, b: &Rc<Bounds>| {
            Rc::new(Bounds {
                lo: a.lo.min(b.lo),
                hi: a.hi.max(b.hi),
                not: Bounds::not_either(a, b),
                above: shared(&a.above, &b.above),
                below: shared(&a.below, &b.below),
            })
        };
        let parts = |a: &Rc<[Self]>, b: &Rc<[Self]>| -> Rc<[Self]> {
            a.iter().zip(&**b).map(|(a, b)| a.or(b)).collect()
        };
        match (self, other) {
            (Self::Never, x) | (x, Self::Never) => x.clone(),
            (a, b) if a == b => a.clone(),
            (Self::Num(a), Self::Num(b)) => Self::Num(number(a, b)),
            (
                Self::Items { count, item },
                Self::Items {
                    count: other,
                    item: one,
                },
            ) => Self::Items {
                count: number(count, other),
                item: Rc::new(item.or(one)),
            },
            (Self::Parts(a), Self::Parts(b)) if a.len() == b.len() => Self::Parts(parts(a, b)),
            (Self::Cases(a), Self::Cases(b)) if a.len() == b.len() => {
                let pairs = a.iter().zip(&**b);
                Self::Cases(
                    pairs
                        .map(|(a, b)| match (a, b) {
                            (Some(a), Some(b)) => Some(parts(a, b)),
                            (one, None) | (None, one) => one.clone(),
                        })
                        .collect(),
                )
            }
            _ => Self::Any,
        }
    }

    /// The same, but where it is more than `old`, it goes on to the next number from which there may be no more.
    pub fn beyond(&self, old: &Self) -> Self {
        let number = |new: &Rc<Bounds>, old: &Rc<Bounds>| {
            let mut out = **new;
            if new.lo < old.lo {
                out.lo = jump_down(new.lo, 1);
            }
            if new.hi > old.hi {
                out.hi = jump_up(new.hi, 1);
            }
            Rc::new(out)
        };
        let parts = |new: &Rc<[Self]>, old: &Rc<[Self]>| -> Rc<[Self]> {
            new.iter()
                .zip(&**old)
                .map(|(new, old)| new.beyond(old))
                .collect()
        };
        match (self, old) {
            (Self::Num(new), Self::Num(old)) => Self::Num(number(new, old)),
            (
                Self::Items { count, item },
                Self::Items {
                    count: before,
                    item: old,
                },
            ) => Self::Items {
                count: number(count, before),
                item: Rc::new(item.beyond(old)),
            },
            (Self::Parts(new), Self::Parts(old)) => Self::Parts(parts(new, old)),
            (Self::Cases(new), Self::Cases(old)) => {
                let cases = new.iter().zip(&**old).map(|(new, old)| match (new, old) {
                    (Some(new), Some(old)) => Some(parts(new, old)),
                    _ => new.clone(),
                });
                Self::Cases(cases.collect())
            }
            _ => self.clone(),
        }
    }

    /// Whether there are more parts in it than this, counting those that are shared each time.
    fn has_more_than(&self, most: usize) -> bool {
        fn count(value: &Loose, left: &mut usize) -> bool {
            let Some(rest) = left.checked_sub(1) else {
                return false;
            };
            *left = rest;
            match value {
                Loose::Never | Loose::Any | Loose::Num(_) | Loose::Truth(_) => true,
                Loose::Items { item, .. } => count(item, left),
                Loose::Parts(parts) => parts.iter().all(|part| count(part, left)),
                Loose::Cases(cases) => {
                    let mut parts = cases.iter().flatten().flat_map(|parts| parts.iter());
                    parts.all(|part| count(part, left))
                }
            }
        }
        !count(self, &mut { most })
    }

    /// Calls `f` for the bounds of every number in it.
    pub fn each_bounds(&self, f: &mut impl FnMut(&Bounds)) {
        match self {
            Self::Never | Self::Any | Self::Truth(_) => {}
            Self::Num(b) => f(b),
            Self::Items { count, item } => {
                f(count);
                item.each_bounds(f);
            }
            Self::Parts(parts) => parts.iter().for_each(|p| p.each_bounds(f)),
            Self::Cases(cases) => {
                for parts in cases.iter().flatten() {
                    parts.iter().for_each(|p| p.each_bounds(f));
                }
            }
        }
    }
}

impl State {
    /// What is known about a number, by naming what it is equal to.
    pub fn describe(&self, x: Lin) -> Rc<Bounds> {
        let mut bounds = Bounds {
            not: self.is_not(x),
            ..Bounds::within(self.lo(x), self.hi(x))
        };
        if x.sym != ZERO {
            bounds.above.add(Edge {
                to: x.sym,
                by: x.plus,
            });
            if let Some(by) = x.plus.checked_neg() {
                bounds.below.add(Edge { to: x.sym, by });
            }
        }
        Rc::new(bounds)
    }

    /// The same about a value, for putting it into something. Nothing is known about one with more than [`MOST_PARTS`].
    ///
    /// A value with others of its type in it, such as a block with a list of blocks, gets one level deeper in each round of a loop that puts what
    /// it has into the next one. If several cases have such parts, each round would have several times as much to compare as the one before.
    pub fn loosen(&self, value: &Val) -> Loose {
        let loose = self.loosen_all(value);
        if loose.has_more_than(MOST_PARTS) {
            return Loose::Any;
        }
        loose
    }

    fn loosen_all(&self, value: &Val) -> Loose {
        match value {
            Val::Any => Loose::Any,
            Val::Num(x) => Loose::Num(self.describe(*x)),
            Val::Truth(b) => Loose::Truth(*b),
            Val::Items { count, item } => Loose::Items {
                count: self.describe(*count),
                item: item.clone(),
            },
            Val::Parts(parts) => {
                Loose::Parts(parts.iter().map(|p| self.loosen_all(p)).collect())
            }
            Val::Cases(cases) => Loose::Cases(cases.clone()),
        }
    }

    /// Whether a value is one of those that `Loose` stands for at least by its bounds, and the same for all inside. Without
    /// symbols.
    pub fn is_within(value: &Loose, limit: &Loose) -> bool {
        let inside = |a: &Bounds, b: &Bounds| {
            b.lo <= a.lo && a.hi <= b.hi && b.not.is_none_or(|not| a.excludes(not))
        };
        match (value, limit) {
            (Loose::Never, _) | (_, Loose::Any) => true,
            (Loose::Num(a), Loose::Num(b)) => inside(a, b),
            (Loose::Truth(a), Loose::Truth(b)) => a == b,
            (
                Loose::Items { count, item },
                Loose::Items {
                    count: most,
                    item: any,
                },
            ) => inside(count, most) && Self::is_within(item, any),
            (Loose::Parts(a), Loose::Parts(b)) => {
                a.len() == b.len() && a.iter().zip(&**b).all(|(a, b)| Self::is_within(a, b))
            }
            (Loose::Cases(a), Loose::Cases(b)) => {
                a.len() == b.len()
                    && a.iter().zip(&**b).all(|(a, b)| match (a, b) {
                        (None, _) => true,
                        (Some(_), None) => false,
                        (Some(a), Some(b)) => {
                            a.iter().zip(&**b).all(|(a, b)| Self::is_within(a, b))
                        }
                    })
            }
            _ => false,
        }
    }
}

/// Types by shape, and what is known about those with conditions.
pub(super) struct Types<'p> {
    pub program: &'p Program,
    pub shapes: Vec<Shape>,
    /// What refinement types say about their values.
    pub refined: Vec<Loose>,
    /// Types with a function in them that can do something, by which calls can come back to where it was made.
    acting: Vec<bool>,
}

impl<'p> Types<'p> {
    pub fn new(program: &'p Program) -> Self {
        Self {
            program,
            shapes: shapes(program),
            refined: vec![Loose::Any; program.refined.len()],
            acting: acting(program),
        }
    }

    /// Whether a value of this type can hold a function that has effects.
    pub fn acts(&self, ty: TyId) -> bool {
        self.acting[ty.index()]
    }

    /// Whether anything can be known about what is stored somewhere with this type. Fields of structs are places of their own.
    pub fn is_followed(&self, ty: TyId) -> bool {
        let is_text = |ty: TyId| matches!(self.program.types.get(ty), Ty::Str | Ty::Map(..));
        !matches!(self.shape(ty), Shape::Plain | Shape::Struct(_))
            && !is_text(underlying(self.program, ty))
    }

    /// The shape, of its base when it is a refinement type.
    pub fn shape(&self, ty: TyId) -> Shape {
        match self.shapes[ty.index()] {
            Shape::Refined(_, base) => self.shapes[base.index()],
            shape => shape,
        }
    }

    /// The least and greatest value, of an integer type.
    pub fn int(&self, ty: TyId) -> Option<(i128, i128)> {
        match self.shape(ty) {
            Shape::Int(lo, hi) => Some((lo, hi)),
            _ => None,
        }
    }

    /// Makes a value at hand from what is known about it. Integers and counts get their symbols.
    pub fn firm(&self, state: &mut State, value: &Loose, ty: TyId) -> Val {
        if let Shape::Refined(id, base) = self.shapes[ty.index()] {
            let known = &self.refined[id.index()];
            let value = self.firm(state, value, base);
            return self.limited(state, value, known, base);
        }
        let shape = self.shapes[ty.index()];
        match (value, shape) {
            (Loose::Num(b), Shape::Int(lo, hi)) => {
                let x = state.number(b);
                if b.lo < lo || b.hi > hi {
                    state.assume_within(x, lo, hi);
                }
                Val::Num(x)
            }
            (_, Shape::Int(lo, hi)) => Val::Num(state.fresh(lo, hi)),
            (Loose::Items { count, item }, Shape::Items(_)) => Val::Items {
                count: state.number(count),
                item: item.clone(),
            },
            (_, Shape::Items(_)) => Val::Items {
                count: state.fresh(0, MOST_ITEMS),
                item: Rc::new(Loose::Any),
            },
            (Loose::Truth(b), Shape::Bool) => Val::Truth(*b),
            (Loose::Cases(cases), Shape::Optional(_) | Shape::Enum(_)) => Val::Cases(cases.clone()),
            (Loose::Parts(parts), Shape::Struct(_) | Shape::Tuple) => {
                let ids: Vec<TyId> = self.part_types(ty);
                let parts = parts.iter().zip(ids);
                Val::Parts(
                    parts
                        .map(|(part, ty)| match part {
                            // Read when it is needed, since fields can be known by themselves.
                            Loose::Any | Loose::Never => Val::Any,
                            part => self.firm(state, part, ty),
                        })
                        .collect(),
                )
            }
            _ => Val::Any,
        }
    }

    /// Adds what a refinement type says.
    fn limited(&self, state: &mut State, value: Val, known: &Loose, _base: TyId) -> Val {
        match (&value, known) {
            (Val::Num(x), Loose::Num(b)) => {
                state.assume_within(*x, b.lo, b.hi);
                state.assume_not(*x, b.not);
            }
            (Val::Items { count, .. }, Loose::Items { count: b, .. }) => {
                state.assume_within(*count, b.lo, b.hi);
            }
            _ => {}
        }
        value
    }

    /// The types of the fields of a struct or the parts of a tuple.
    pub fn part_types(&self, ty: TyId) -> Vec<TyId> {
        match self.program.types.get(underlying(self.program, ty)) {
            Ty::Tuple(parts) => parts.clone(),
            Ty::Struct(id, _) => self.program.structs[*id]
                .fields
                .iter()
                .map(|f| f.ty)
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The type of one part.
    pub fn part_type(&self, ty: TyId, index: u32) -> Option<TyId> {
        match self.program.types.get(underlying(self.program, ty)) {
            Ty::Tuple(parts) => parts.get(index as usize).copied(),
            Ty::Struct(id, _) => {
                let fields = &self.program.structs[*id].fields;
                fields.get(index as usize).map(|f| f.ty)
            }
            _ => None,
        }
    }

    /// The types of what is in a case of an optional or enum.
    pub fn payload_types(&self, ty: TyId, case: usize) -> Vec<TyId> {
        match self.shape(ty) {
            Shape::Optional(inner) if case == 1 => vec![inner],
            Shape::Enum(id) => {
                let cases = &self.program.enums[id].cases;
                cases
                    .get(case)
                    .map_or_else(Vec::new, |c| c.payload.iter().map(|(_, ty)| *ty).collect())
            }
            _ => Vec::new(),
        }
    }

    /// How many cases an optional or enum has.
    pub fn case_count(&self, ty: TyId) -> usize {
        match self.shape(ty) {
            Shape::Optional(_) => 2,
            Shape::Enum(id) => self.program.enums[id].cases.len(),
            _ => 0,
        }
    }

    /// The value with every case that is possible, spelled out.
    pub fn cases(&self, value: &Val, ty: TyId) -> Cases {
        if let Val::Cases(cases) = value {
            return cases.clone();
        }
        let all = |case| Some(vec![Loose::Any; self.payload_types(ty, case).len()].into());
        (0..self.case_count(ty)).map(all).collect()
    }
}

/// The types that can hold a function that has effects.
fn acting(program: &Program) -> Vec<bool> {
    let mut acts = vec![false; program.types.len()];
    let mut is_done = false;
    while !is_done {
        is_done = true;
        for (id, ty) in program.types.iter() {
            let is_acting = |ty: &TyId| acts[ty.index()];
            let now = match ty {
                Ty::Func { is_async, ret, .. } => {
                    *is_async || matches!(program.types.get(*ret), Ty::Void | Ty::Never)
                }
                Ty::Optional(t) | Ty::List(t) | Ty::Set(t) | Ty::Task(t) => is_acting(t),
                Ty::Map(k, t) => is_acting(k) || is_acting(t),
                Ty::Tuple(ts) => ts.iter().any(is_acting),
                Ty::Struct(id, _) => {
                    let fields = &program.structs[*id].fields;
                    fields.iter().any(|f| is_acting(&f.ty))
                }
                Ty::Enum(id, _) => {
                    let cases = &program.enums[*id].cases;
                    cases
                        .iter()
                        .flat_map(|c| &c.payload)
                        .any(|(_, ty)| is_acting(ty))
                }
                Ty::Refined(id) => is_acting(&program.refined[*id].base),
                Ty::Opaque(_) | Ty::Service(..) | Ty::Param(..) | Ty::SelfTy => true,
                _ => false,
            };
            if now && !acts[id.index()] {
                acts[id.index()] = true;
                is_done = false;
            }
        }
    }
    acts
}
