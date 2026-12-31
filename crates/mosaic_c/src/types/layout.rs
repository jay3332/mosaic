//! How each type looks in C.

use crate::maps::{HashMap, HashSet};

use mosaic_base::{Idx, IndexVec, SourceMap};
use mosaic_ir::{
    Case, Dim, EnumId, IntTy, LocalId, OpaqueId, Program, RefinedId, Struct, StructId, Ty, TyId,
    TypeTable,
};

use super::circles::circles;
use crate::names::{self, Names};

/// What a value is in C.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Repr {
    /// `void`: nothing, and a `uint8_t` where something has to be there.
    Unit,
    /// `bool`
    Bool,
    /// `int32_t`, `uint8_t`, … Also `ByteSize`.
    Int(IntTy),
    /// `float`
    F32,
    /// `double`
    F64,
    /// `uint32_t`: a Unicode character.
    Char,
    /// `uint32_t`: `0xRRGGBBAA`.
    Color,
    /// The number of a case, or of a theme: `uint8_t`, or `uint16_t` for more than 255 cases.
    Case {
        /// `uint16_t`
        wide: bool,
    },

    /// `mos_str`
    Str,
    /// A pointer to a list.
    List(TyId),
    /// A pointer to a map.
    Map(TyId, TyId),
    /// A pointer to a set.
    Set(TyId),
    /// A pointer to a function value.
    Fn {
        /// Gives a task.
        is_async: bool,
        /// Parameters.
        params: Vec<TyId>,
        /// Result.
        ret: TyId,
    },
    /// `mos_handle`: a `Task<T>` as a value.
    Handle(TyId),
    /// `mos_image`
    Image,
    /// `mos_foreign`: a handle of a foreign library, in a block that counts its owners.
    Foreign(OpaqueId),

    /// `struct` with a field for each.
    Struct(StructId),
    /// `struct` with `_0`, `_1`, …
    Tuple(Vec<TyId>),
    /// `struct { uint8_t tag; union { … } as; }`
    Enum(EnumId),
    /// `mos_view`
    View,
    /// `Lanes<T>`: a register, or an array of them.
    Lanes(TyId),

    /// `bool?`: 2 is `none`.
    OptBool,
    /// An optional enum without payloads: the greatest number is `none`.
    OptCase {
        /// `uint16_t`
        wide: bool,
    },
    /// An optional pointer: null is `none`. What it is the optional of.
    OptPointer(TyId),
    /// An optional part of a type that contains itself: a box, or null.
    OptBox(TyId),
    /// `View?`: without a `kind` it is `none`.
    OptView,
    /// `struct { T value; bool has; }`
    Opt(TyId),
    /// `struct { T at[4]; }`: a list `T[4]` that lies in a struct. Only fields have it, see [`Layouts::field_ty`].
    Fixed {
        /// The type of the field in the program, whose other values are lists.
        of: TyId,
        /// The items. Lists of lists are held in each other.
        item: TyId,
        /// How many there are.
        count: u32,
    },

    /// Never a value of a running program: types of specs and tests, and what was reported as wrong.
    Nothing,
}

/// How a type looks in C, and what follows from that.
#[derive(Clone, Debug)]
pub struct Layout {
    /// How to write it.
    pub name: String,
    /// What it is.
    pub repr: Repr,
    /// Has parts whose owners are counted.
    pub counted: bool,
    /// Bytes on a target with 64 bits. Only for deciding between ways that are both right.
    pub size: u32,
    align: u32,
}

impl Layout {
    /// A `struct`, which functions take as a pointer.
    pub fn is_aggregate(&self) -> bool {
        matches!(
            self.repr,
            Repr::Struct(_)
                | Repr::Tuple(_)
                | Repr::Enum(_)
                | Repr::View
                | Repr::OptView
                | Repr::Opt(_)
                | Repr::Fixed { .. }
        )
    }
    /// One pointer to a counted block, never null.
    pub fn is_pointer(&self) -> bool {
        matches!(
            self.repr,
            Repr::Str
                | Repr::List(_)
                | Repr::Map(..)
                | Repr::Set(_)
                | Repr::Fn { .. }
                | Repr::Handle(_)
                | Repr::Image
                | Repr::Foreign(_)
        )
    }
    /// Given to functions as a `const T *`. Small ones without owners are given as they are.
    pub fn by_pointer(&self) -> bool {
        self.is_aggregate() && (self.counted || self.size > 16)
    }
}

/// The most bytes of a list that lies in a struct.
const MOST_HELD: u32 = 1024;

