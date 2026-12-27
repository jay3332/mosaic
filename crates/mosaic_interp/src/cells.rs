//! Where cells are kept, and what types need which registers. Worked out once for a program.

use std::cell::RefCell;

use mosaic_base::{Idx, IndexVec};
use mosaic_ir::{
    BlockId, Cell, CellId, CellKind, Code, CompId, Dim, IntTy, Program, Ty, TyId, TypeTable,
    answers::Answers, style::Styles,
};

use crate::code::{Class, Repr};
use crate::compile;

/// Facts about a program that everything needs.
pub(crate) struct Facts {
    /// How values of each type are kept in registers.
    pub reprs: IndexVec<TyId, Repr>,
    /// Whether values of a type can hold functions or views, which are never identical to anything.
    pub opaque: IndexVec<TyId, bool>,
    /// Whether everything in a value of a type is equal to itself, so that values that share their memory are equal: neither functions and views
    /// nor numbers that can be NaN.
    pub equals_itself: IndexVec<TyId, bool>,
    /// For each component, where its cells are.
    pub places: IndexVec<CompId, IndexVec<CellId, CellPlace>>,
    /// For each component, how many cells an instance has, and an instance of each of its blocks. The root block has none of its own: its
    /// cells belong to the instance.
    pub sizes: IndexVec<CompId, (u16, IndexVec<BlockId, u16>)>,
    /// Functions that cells keep, if code calls some that read cells.
    pub answers: Option<Answers>,
    /// Whether functions such as `float.sin` run as Rust, which gives the same bits: for pixels, of which there are many. Otherwise the code
    /// of the library runs, because it says what the functions are.
    pub quick_math: bool,
    /// Whether code looks again at what the checker has proved.
    pub checks_proofs: bool,
    /// The styles of the views that were prepared so far.
    pub styles: RefCell<Styles>,
}

/// Where a cell is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct CellPlace {
    /// The block whose instances have it, or none for those of the component.
    pub block: Option<BlockId>,
    /// Which of the cells there.
    pub index: u16,
}

impl Facts {
    pub(crate) fn new(program: &Program) -> Self {
        let mut reprs = IndexVec::new();
        let mut opaque = IndexVec::new();
        let mut equals_itself = IndexVec::new();
        for (id, _) in program.types.iter() {
            reprs.push(repr(program, id));
            let is_function = |ty: &Ty| matches!(ty, Ty::Func { .. } | Ty::View);
            opaque.push(holds(program, id, is_function));
            // Lanes of floats are opaque types.
            let can_be_nan = |ty: &Ty| match ty {
                Ty::Float | Ty::Float32 | Ty::Opaque(_) => true,
                Ty::Dim(dim) => *dim != Dim::Bytes,
                other => is_function(other),
            };
            equals_itself.push(!holds(program, id, can_be_nan));
        }
        let mut places = IndexVec::new();
        let mut sizes = IndexVec::new();
        for comp in &program.comps {
            let mut own = 0;
            let mut blocks: IndexVec<BlockId, u16> = comp.blocks.iter().map(|_| 0).collect();
            places.push(
                comp.cells
                    .iter()
                    .map(|cell| {
                        let block = home(cell);
                        let count = block.map_or(&mut own, |b| &mut blocks[b]);
                        *count += 1;
                        CellPlace {
                            block,
                            index: *count - 1,
                        }
                    })
                    .collect(),
            );
            sizes.push((own, blocks));
        }
        Self {
            reprs,
            opaque,
            equals_itself,
            places,
            sizes,
            answers: Answers::in_program(program),
            quick_math: false,
            checks_proofs: false,
            styles: RefCell::new(Styles::new(program)),
        }
    }

    pub(crate) fn repr(&self, ty: TyId) -> Repr {
        self.reprs[ty]
    }

