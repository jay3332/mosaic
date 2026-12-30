//! Where the parts of each type are in memory: as in the structs that `mosaic_c` writes, on targets with 64 bits.

use std::cell::RefCell;
use std::collections::HashMap;

use mosaic_base::{IndexVec, Symbol};
use mosaic_c::Cx;
use mosaic_c::types::layout::Repr;
use mosaic_ir::{EnumId, Ty as IrTy, TyId};

use crate::form::{Layout, LayoutId, Num, Pass, Ty};

/// A part of a value.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Part {
    /// What it is.
    pub ty: TyId,
    /// Bytes from the start of the value.
    pub at: u32,
    /// It is in a block of its own, and here is the address.
    pub boxed: bool,
}

/// The parts of a value that is no number.
pub enum Parts {
    /// All of them are there.
    All(Vec<Part>),
    /// This one, if the `bool` at this offset is true.
    If(Part, u32),
    /// Those of the case whose number is at the start.
    Cases(Num, Vec<Vec<Part>>),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Key {
    Num(Num),
    Large(TyId),
    /// `mos_part`
    Text,
}

/// The layouts that were asked for.
pub struct Types<'p> {
    pub(crate) cx: &'p Cx<'p>,
    /// What `of` was asked for.
    pub layouts: IndexVec<LayoutId, Layout>,
    ids: HashMap<Key, LayoutId>,
    sizes: RefCell<HashMap<TyId, (u32, u32)>>,
    counted: RefCell<HashMap<TyId, bool>>,
}

/// The next offset that can be divided by `align`.
pub(crate) const fn up(at: u32, align: u32) -> u32 {
    at.div_ceil(align) * align
}

/// Puts parts behind each other.
struct Row {
    at: u32,
    align: u32,
}
impl Row {
    fn add(&mut self, (size, align): (u32, u32)) -> u32 {
        let at = up(self.at, align);
        self.at = at + size;
        self.align = self.align.max(align);
        at
    }
}

impl<'p> Types<'p> {
    /// Knows the types of a program.
    pub fn new(cx: &'p Cx<'p>) -> Self {
        Self {
            cx,
            layouts: IndexVec::new(),
            ids: HashMap::new(),
            sizes: RefCell::default(),
            counted: RefCell::default(),
        }
    }