/// The layouts of every type of a program, and behind them those of lists that lie in structs.
pub struct Layouts {
    of: IndexVec<TyId, Option<Layout>>,
    /// The base of refinement types, and otherwise the type itself.
    base: IndexVec<TyId, TyId>,
    /// Enum payloads that are in a box, by enum, case and part.
    boxed: Vec<(EnumId, u32, u32)>,
    /// For each type, the number of the types that have each other as parts, also through lists; 0 for those that aren't in themselves.
    recursive: Vec<u32>,
    /// The same, when parameters and results of functions count too.
    circles: Vec<u32>,
    /// Names of the boxes of types that have one.
    boxes: HashMap<TyId, String>,
    /// Names of enums, and of their cases as constants.
    enums: IndexVec<EnumId, (String, Vec<String>)>,
    members: IndexVec<StructId, Vec<String>>,
    /// The order of the fields in memory.
    orders: IndexVec<StructId, Vec<usize>>,
    /// The types of the fields, as they lie in the struct.
    fields: IndexVec<StructId, Vec<TyId>>,
    /// Types that look the same as an earlier one in C, such as `Color?` and `char?`, or two handles: the earlier one, and a name of their own.
    twins: HashMap<TyId, (TyId, String)>,
    /// Names for the functions of refinement types, which are the same types as what they refine.
    refined: IndexVec<RefinedId, String>,
}

impl Layouts {
    /// Looks at every type of a program that went through [`mosaic_ir::mono`].
    pub fn new(program: &Program, sources: &SourceMap, names: &mut Names) -> Self {
        let types = &program.types;
        let mut base: IndexVec<TyId, TyId> = types
            .iter()
            .map(|(mut id, _)| {
                while let Ty::Refined(refined) = types.get(id) {
                    id = program.refined[*refined].base;
                }
                id
            })
            .collect();
        let mut maker = Maker {
            program,
            sources,
            names,
            handles: handles(program),
            base: &base,
            by_value: Vec::new(),
            recursive: Vec::new(),
            held: HashMap::default(),
            boxes: Vec::new(),
            of: types.iter().map(|_| None).collect(),
        };
        maker.by_value = maker.groups(Parts::Inside);
        maker.recursive = maker.groups(Parts::Values);
        for (id, _) in types.iter() {
            maker.layout(id);
        }
        let twins = maker.twins();
        let mut circles = maker.groups(Parts::All);
        let boxed = maker.boxed_parts();
        let orders = program.structs.iter().map(|s| maker.order(s)).collect();
        let fields = (program.structs.iter())
            .map(|s| maker.field_types(s))
            .collect();
        let (mut of, mut boxes, mut recursive) = (maker.of, maker.boxes, maker.recursive);
        for id in base.len()..of.len() {
            base.push(TyId(id as u32));
        }
        recursive.resize(of.len(), 0);
        circles.resize(of.len(), 0);
        boxes.sort();
        boxes.dedup();
        let mut named = HashMap::default();
        for id in boxes {
            let name = of[id].as_ref().map_or("", |l| l.name.as_str());
            named.insert(id, names.unique(format!("Box_{name}")));
        }
        for layout in of.raw.iter_mut().flatten() {
            if let Repr::OptBox(inner) = layout.repr {
                layout.name = named[&base[inner]].clone();
            }
        }
        let enum_name = |(id, ty): (TyId, &Ty)| match ty {
            Ty::Enum(e, _) => Some((*e, of[id].as_ref()?.clone())),
            _ => None,
        };
        let mut enum_names: HashMap<EnumId, String> = types
            .iter()
            .filter_map(enum_name)
            .filter(|(_, l)| l.is_aggregate())
            .map(|(e, l)| (e, l.name))
            .collect();
        let enums = program
            .enums
            .iter_enumerated()
            .map(|(id, e)| {
                let name = enum_names
                    .remove(&id)
                    .unwrap_or_else(|| names.unique(names::plain(e.name.as_str())));
                let start = name.to_ascii_uppercase();
                let cases = e.cases.iter().map(|c| {
                    names.unique(format!(
                        "{start}_{}",
                        names::plain(c.name.as_str()).to_ascii_uppercase()
                    ))
                });
                (name.clone(), cases.collect())
            })
            .collect();
        let members = program
            .structs
            .iter()
            .map(|s| members(s.fields.iter().map(|f| f.name.as_str())))
            .collect();
        let refined = (program.refined.iter())
            .map(|r| names.unique(names::plain(r.name.as_str())))
            .collect();
        Self {
            of,
            base,
            boxed,
            recursive,
            circles,
            boxes: named,
            enums,
            members,
            orders,
            fields,
            twins,
            refined,
        }
    }