    /// The default of a property, if it has to be computed: it follows what it uses.
    pub(crate) fn changing_default<'p>(
        &self,
        program: &'p Program,
        comp: CompId,
        cell: CellId,
    ) -> Option<&'p Code> {
        let prop = program.comps[comp].props.iter().find(|p| p.cell == cell)?;
        prop.default
            .as_ref()
            .filter(|code| compile::constant::value(program, &code.expr).is_none())
    }

    /// Whether the value of a cell is simply there, and nothing has to be done to read it.
    pub(crate) fn is_plain(&self, program: &Program, comp: CompId, cell: CellId) -> bool {
        match &program.comps[comp].cells[cell].kind {
            CellKind::Prop => self.changing_default(program, comp, cell).is_none(),
            CellKind::State(_)
            | CellKind::Async { .. }
            | CellKind::LastValue(_)
            | CellKind::Item
            | CellKind::Bound
            | CellKind::SlotParam => true,
            CellKind::Computed(_)
            | CellKind::Let(_)
            | CellKind::Context(_)
            | CellKind::Service(..)
            | CellKind::SelfWidth
            | CellKind::SelfHeight
            | CellKind::SelfIs(_)
            | CellKind::Environment(_) => false,
        }
    }
}

fn home(cell: &Cell) -> Option<BlockId> {
    cell.block.filter(|b| b.index() != 0)
}

/// How many blocks `to` is outside of `from`.
pub(crate) fn hops(program: &Program, comp: CompId, from: BlockId, to: Option<BlockId>) -> u8 {
    let to = to.filter(|b| b.index() != 0);
    let (mut at, mut count) = (Some(from).filter(|b| b.index() != 0), 0u8);
    while at != to {
        at = at
            .and_then(|b| program.comps[comp].blocks[b].parent)
            .filter(|b| b.index() != 0);
        count = count
            .checked_add(1)
            .expect("fewer than 256 blocks inside each other");
    }
    count
}

/// The type below refinements.
pub(crate) fn underlying(program: &Program, mut ty: TyId) -> TyId {
    while let Ty::Refined(id) = program.types.get(ty) {
        ty = program.refined[*id].base;
    }
    ty
}

fn repr(program: &Program, ty: TyId) -> Repr {
    let class = match program.types.get(ty) {
        Ty::Void | Ty::Never => return Repr::Void,
        Ty::Bool => Class::Bool,
        Ty::Int(IntTy::U64) => Class::UInt64,
        Ty::Int(_) | Ty::Dim(Dim::Bytes) => Class::Int,
        Ty::Float | Ty::Float32 | Ty::Dim(_) => Class::Float,
        Ty::Char => Class::Char,
        Ty::Color => Class::Color,
        Ty::Enum(id, _)
            if program.enums[*id]
                .cases
                .iter()
                .all(|c| c.payload.is_empty()) =>
        {
            Class::Case
        }
        Ty::Refined(_) => return repr(program, underlying(program, ty)),
        _ => return Repr::Value,
    };
    Repr::Number(class)
}

/// Whether there can be something of such a type inside.
pub(crate) fn holds(program: &Program, ty: TyId, wanted: impl Fn(&Ty) -> bool) -> bool {
    let (mut seen, mut todo) = (vec![ty], vec![ty]);
    let mut add = |todo: &mut Vec<TyId>, ty: TyId| {
        if !seen.contains(&ty) {
            seen.push(ty);
            todo.push(ty);
        }
    };
    while let Some(ty) = todo.pop() {
        match program.types.get(ty) {
            ty if wanted(ty) => return true,
            Ty::Refined(id) => add(&mut todo, program.refined[*id].base),
            Ty::Optional(a) | Ty::List(a) | Ty::Set(a) => add(&mut todo, *a),
            Ty::Map(a, b) => [a, b].iter().for_each(|t| add(&mut todo, **t)),
            Ty::Tuple(parts) => parts.iter().for_each(|t| add(&mut todo, *t)),
            Ty::Struct(id, _) => {
                program.structs[*id]
                    .fields
                    .iter()
                    .for_each(|f| add(&mut todo, f.ty));
            }
            Ty::Enum(id, _) => program.enums[*id]
                .cases
                .iter()
                .flat_map(|c| &c.payload)
                .for_each(|(_, t)| add(&mut todo, *t)),
            _ => {}
        }
    }
    false
}

/// Whether an optional of this type needs [`Value::Some`](crate::Value::Some) for some of its values.
pub(crate) fn can_be_none(program: &Program, ty: TyId) -> bool {
    ty != TypeTable::NEVER && matches!(program.types.get(underlying(program, ty)), Ty::Optional(_))
}