    /// What a value is in C, and here.
    pub fn repr(&self, ty: TyId) -> &'p Repr {
        &self.cx.layouts.get(ty).repr
    }

    /// Whether a value has an owner. In C, a list `T[4]` can lie in a struct and has none then. Here it is a list like all others.
    pub fn counted(&self, ty: TyId) -> bool {
        if self.cx.layouts.get(ty).counted {
            return true;
        }
        let ty = self.cx.layouts.base(ty);
        if let Some(counted) = self.counted.borrow().get(&ty) {
            return *counted;
        }
        // What contains itself has a box, and is counted in C, too.
        let program = self.cx.program;
        let counted = match self.repr(ty) {
            Repr::Struct(id) => {
                let mut fields = program.structs[*id].fields.iter();
                fields.any(|field| self.counted(field.ty))
            }
            Repr::Tuple(parts) => parts.iter().any(|part| self.counted(*part)),
            Repr::Enum(id) => {
                let mut parts = program.enums[*id].cases.iter().flat_map(|c| &c.payload);
                parts.any(|(_, ty)| self.counted(*ty))
            }
            Repr::Opt(of) => self.counted(*of),
            _ => false,
        };
        self.counted.borrow_mut().insert(ty, counted);
        counted
    }

    /// What a type has that the low form doesn't know yet.
    pub fn missing(&self, ty: TyId) -> Option<&'static str> {
        let mut seen = Vec::new();
        let mut waiting = vec![self.cx.layouts.base(ty)];
        while let Some(ty) = waiting.pop() {
            if seen.contains(&ty) {
                continue;
            }
            seen.push(ty);
            let mut and = |ty: TyId| waiting.push(self.cx.layouts.base(ty));
            match self.cx.program.types.get(ty) {
                IrTy::Service(..) | IrTy::Rendered(_) => return Some("types of specs and tests"),
                // Numbers of the library, which mean something only while it paints or lays out.
                IrTy::Opaque(_) if matches!(self.repr(ty), Repr::Case { .. } | Repr::Int(_)) => {
                    return Some("values that belong to views");
                }
                _ => {}
            }
            match self.repr(ty) {
                Repr::View | Repr::OptView => return Some("values of the type `View`"),
                Repr::Handle(_) => return Some("tasks"),
                Repr::Image => return Some("values of the type `Image`"),
                Repr::Foreign(_) => return Some("handles of a foreign library"),
                Repr::Lanes(_) => return Some("lanes"),
                Repr::Fn { is_async: true, .. } => return Some("async functions as values"),
                Repr::Nothing => match self.cx.program.types.get(ty) {
                    IrTy::Never | IrTy::Void | IrTy::Optional(_) => {}
                    _ => return Some("types of specs and tests"),
                },
                Repr::List(of) | Repr::Set(of) => and(*of),
                Repr::OptPointer(of) | Repr::OptBox(of) | Repr::Opt(of) => and(*of),
                Repr::Map(k, v) => {
                    and(*k);
                    and(*v);
                }
                Repr::Fn { params, ret, .. } => {
                    params.iter().for_each(|p| and(*p));
                    and(*ret);
                }
                Repr::Struct(id) => {
                    (self.cx.program.structs[*id].fields.iter()).for_each(|f| and(f.ty))
                }
                Repr::Tuple(parts) => parts.iter().for_each(|p| and(*p)),
                Repr::Enum(id) => (self.cx.program.enums[*id].cases.iter())
                    .flat_map(|c| &c.payload)
                    .for_each(|(_, ty)| and(*ty)),
                _ => {}
            }
        }
        None
    }

    /// The number that a value is, if it fits into a register.
    pub fn num(&self, ty: TyId) -> Option<Num> {
        Some(match self.repr(ty) {
            Repr::Unit | Repr::Bool | Repr::OptBool | Repr::Nothing => Num::I8,
            Repr::Case { wide } | Repr::OptCase { wide } => {
                if *wide {
                    Num::I16
                } else {
                    Num::I8
                }
            }
            Repr::Int(int) => Num::of(*int),
            Repr::F32 => Num::F32,
            Repr::F64 => Num::F64,
            Repr::Char | Repr::Color => Num::I32,
            Repr::Struct(_)
            | Repr::Tuple(_)
            | Repr::Enum(_)
            | Repr::View
            | Repr::OptView
            | Repr::Opt(_)
            | Repr::Lanes(_) => return None,
            _ => Num::Ptr,
        })
    }

    /// Whether an integer has a sign.
    pub fn signed(&self, ty: TyId) -> bool {
        matches!(self.repr(ty), Repr::Int(int) if int.signed())
    }

    /// How a value is given to a function. One that is no number is given by its address.
    pub fn pass(&self, ty: TyId, given: bool) -> Pass {
        Pass {
            num: self.num(ty).unwrap_or(Num::Ptr),
            signed: self.signed(ty),
            owner: given && self.counted(ty),
        }
    }

    /// Whether the address of a block can be null.
    pub fn may_be_null(&self, ty: TyId) -> bool {
        matches!(self.repr(ty), Repr::OptPointer(_) | Repr::OptBox(_))
    }

    /// Bytes, and what the address can be divided by.
    pub fn size(&self, ty: TyId) -> (u32, u32) {
        if let Some(num) = self.num(ty) {
            return (num.size(), num.size());
        }
        let base = self.cx.layouts.base(ty);
        if let Some(size) = self.sizes.borrow().get(&base) {
            return *size;
        }
        let mut row = Row { at: 0, align: 1 };
        match self.repr(ty) {
            Repr::Struct(id) => {
                for f in &self.cx.program.structs[*id].fields {
                    row.add(self.size(f.ty));
                }
            }
            Repr::Tuple(parts) => {
                for part in parts {
                    row.add(self.size(*part));
                }
            }
            Repr::Opt(of) => {
                row.add(self.size(*of));
                row.add((1, 1));
            }
            Repr::Enum(id) => {
                let (at, align) = self.union(*id);
                let sizes =
                    (0..self.cx.program.enums[*id].cases.len()).map(|c| self.case(*id, c).0);
                row = Row {
                    at: at + sizes.max().unwrap_or(0),
                    align,
                };
            }
            _ => {}
        }
        let size = (up(row.at, row.align).max(1), row.align);
        self.sizes.borrow_mut().insert(base, size);
        size
    }

    /// The number of the case at the start of an enum.
    pub fn tag(&self, id: EnumId) -> Num {
        if self.cx.program.enums[id].cases.len() > 255 {
            Num::I16
        } else {
            Num::I8
        }
    }

    /// The size and alignment of what a case has, and the offsets of its parts from there.
    fn case(&self, id: EnumId, case: usize) -> (u32, u32, Vec<u32>) {
        let mut row = Row { at: 0, align: 1 };
        let payload = &self.cx.program.enums[id].cases[case].payload;
        let at = (payload.iter().enumerate())
            .map(|(p, (_, ty))| {
                if self.cx.layouts.is_boxed(id, case as u32, p as u32) {
                    row.add((8, 8))
                } else {
                    row.add(self.size(*ty))
                }
            })
            .collect();
        (up(row.at, row.align), row.align, at)
    }

    /// Where the parts of an enum start, and the alignment of the whole.
    fn union(&self, id: EnumId) -> (u32, u32) {
        let tag = self.tag(id).size();
        let cases = 0..self.cx.program.enums[id].cases.len();
        let align = cases.map(|c| self.case(id, c).1).max().unwrap_or(1);
        (up(tag, align), align.max(tag))
    }

    /// The parts of a value that is no number.
    pub fn parts(&self, ty: TyId) -> Parts {
        let row = |types: &mut dyn Iterator<Item = TyId>| {
            let mut row = Row { at: 0, align: 1 };
            let part = |ty| Part {
                ty,
                at: row.add(self.size(ty)),
                boxed: false,
            };
            Parts::All(types.map(part).collect())
        };
        match self.repr(ty) {
            Repr::Struct(id) => row(&mut self.cx.program.structs[*id].fields.iter().map(|f| f.ty)),
            Repr::Tuple(parts) => row(&mut parts.iter().copied()),
            Repr::Opt(of) => Parts::If(
                Part {
                    ty: *of,
                    at: 0,
                    boxed: false,
                },
                self.size(*of).0,
            ),
            Repr::Enum(id) => {
                let start = self.union(*id).0;
                let cases = self.cx.program.enums[*id].cases.iter().enumerate();
                let cases = cases.map(|(c, case)| {
                    let at = self.case(*id, c).2;
                    let parts = case.payload.iter().zip(at).enumerate();
                    let part = |(p, ((_, ty), at)): (usize, (&(_, TyId), u32))| Part {
                        ty: *ty,
                        at: start + at,
                        boxed: self.cx.layouts.is_boxed(*id, c as u32, p as u32),
                    };
                    parts.map(part).collect()
                });
                Parts::Cases(self.tag(*id), cases.collect())
            }
            _ => Parts::All(Vec::new()),
        }
    }

    /// Where a value is in its box, and the size of the box.
    pub fn boxed(&self, ty: TyId) -> (u32, u32) {
        let (size, align) = self.size(ty);
        let at = up(4, align);
        (at, up(at + size, align.max(4)))
    }

    /// Offsets of the key and the value in an entry of a map, and the size of an entry.
    pub fn entry(&self, key: TyId, value: Option<TyId>) -> (u32, u32, u32) {
        let mut row = Row { at: 4, align: 4 };
        let key = row.add(self.size(key));
        let value = value.map_or(key, |value| row.add(self.size(value)));
        (key, value, up(row.at, row.align))
    }

    /// The layout of a number in memory.
    pub fn of_num(&mut self, num: Num) -> LayoutId {
        let layouts = &mut self.layouts;
        *self.ids.entry(Key::Num(num)).or_insert_with(|| {
            layouts.push(Layout {
                name: Symbol::new(match num {
                    Num::I8 => "i8",
                    Num::I16 => "i16",
                    Num::I32 => "i32",
                    Num::I64 => "i64",
                    Num::F32 => "f32",
                    Num::F64 => "f64",
                    Num::Ptr => "ptr",
                }),
                size: num.size(),
                align: num.size(),
                parts: vec![(Symbol::new("0"), 0, Ty::Num(num))],
            })
        })
    }

    /// The layout of a `mos_part`, of which texts are made.
    pub fn of_text(&mut self) -> LayoutId {
        let layouts = &mut self.layouts;
        *self.ids.entry(Key::Text).or_insert_with(|| {
            layouts.push(Layout {
                name: Symbol::new("mos_part"),
                size: 16,
                align: 8,
                parts: vec![
                    (Symbol::new("kind"), 0, Ty::Num(Num::I32)),
                    (Symbol::new("as"), 8, Ty::Num(Num::I64)),
                ],
            })
        })
    }

    /// The layout of a type.
    pub fn of(&mut self, ty: TyId) -> LayoutId {
        if let Some(num) = self.num(ty) {
            return self.of_num(num);
        }
        let first = self.cx.layouts.first(ty);
        if let Some(id) = self.ids.get(&Key::Large(first)) {
            return *id;
        }
        let mut all = Vec::new();
        let program = self.cx.program;
        match self.parts(ty) {
            Parts::All(parts) => {
                for (i, part) in parts.into_iter().enumerate() {
                    let name = match self.repr(ty) {
                        Repr::Struct(id) => program.structs[*id].fields[i].name,
                        _ => Symbol::new(&i.to_string()),
                    };
                    all.push((name, part));
                }
            }
            Parts::If(part, has) => {
                all.push((Symbol::new("value"), part));
                all.push((Symbol::new("has"), self.bool_at(has)));
            }
            Parts::Cases(_, cases) => {
                let Repr::Enum(id) = self.repr(ty) else {
                    unreachable!("only enums have cases")
                };
                for (parts, case) in cases.into_iter().zip(&program.enums[*id].cases) {
                    for (i, part) in parts.into_iter().enumerate() {
                        let name = case.payload[i].0.map_or(i.to_string(), |n| n.to_string());
                        all.push((Symbol::new(&format!("{}.{name}", case.name)), part));
                    }
                }
            }
        }
        let mut parts: Vec<_> = (all.into_iter())
            .map(|(name, part)| {
                let ty = match self.num(part.ty) {
                    _ if part.boxed => Ty::Num(Num::Ptr),
                    Some(num) => Ty::Num(num),
                    None => Ty::In(self.of(part.ty), 1),
                };
                (name, part.at, ty)
            })
            .collect();
        if let Repr::Enum(id) = self.repr(ty) {
            parts.insert(0, (Symbol::new("case"), 0, Ty::Num(self.tag(*id))));
        }
        let (size, align) = self.size(ty);
        let id = self.layouts.push(Layout {
            name: Symbol::new(self.cx.layouts.name(first)),
            size,
            align,
            parts,
        });
        self.ids.insert(Key::Large(first), id);
        id
    }

    const fn bool_at(&self, at: u32) -> Part {
        Part {
            ty: mosaic_ir::TypeTable::BOOL,
            at,
            boxed: false,
        }
    }
}