    /// The layout of a type.
    pub fn get(&self, id: TyId) -> &Layout {
        self.of[self.base[id]]
            .as_ref()
            .expect("every type has a layout")
    }
    /// How a type is written in C.
    pub fn name(&self, id: TyId) -> &str {
        &self.get(id).name
    }
    /// The first type that looks the same in C, for what is made once for all of them.
    pub fn first(&self, id: TyId) -> TyId {
        let base = self.base(id);
        self.twins.get(&base).map_or(base, |twin| twin.0)
    }
    /// A name that no other type has, for functions that are different for types that look the same in C.
    pub fn own_name(&self, id: TyId) -> &str {
        self.twins
            .get(&self.base(id))
            .map_or_else(|| self.name(id), |twin| &twin.1)
    }
    /// The name of a refinement type, for functions that check its values.
    pub fn refined_name(&self, id: RefinedId) -> &str {
        &self.refined[id]
    }
    /// The type itself, or what a refinement type refines.
    pub fn base(&self, id: TyId) -> TyId {
        self.base[id]
    }
    /// Whether a part of a payload is in a box.
    pub fn is_boxed(&self, of: EnumId, case: u32, part: u32) -> bool {
        self.boxed.binary_search(&(of, case, part)).is_ok()
    }
    /// The name of the type of boxes for `id`.
    pub fn box_name(&self, id: TyId) -> &str {
        &self.boxes[&self.base[id]]
    }
    /// Whether a value can have values of its own type in it, so that functions which go through all of it call themselves.
    pub fn is_recursive(&self, id: TyId) -> bool {
        self.recursive[self.base[id].index()] != 0
    }
    /// Types that need each other's names are in a circle with a number. Others have none.
    pub fn circle(&self, id: TyId) -> Option<u32> {
        Some(self.circles[self.base[id].index()]).filter(|c| *c != 0)
    }
    /// Every type in a circle.
    pub fn in_circle(&self, circle: u32) -> impl Iterator<Item = TyId> + '_ {
        self.circles
            .iter()
            .enumerate()
            .filter(move |(_, c)| **c == circle)
            .map(|(id, _)| TyId(id as u32))
    }
    /// The name of an enum, also of one that is a number in C.
    pub fn enum_name(&self, of: EnumId) -> &str {
        &self.enums[of].0
    }
    /// Whether its values are functions.
    pub fn is_function(&self, ty: TyId) -> bool {
        matches!(self.get(ty).repr, Repr::Fn { .. })
    }
    /// The constant for a case, as in `SHAPE_CIRCLE`.
    pub fn case_name(&self, of: EnumId, case: u32) -> &str {
        &self.enums[of].1[case as usize]
    }
    /// The order of the fields of a struct in memory: see [`ordered`].
    pub fn order(&self, of: StructId) -> &[usize] {
        &self.orders[of]
    }
    /// The type of a field as it lies in the struct: that of the program, or one with [`Repr::Fixed`], which only this module knows.
    pub fn field_ty(&self, of: StructId, field: u32) -> TyId {
        self.fields[of][field as usize]
    }
    /// The type in the program: itself, or the list that a [`Repr::Fixed`] stands for.
    pub fn listed(&self, id: TyId) -> TyId {
        match self.get(id).repr {
            Repr::Fixed { of, .. } => self.base(of),
            _ => id,
        }
    }
    /// Whether values of a type lie in a struct as [`Repr::Fixed`].
    pub fn is_held(&self, id: TyId) -> bool {
        matches!(self.get(id).repr, Repr::Fixed { .. })
    }
    /// The name of a field.
    pub fn field_name(&self, of: StructId, field: u32) -> &str {
        &self.members[of][field as usize]
    }
}

/// The order in memory of fields with these sizes and alignments, and the end of the last one. It is the order of the declaration, so what is
/// written side by side lies side by side. Only a field that fits into a gap before it is moved there: `{ bool, float, bool }` takes 16 bytes.
pub fn ordered(fields: impl Iterator<Item = (u32, u32)>) -> (Vec<usize>, u32) {
    let mut end = 0_u32;
    let mut placed: Vec<(u32, usize)> = Vec::new();
    // From here to there.
    let mut gaps: Vec<(u32, u32)> = Vec::new();
    for (i, (size, align)) in fields.enumerate() {
        let align = align.max(1);
        let fitting = gaps
            .iter()
            .position(|(from, to)| size > 0 && from.next_multiple_of(align) + size <= *to);
        let at = if let Some(gap) = fitting {
            let (from, to) = gaps.remove(gap);
            let at = from.next_multiple_of(align);
            let rest = [(from, at), (at + size, to)];
            gaps.splice(gap..gap, rest.into_iter().filter(|(from, to)| from < to));
            at
        } else {
            let at = end.next_multiple_of(align);
            if end < at {
                gaps.push((end, at));
            }
            end = at + size;
            at
        };
        placed.push((at, i));
    }
    placed.sort_unstable();
    (placed.into_iter().map(|(_, i)| i).collect(), end)
}

/// Names of parts, each different from the others.
pub fn members<'n>(all: impl Iterator<Item = &'n str>) -> Vec<String> {
    let mut taken = Names::default();
    all.map(|name| taken.unique(names::member(name))).collect()
}

/// The names of the parts of a payload: what is written, or `_0`, `_1`, …
pub fn payload_names(case: &Case) -> Vec<String> {
    let numbers: Vec<String> = (0..case.payload.len()).map(|i| i.to_string()).collect();
    members(
        case.payload
            .iter()
            .zip(&numbers)
            .map(|((name, _), i)| name.map_or(i.as_str(), |n| n.as_str())),
    )
}

/// Which parts of a type to follow.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Parts {
    /// Those that are inside of its bytes.
    Inside,
    /// Those of lists and maps too.
    Values,
    /// Parameters and results of functions too.
    All,
}

/// The types that a type has as parts.
fn parts(program: &Program, ty: &Ty, which: Parts) -> Vec<TyId> {
    let around = which != Parts::Inside;
    match ty {
        Ty::Optional(of) => vec![*of],
        Ty::Tuple(parts) => parts.clone(),
        Ty::Struct(id, _) => program.structs[*id].fields.iter().map(|f| f.ty).collect(),
        Ty::Enum(id, _) => program.enums[*id]
            .cases
            .iter()
            .flat_map(|c| &c.payload)
            .map(|(_, ty)| *ty)
            .collect(),
        Ty::List(of) | Ty::Set(of) if around => vec![*of],
        Ty::Map(k, v) if around => vec![*k, *v],
        Ty::Func { params, ret, .. } if which == Parts::All => {
            params.iter().chain([ret]).copied().collect()
        }
        _ => Vec::new(),
    }
}

/// The types of all values that can be in a value of a type, also in lists, and those that a function value takes and gives.
pub(crate) fn values_in(program: &Program, ty: TyId) -> Vec<TyId> {
    match program.types.get(ty) {
        Ty::Refined(id) => vec![program.refined[*id].base],
        other => parts(program, other, Parts::All),
    }
}

/// The types whose values are handles of a library: those that a foreign function takes or gives, whatever they are called.
fn handles(program: &Program) -> Vec<OpaqueId> {
    let funcs = program
        .externs
        .raw
        .iter()
        .flat_map(|library| &library.funcs);
    let mut waiting: Vec<TyId> = funcs
        .flat_map(|entry| {
            let func = &program.funcs[entry.func];
            let params = (0..func.params).map(|p| func.locals[LocalId(func.captures + p)].ty);
            params.chain([func.ret])
        })
        .collect();
    let (mut seen, mut found) = (HashSet::default(), Vec::new());
    while let Some(ty) = waiting.pop() {
        if !seen.insert(ty) {
            continue;
        }
        if let Ty::Opaque(id) = program.types.get(ty) {
            found.push(*id);
        }
        waiting.extend(values_in(program, ty));
    }
    found
}

struct Maker<'a> {
    program: &'a Program,
    sources: &'a SourceMap,
    names: &'a mut Names,
    /// Opaque types of foreign functions.
    handles: Vec<OpaqueId>,
    base: &'a IndexVec<TyId, TyId>,
    /// For each type, the number of the group of types that contain each other by value; 0 for those that don't contain themselves.
    by_value: Vec<u32>,
    /// The same, when what is in lists and maps counts too.
    recursive: Vec<u32>,
    /// For the types of fields, the one that lies in the struct, if it is another.
    held: HashMap<TyId, Option<TyId>>,
    boxes: Vec<TyId>,
    of: IndexVec<TyId, Option<Layout>>,
}

impl Maker<'_> {
    /// Groups of types that contain each other. Types in no circle get 0.
    fn groups(&self, which: Parts) -> Vec<u32> {
        let types = self.program.types.iter();
        let edges = types
            .map(|(_, ty)| {
                parts(self.program, ty, which)
                    .into_iter()
                    .map(|id| self.base[id].index())
                    .collect()
            })
            .collect();
        circles(edges)
    }

    /// Whether `part` of `whole` has to be in a box.
    fn needs_box(&self, whole: TyId, part: TyId) -> bool {
        let (whole, part) = (
            self.by_value[whole.index()],
            self.by_value[self.base[part].index()],
        );
        whole != 0 && whole == part
    }

    /// Whether a part of a payload has to be in a box. An optional that has a box itself needs no second one.
    fn payload_needs_box(&self, whole: TyId, part: TyId) -> bool {
        self.needs_box(whole, part)
            && !matches!(self.program.types.get(self.base[part]), Ty::Optional(of) if self.needs_box(part, *of))
    }

    /// Optionals and handles of libraries that share a type of the core.
    fn twins(&mut self) -> HashMap<TyId, (TyId, String)> {
        // An optional pointer is written as its type, but has functions of its own.
        let mut first: HashMap<(String, bool), TyId> = HashMap::default();
        let mut out = HashMap::default();
        for (id, ty) in self.program.types.iter() {
            let (what, of) = match ty {
                Ty::Optional(of) => ("Opt", *of),
                Ty::Opaque(_) => ("Opaque", id),
                _ => continue,
            };
            let name = self.layout(id).name;
            if !name.starts_with("mos_") && !matches!(self.program.types.get(of), Ty::Refined(_)) {
                continue;
            }
            let key = (name, of != id);
            match first.get(&key) {
                None => _ = first.insert(key, id),
                Some(before) => {
                    let own = self.named(what, &[of]);
                    out.insert(id, (*before, own));
                }
            }
        }
        out
    }

    fn boxed_parts(&mut self) -> Vec<(EnumId, u32, u32)> {
        let mut out = Vec::new();
        for (whole, ty) in self.program.types.iter() {
            let Ty::Enum(id, _) = ty else { continue };
            for (c, case) in self.program.enums[*id].cases.iter().enumerate() {
                for (p, (_, part)) in case.payload.iter().enumerate() {
                    if self.payload_needs_box(whole, *part) {
                        out.push((*id, c as u32, p as u32));
                        self.boxes.push(self.base[*part]);
                    }
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    fn layout(&mut self, id: TyId) -> Layout {
        // Behind the types of the program are those that are held.
        let id = *self.base.get(id).unwrap_or(&id);
        if let Some(done) = &self.of[id] {
            return done.clone();
        }
        let made = self.make(id);
        self.of[id] = Some(made.clone());
        made
    }

    /// The type that a list `T[4]` has where it lies in a struct, if it can.
    fn held(&mut self, ty: TyId) -> Option<TyId> {
        if let Some(known) = self.held.get(&ty) {
            return *known;
        }
        let held = self.make_held(ty);
        self.held.insert(ty, held);
        held
    }

    fn make_held(&mut self, ty: TyId) -> Option<TyId> {
        let count = self.fixed_count(ty).filter(|count| *count > 0)?;
        let list = self.base[ty];
        let Ty::List(written) = *self.program.types.get(list) else {
            return None;
        };
        // An item with a list of such items would have itself in it.
        if self.recursive[list.index()] != 0 {
            return None;
        }
        let item = self.held(written).unwrap_or(written);
        let inner = self.layout(item);
        let is_plain = match inner.repr {
            Repr::Case { .. } => matches!(self.program.types.get(self.base[item]), Ty::Enum(..)),
            Repr::Bool
            | Repr::Int(_)
            | Repr::F32
            | Repr::F64
            | Repr::Char
            | Repr::Color
            | Repr::OptBool
            | Repr::OptCase { .. }
            | Repr::Struct(_)
            | Repr::Tuple(_)
            | Repr::Enum(_)
            | Repr::Opt(_)
            | Repr::Fixed { .. } => !inner.counted,
            _ => false,
        };
        let size = (inner.size.checked_mul(count)).filter(|size| *size <= MOST_HELD)?;
        if !is_plain {
            return None;
        }
        let mut name = String::from("Fixed_");
        self.spell(written, &mut name);
        let name = self.names.unique(names::plain(&format!("{name}_{count}")));
        Some(self.of.push(Some(Layout {
            name,
            repr: Repr::Fixed {
                of: ty,
                item,
                count,
            },
            counted: false,
            size,
            align: inner.align,
        })))
    }

    /// How many items every value of a type has, also when a type with more conditions refines `T[4]`.
    fn fixed_count(&self, mut ty: TyId) -> Option<u32> {
        while let Ty::Refined(id) = self.program.types.get(ty) {
            let refined = &self.program.refined[*id];
            if refined.count.is_some() {
                return refined.count;
            }
            ty = refined.base;
        }
        None
    }

    /// The types of the fields of a struct, as they lie in it.
    fn field_types(&mut self, of: &Struct) -> Vec<TyId> {
        let is_free = self.is_free(of);
        let mut types = Vec::with_capacity(of.fields.len());
        for field in &of.fields {
            let held = if is_free { self.held(field.ty) } else { None };
            types.push(held.unwrap_or(field.ty));
        }
        types
    }

    fn make(&mut self, id: TyId) -> Layout {
        let plain = |name: &str, repr, size| Layout {
            name: name.into(),
            repr,
            counted: false,
            size,
            align: size,
        };
        let pointer = |name: String, repr| Layout {
            name,
            repr,
            counted: true,
            size: 8,
            align: 8,
        };
        let ty = self.program.types.get(id).clone();
        match &ty {
            Ty::Void | Ty::Never => plain("uint8_t", Repr::Unit, 1),
            Ty::Bool => plain("bool", Repr::Bool, 1),
            Ty::Int(int) => plain(int_name(*int), Repr::Int(*int), int.bits() / 8),
            Ty::Dim(Dim::Bytes) => plain("int64_t", Repr::Int(IntTy::I64), 8),
            Ty::Float32 => plain("float", Repr::F32, 4),
            Ty::Float | Ty::Dim(_) => plain("double", Repr::F64, 8),
            Ty::Char => plain("mos_char", Repr::Char, 4),
            Ty::Color => plain("uint32_t", Repr::Color, 4),
            Ty::Str => pointer("mos_str".into(), Repr::Str),
            Ty::List(of) => {
                let name = match self.program.types.get(*of) {
                    Ty::Str => "mos_strs".into(),
                    Ty::Char => "mos_chars".into(),
                    Ty::Int(IntTy::U8) => "mos_bytes".into(),
                    _ => self.named("List", &[*of]),
                };
                pointer(name, Repr::List(*of))
            }
            Ty::Map(k, v) => {
                let is_text = |id: &TyId| *self.program.types.get(*id) == Ty::Str;
                let name = if is_text(k) && is_text(v) {
                    "mos_dict".into()
                } else {
                    self.named("Map", &[*k, *v])
                };
                pointer(name, Repr::Map(*k, *v))
            }
            Ty::Set(of) => pointer(self.named("Set", &[*of]), Repr::Set(*of)),
            Ty::Func {
                is_async,
                params,
                ret,
            } => {
                let mut all = params.clone();
                all.push(*ret);
                let name = self.named(if *is_async { "Async" } else { "Fn" }, &all);
                pointer(
                    name,
                    Repr::Fn {
                        is_async: *is_async,
                        params: params.clone(),
                        ret: *ret,
                    },
                )
            }
            Ty::Task(of) => pointer("mos_handle".into(), Repr::Handle(*of)),
            Ty::Opaque(opaque) => self.opaque(*opaque),
            Ty::View => Layout {
                name: "mos_view".into(),
                repr: Repr::View,
                counted: true,
                size: 16,
                align: 8,
            },
            Ty::Optional(of) => self.optional(id, *of),
            Ty::Tuple(parts) => {
                let name = self.named("Tuple", parts);
                let (size, align, counted) = self.fields(parts);
                Layout {
                    name,
                    repr: Repr::Tuple(parts.clone()),
                    counted,
                    size,
                    align,
                }
            }
            Ty::Struct(of, _) => {
                let name = self
                    .names
                    .unique(names::type_name(self.program.structs[*of].name.as_str()));
                let fields = self.field_types(&self.program.structs[*of]);
                let (declared, align, counted) = self.fields(&fields);
                let size = if self.is_free(&self.program.structs[*of]) {
                    let (_, end) = ordered(self.sizes(&fields).into_iter());
                    end.max(1).next_multiple_of(align)
                } else {
                    declared
                };
                Layout {
                    name,
                    repr: Repr::Struct(*of),
                    counted,
                    size,
                    align,
                }
            }
            Ty::Enum(of, _) => self.enumeration(id, *of),
            // These are only there in tests.
            Ty::Service(..) => plain("mos_service", Repr::Case { wide: false }, 8),
            Ty::Rendered(_) => plain("uint32_t", Repr::Int(IntTy::U32), 4),
            Ty::Error
            | Ty::ScenePart
            | Ty::Refined(_)
            | Ty::ViewRef
            | Ty::StateRef(_)
            | Ty::TransitionRef(_)
            | Ty::Param(..)
            | Ty::SelfTy
            | Ty::Infer(_) => plain("uint8_t", Repr::Nothing, 1),
        }
    }

    fn optional(&mut self, whole: TyId, of: TyId) -> Layout {
        if self.needs_box(whole, of) {
            self.boxes.push(self.base[of]);
            // The name is asked for with `box_name`, because the type in the box isn't known yet.
            return Layout {
                name: String::new(),
                repr: Repr::OptBox(of),
                counted: true,
                size: 8,
                align: 8,
            };
        }
        let inner = self.layout(of);
        let same = |repr| Layout {
            repr,
            ..inner.clone()
        };
        match &inner.repr {
            Repr::Bool => Layout {
                name: "uint8_t".into(),
                repr: Repr::OptBool,
                ..inner
            },
            Repr::Case { wide } => same(Repr::OptCase { wide: *wide }),
            Repr::View => same(Repr::OptView),
            _ if inner.is_pointer() => same(Repr::OptPointer(of)),
            _ => {
                let known = match &inner.repr {
                    Repr::Unit | Repr::Nothing | Repr::OptBool => "mos_opt_u8",
                    Repr::OptCase { wide: false } => "mos_opt_u8",
                    Repr::OptCase { wide: true } => "mos_opt_u16",
                    Repr::Int(IntTy::I8) => "mos_opt_i8",
                    Repr::Int(IntTy::I16) => "mos_opt_i16",
                    Repr::Int(IntTy::I32) => "mos_opt_i32",
                    Repr::Int(IntTy::I64) => "mos_opt_i64",
                    Repr::Int(IntTy::U8) => "mos_opt_u8",
                    Repr::Int(IntTy::U16) => "mos_opt_u16",
                    Repr::Int(IntTy::U32) | Repr::Char | Repr::Color => "mos_opt_u32",
                    Repr::Int(IntTy::U64) => "mos_opt_u64",
                    Repr::F64 => "mos_opt_f64",
                    _ => "",
                };
                let name = if known.is_empty() {
                    self.named("Opt", &[of])
                } else {
                    known.into()
                };
                let align = inner.align.max(1);
                let size = (inner.size + 1).next_multiple_of(align);
                Layout {
                    name,
                    repr: Repr::Opt(of),
                    counted: inner.counted,
                    size,
                    align,
                }
            }
        }
    }

    fn enumeration(&mut self, whole: TyId, of: EnumId) -> Layout {
        let cases = &self.program.enums[of].cases;
        let wide = cases.len() > 255;
        if cases.iter().all(|c| c.payload.is_empty()) {
            let (name, size) = if wide {
                ("uint16_t", 2)
            } else {
                ("uint8_t", 1)
            };
            return Layout {
                name: name.into(),
                repr: Repr::Case { wide },
                counted: false,
                size,
                align: size,
            };
        }
        let name = self
            .names
            .unique(names::type_name(self.program.enums[of].name.as_str()));
        let (mut size, mut align, mut counted) = (0, 1, false);
        for case in cases {
            let (mut case_size, mut case_align) = (0_u32, 1);
            for (_, part) in &case.payload {
                let (s, a, c) = if self.payload_needs_box(whole, *part) {
                    self.boxes.push(self.base[*part]);
                    (8, 8, true)
                } else {
                    let part = self.layout(*part);
                    (part.size, part.align, part.counted)
                };
                case_size = case_size.next_multiple_of(a) + s;
                case_align = case_align.max(a);
                counted |= c;
            }
            size = size.max(case_size);
            align = align.max(case_align);
        }
        let size = (align.max(1 + u32::from(wide)) + size).next_multiple_of(align);
        Layout {
            name,
            repr: Repr::Enum(of),
            counted,
            size,
            align,
        }
    }

    fn opaque(&mut self, id: OpaqueId) -> Layout {
        let opaque = &self.program.opaques[id];
        let name = opaque.name.as_str();
        if opaque.foreign.is_some()
            || opaque.close.is_some()
            || opaque.cancel.is_some()
            || self.handles.contains(&id)
        {
            return Layout {
                name: "mos_foreign".into(),
                repr: Repr::Foreign(id),
                counted: true,
                size: 8,
                align: 8,
            };
        }
        if let Some(lane) = name
            .strip_prefix("Lanes<")
            .and_then(|n| n.strip_suffix('>'))
        {
            let (lane_ty, short) = match lane {
                "bool" => (TypeTable::BOOL, "b8"),
                "uint8" => (TypeTable::UINT8, "u8"),
                "float32" => (TypeTable::FLOAT32, "f32"),
                "int16" => (self.find(&Ty::Int(IntTy::I16)), "i16"),
                _ => (TypeTable::INT, "i32"),
            };
            return Layout {
                name: format!("mos_lanes16_{short}"),
                repr: Repr::Lanes(lane_ty),
                counted: false,
                size: 32,
                align: 16,
            };
        }
        match name.split('<').next().unwrap_or(name) {
            // Numbers of the library: `mos_test_view` and `mos_found`.
            "TestView" | "Found" => Layout {
                name: "uint32_t".into(),
                repr: Repr::Int(IntTy::U32),
                counted: false,
                size: 4,
                align: 4,
            },
            "image" => Layout {
                name: "mos_image".into(),
                repr: Repr::Image,
                counted: true,
                size: 8,
                align: 8,
            },
            // What a `draw` paints on, and a child of a `layout`. They only live as long as the call.
            "Canvas" => Layout {
                name: "mos_canvas_at".into(),
                repr: Repr::Case { wide: false },
                counted: false,
                size: 8,
                align: 8,
            },
            "Child" => Layout {
                name: "mos_child".into(),
                repr: Repr::Case { wide: false },
                counted: false,
                size: 4,
                align: 4,
            },
            "Theme" => Layout {
                name: "uint8_t".into(),
                repr: Repr::Case { wide: false },
                counted: false,
                size: 1,
                align: 1,
            },
            _ => Layout {
                name: "uint8_t".into(),
                repr: Repr::Nothing,
                counted: false,
                size: 1,
                align: 1,
            },
        }
    }

    fn find(&self, wanted: &Ty) -> TyId {
        self.program
            .types
            .iter()
            .find(|(_, ty)| *ty == wanted)
            .map_or(TypeTable::INT, |(id, _)| id)
    }

    fn fields(&mut self, parts: &[TyId]) -> (u32, u32, bool) {
        let (mut size, mut align, mut counted) = (0_u32, 1, false);
        for part in parts {
            let part = self.layout(*part);
            size = size.next_multiple_of(part.align) + part.size;
            align = align.max(part.align);
            counted |= part.counted;
        }
        (size.max(1).next_multiple_of(align), align, counted)
    }

    /// The size and the alignment of each.
    fn sizes(&mut self, parts: &[TyId]) -> Vec<(u32, u32)> {
        let sizes = parts.iter().map(|part| {
            let part = self.layout(*part);
            (part.size, part.align)
        });
        sizes.collect()
    }

    /// Whether the compiler may order the fields of a struct. The runtime knows those of the library, such as `Pointer` and `Request`, by a
    /// layout of its own.
    fn is_free(&self, of: &Struct) -> bool {
        let file = of.span.file;
        !SourceMap::is_found(file)
            && (file.0 as usize) < self.sources.iter().count()
            && !self.sources.file(file).path.starts_with("std/")
    }

    fn order(&mut self, of: &Struct) -> Vec<usize> {
        if !self.is_free(of) {
            return (0..of.fields.len()).collect();
        }
        let fields = self.field_types(of);
        ordered(self.sizes(&fields).into_iter()).0
    }

    /// `Map_string_int`
    fn named(&mut self, what: &str, of: &[TyId]) -> String {
        let mut name = String::from(what);
        for id in of {
            name.push('_');
            self.spell(*id, &mut name);
        }
        self.names.unique(names::plain(&name))
    }

    /// The name of a type in the names of others. It must not ask for layouts, because the type can be the one that is being made.
    fn spell(&self, id: TyId, out: &mut String) {
        let mut several = |what: &str, of: &[TyId]| {
            out.push_str(what);
            for id in of {
                out.push('_');
                self.spell(*id, out);
            }
        };
        match self.program.types.get(id) {
            Ty::Void | Ty::Never => out.push_str("void"),
            Ty::Bool => out.push_str("bool"),
            Ty::Char => out.push_str("char"),
            Ty::Str => out.push_str("string"),
            Ty::Color => out.push_str("Color"),
            Ty::Int(int) => out.push_str(int.name()),
            Ty::Float32 => out.push_str("float32"),
            Ty::Float => out.push_str("float"),
            Ty::Dim(dim) => out.push_str(dim.name()),
            Ty::View => out.push_str("View"),
            Ty::Optional(of) => several("Opt", &[*of]),
            Ty::Tuple(parts) => several("Tuple", parts),
            Ty::List(of) => several("List", &[*of]),
            Ty::Map(k, v) => several("Map", &[*k, *v]),
            Ty::Set(of) => several("Set", &[*of]),
            Ty::Func {
                is_async,
                params,
                ret,
            } => {
                let mut all = params.clone();
                all.push(*ret);
                several(if *is_async { "Async" } else { "Fn" }, &all);
            }
            Ty::Task(of) => several("Task", &[*of]),
            Ty::Struct(id, _) => out.push_str(self.program.structs[*id].name.as_str()),
            Ty::Enum(id, _) => out.push_str(self.program.enums[*id].name.as_str()),
            Ty::Refined(id) => out.push_str(self.program.refined[*id].name.as_str()),
            Ty::Opaque(id) => out.push_str(self.program.opaques[*id].name.as_str()),
            _ => out.push_str("nothing"),
        }
    }
}

/// `int32_t`, …
pub fn int_name(ty: IntTy) -> &'static str {
    match ty {
        IntTy::I8 => "int8_t",
        IntTy::I16 => "int16_t",
        IntTy::I32 => "int32_t",
        IntTy::I64 => "int64_t",
        IntTy::U8 => "uint8_t",
        IntTy::U16 => "uint16_t",
        IntTy::U32 => "uint32_t",
        IntTy::U64 => "uint64_t",
    }
}

/// `i32`, … as at the end of `mos_add_i32`.
pub fn int_suffix(ty: IntTy) -> &'static str {
    match ty {
        IntTy::I8 => "i8",
        IntTy::I16 => "i16",
        IntTy::I32 => "i32",
        IntTy::I64 => "i64",
        IntTy::U8 => "u8",
        IntTy::U16 => "u16",
        IntTy::U32 => "u32",
        IntTy::U64 => "u64",
    }
}

/// The short name of what is in the lanes, as in `mos_lanes16_u8`.
pub fn lane_suffix(repr: &Repr) -> &'static str {
    match repr {
        Repr::Bool => "b8",
        Repr::Int(ty) => int_suffix(*ty),
        _ => "f32",
    }
}

#[cfg(test)]
mod tests {
    use super::ordered;

    #[test]
    fn small_fields_go_into_gaps() {
        let order = |fields: &[(u32, u32)]| ordered(fields.iter().copied());
        // `{ bool, float, bool, float, bool }`
        let mixed = [(1, 1), (8, 8), (1, 1), (8, 8), (1, 1)];
        assert_eq!(order(&mixed), (vec![0, 2, 4, 1, 3], 24));
        // Nothing moves without a gap, and a field that is too large stays too.
        assert_eq!(order(&[(4, 4), (4, 4), (1, 1)]), (vec![0, 1, 2], 9));
        assert_eq!(
            order(&[(1, 1), (4, 4), (4, 4), (8, 8)]),
            (vec![0, 1, 2, 3], 24)
        );
        // `{ uint8, float, int, uint16 }`: both sides of the `int` in the gap are filled.
        assert_eq!(
            order(&[(1, 1), (8, 8), (4, 4), (2, 2)]),
            (vec![0, 3, 2, 1], 16)
        );
        assert_eq!(order(&[]), (vec![], 0));
    }

    #[test]
    fn the_compiler_of_c_puts_them_there() {
        // Any order that this gives has to be at least as small in C, which goes from field to field.
        let mut seed = 7_u32;
        for _ in 0..10_000 {
            let mut next = |below: u32| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (seed >> 16) % below
            };
            let fields: Vec<(u32, u32)> = (0..next(9))
                .map(|_| {
                    let align = 1 << next(4);
                    (align * (1 + next(3)), align)
                })
                .collect();
            let place = |order: &mut dyn Iterator<Item = usize>| {
                order.fold(0_u32, |end, i| {
                    end.next_multiple_of(fields[i].1) + fields[i].0
                })
            };
            let (order, end) = ordered(fields.iter().copied());
            assert!(place(&mut order.iter().copied()) <= end, "{fields:?}");
            assert!(end <= place(&mut (0..fields.len())), "{fields:?}");
            let mut all = order;
            all.sort_unstable();
            assert!(all.into_iter().eq(0..fields.len()));
        }
    }
}
