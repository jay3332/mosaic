//! Leaves the coloring of code out of a program whose texts in Markdown have none.
//!
//! What `Markdown` shows is read while the program runs, so nothing in its code says whether there will be a block of code with a language. But where all
//! texts that it can get stand in the program, as those of `markdown.files` do, it is known. Then the block of code of the library gets no language, and
//! the other passes take out what only the colors needed.
//!
//! A text can come through properties, constants, `let`s and fields of structs. For a field, it is each value that the program makes such a struct with,
//! whichever of them it is in the end. **Everything else can be any text.**

use std::collections::{HashMap, HashSet};

use mosaic_base::{BitSet, Idx, IndexVec};

use super::cells::open_comps;
use crate::{
    CellId, CellKind, Code, CompId, CompUse, Component, Const, EnumId, Expr, ExprKind, Func,
    FuncBody, JsonOp, Lang, Place, PlaceStep, Program, Provided, StructId, Ty, TyId, TypeTable,
    mono,
    visit::{Visitor, VisitorMut, read, write},
};

/// An expression, and the component whose cells it reads.
type Source = (Option<CompId>, Expr);

/// Gives the blocks of code no language if no text has one. Says whether it did.
pub(super) fn leave_out(program: &mut Program) -> bool {
    let mut structs = program.lang.structs.iter();
    let style = structs.find(|(name, _)| *name == Lang::MARKDOWN_STYLE);
    let Some(style) = style.map(|(_, id)| *id) else {
        return false;
    };
    if !has_only_plain_texts(program, style) {
        return false;
    }
    let all = &*program;
    let is_language = |name: &str, ty: &Ty| name == "language" && *ty == Ty::Str;
    let languages = all.comps.iter().map(|comp| prop(all, comp, is_language));
    let mut put = Put {
        languages: languages.collect(),
        did: false,
    };
    for id in program.comps.indices() {
        if gets_style(program, &program.comps[id], style) {
            let empty = mono::empty_component(&program.comps[id]);
            let mut comp = std::mem::replace(&mut program.comps[id], empty);
            put.component(&mut comp);
            program.comps[id] = comp;
        }
    }
    put.did
}

fn has_only_plain_texts(program: &Program, style: StructId) -> bool {
    // A test, an exploration and who uses a library give texts that nobody knows here.
    let is_open = program.app.is_none()
        || !program.tests.is_empty()
        || !program.explores.is_empty()
        || program.comps.iter().any(|comp| comp.exported);
    if is_open {
        return false;
    }
    let mut look = Look::new(program, style);
    read::walk_program(&mut look, program);
    if look.is_lost || look.blocks.is_empty() {
        return false;
    }
    let mut plain = Plain {
        look: &look,
        open: HashSet::new(),
    };
    let mut blocks = look.blocks.iter();
    blocks.all(|(comp, e)| plain.blocks(*comp, e))
}

/// The first property of a component with such a name and type.
fn prop(program: &Program, comp: &Component, is_it: impl Fn(&str, &Ty) -> bool) -> Option<CellId> {
    let mut cells = comp.props.iter().map(|prop| prop.cell);
    cells.find(|cell| {
        let cell = &comp.cells[*cell];
        is_it(cell.name.as_str(), program.types.get(cell.ty))
    })
}

fn gets_style(program: &Program, comp: &Component, style: StructId) -> bool {
    prop(program, comp, |_, ty| is_struct(ty, style)).is_some()
}

fn is_struct(ty: &Ty, wanted: StructId) -> bool {
    matches!(ty, Ty::Struct(id, _) if *id == wanted)
}

/// Whether a line begins a block of code with a language, or could: three signs with anything behind them.
fn may_have_language(text: &str) -> bool {
    text.lines().any(|line| {
        ["```", "~~~"].iter().any(|fence| {
            let behind = line.split_once(fence).map(|(_, behind)| behind);
            behind.is_some_and(|behind| {
                let sign = |c: char| fence.starts_with(c) || c.is_whitespace();
                !behind.trim_matches(sign).is_empty()
            })
        })
    })
}

/// What a program gives to its components and structs.
struct Look<'p> {
    program: &'p Program,
    style: StructId,
    /// Where the walk is.
    comp: Option<CompId>,
    next: usize,
    in_style: bool,
    /// What the properties of components get.
    given: HashMap<(CompId, CellId), Vec<Source>>,
    /// The texts in the fields of structs.
    fields: HashMap<(StructId, u32), Vec<Source>>,
    /// The numbers of fields with a text that some code sets. Of which struct isn't said there.
    set: HashSet<u32>,
    /// Types that come out of JSON.
    read: Vec<TyId>,
    /// Cells that a function writes.
    written: IndexVec<CompId, BitSet>,
    /// Components that get properties from outside.
    open: BitSet,
    /// The blocks that `Markdown` shows.
    blocks: Vec<Source>,
    /// The style is made in a place that isn't known here.
    is_lost: bool,
}

impl<'p> Look<'p> {
    fn new(program: &'p Program, style: StructId) -> Self {
        let mut written: IndexVec<CompId, BitSet> =
            program.comps.iter().map(|_| BitSet::new()).collect();
        for func in &program.funcs {
            if let Some((comp, _)) = func.owner {
                written[comp].union_with(&func.writes);
            }
        }
        let mut open = open_comps(program);
        for window in program.app.iter().flat_map(|app| &app.windows) {
            open.insert(window.comp.index());
        }
        Self {
            program,
            style,
            comp: None,
            next: 0,
            in_style: false,
            given: HashMap::new(),
            fields: HashMap::new(),
            set: HashSet::new(),
            read: Vec::new(),
            written,
            open,
            blocks: Vec::new(),
            is_lost: false,
        }
    }

    fn is_text(&self, ty: TyId) -> bool {
        matches!(self.program.types.get(ty), Ty::Str)
    }

    fn usage<'e>(&mut self, comp: CompId, values: impl Iterator<Item = (CellId, &'e Expr)>) {
        let values: Vec<_> = values.collect();
        let program = self.program;
        let of = &program.comps[comp];
        for prop in &of.props {
            if !self.is_text(of.cells[prop.cell].ty) {
                continue;
            }
            let given = values.iter().find(|(cell, _)| *cell == prop.cell);
            let source = match (given, &prop.default) {
                (Some((_, e)), _) => (self.comp, (*e).clone()),
                (None, Some(default)) => (Some(comp), default.expr.clone()),
                // Its parent computes it.
                (None, None) => {
                    let span = of.span;
                    (None, Expr::new(ExprKind::Error, TypeTable::STR, span))
                }
            };
            self.given
                .entry((comp, prop.cell))
                .or_default()
                .push(source);
        }
    }

    /// Whether a struct can be made by something that isn't in the program.
    fn comes_from_outside(&self, id: StructId) -> bool {
        let program = self.program;
        let has = |ty: TyId, deep: bool| has(program, ty, id, deep);
        self.read.iter().any(|ty| has(*ty, true))
            || program.funcs.iter().any(|func| {
                let is_extern = matches!(func.body, FuncBody::Extern(..));
                if !is_extern && !matches!(func.body, FuncBody::Intrinsic(_)) {
                    return false;
                }
                let params = func.locals.raw.iter().skip(func.captures as usize);
                let params = params.take(func.params as usize).map(|param| param.ty);
                let (mut gets, mut gives) = (false, has(func.ret, true));
                for ty in params {
                    match program.types.get(ty) {
                        Ty::Func { params, ret, .. } => {
                            gets |= has(*ret, false);
                            gives |= params.iter().any(|ty| has(*ty, true));
                        }
                        _ => gets |= has(ty, false),
                    }
                }
                gives && (is_extern || !gets)
            })
    }
}

/// Whether there can be such a struct in a value of a type, or, with `deep`, in what its functions take and give.
fn has(program: &Program, ty: TyId, wanted: StructId, deep: bool) -> bool {
    let (mut open, mut seen) = (vec![ty], HashSet::new());
    while let Some(ty) = open.pop() {
        if !seen.insert(ty) {
            continue;
        }
        match program.types.get(ty) {
            Ty::Struct(id, _) if *id == wanted => return true,
            Ty::Optional(of) | Ty::List(of) | Ty::Set(of) | Ty::Task(of) => open.push(*of),
            Ty::Map(key, value) => open.extend([*key, *value]),
            Ty::Tuple(parts) => open.extend(parts),
            Ty::Func { params, ret, .. } if deep => {
                open.extend(params);
                open.push(*ret);
            }
            Ty::Refined(id) => open.push(program.refined[*id].base),
            Ty::Struct(id, args) => {
                open.extend(args);
                open.extend(program.structs[*id].fields.iter().map(|field| field.ty));
            }
            Ty::Enum(id, args) => {
                open.extend(args);
                let parts = program.enums[*id]
                    .cases
                    .iter()
                    .flat_map(|case| &case.payload);
                open.extend(parts.map(|(_, ty)| *ty));
            }
            _ => {}
        }
    }
    false
}

impl Visitor for Look<'_> {
    fn func(&mut self, func: &Func) {
        self.comp = func.owner.map(|(comp, _)| comp);
        read::walk_func(self, func);
        self.comp = None;
    }

    fn component(&mut self, comp: &Component) {
        self.comp = Some(CompId::new(self.next));
        self.next += 1;
        read::walk_component(self, comp);
        self.comp = None;
    }

    fn comp_use(&mut self, usage: &CompUse) {
        let props = usage.props.iter();
        self.usage(usage.comp, props.map(|(cell, code)| (*cell, &code.expr)));
        let program = self.program;
        let of = &program.comps[usage.comp];
        let is_first = |comp: CompId| !gets_style(program, &program.comps[comp], self.style);
        let style = prop(program, of, |_, ty| is_struct(ty, self.style));
        if style.is_none() || !self.comp.is_none_or(is_first) {
            read::walk_comp_use(self, usage);
            return;
        }
        // This is `Markdown`.
        let blocks = prop(program, of, |name, _| name == "blocks");
        match usage.props.iter().find(|(cell, _)| Some(*cell) == blocks) {
            Some((_, code)) => {
                self.blocks.push((self.comp, code.expr.clone()));
                // What functions read isn't in the code.
                for cell in code.deps.iter() {
                    let cell = CellId::new(cell);
                    let ty = self.comp.map(|comp| program.comps[comp].cells[cell].ty);
                    let ty = ty.unwrap_or(TypeTable::ERROR);
                    let value = Expr::new(ExprKind::Cell(cell), ty, usage.span);
                    self.blocks.push((self.comp, value));
                }
            }
            None => self.is_lost = true,
        }
        let before = std::mem::replace(&mut self.in_style, true);
        read::walk_comp_use(self, usage);
        self.in_style = before;
    }

    fn provided(&mut self, provided: &Provided) {
        let props = provided.props.iter();
        self.usage(provided.comp, props.map(|(cell, code)| (*cell, &code.expr)));
        read::walk_provided(self, provided);
    }

    fn place(&mut self, place: &Place) {
        if let Some(PlaceStep::Field(at)) = place.path.last()
            && self.is_text(place.ty)
        {
            self.set.insert(*at);
        }
        read::walk_place(self, place);
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Struct(values) => {
                let program = self.program;
                let Ty::Struct(id, _) = program.types.get(e.ty) else {
                    self.is_lost = true;
                    return;
                };
                if *id == self.style && !self.in_style {
                    let own = self.comp.map(|comp| &program.comps[comp]);
                    self.is_lost |= !own.is_some_and(|own| gets_style(program, own, *id));
                }
                let fields = &program.structs[*id].fields;
                for ((value, field), at) in values.iter().zip(fields).zip(0..) {
                    if self.is_text(field.ty) {
                        let source = (self.comp, value.clone());
                        self.fields.entry((*id, at)).or_default().push(source);
                    }
                }
            }
            ExprKind::MakeService(comp, props) => {
                self.usage(*comp, props.iter().map(|(cell, e)| (*cell, e)));
            }
            ExprKind::Json(JsonOp::Decode, _) => self.read.push(e.ty),
            _ => {}
        }
        read::walk_expr(self, e);
    }
}

/// Finds out whether texts have no block of code with a language.
struct Plain<'a, 'p> {
    look: &'a Look<'p>,
    /// What was looked at already, or is being looked at. If one of them has a language, that ends everything.
    open: HashSet<Origin>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Origin {
    Cell(CompId, CellId),
    Field(StructId, u32),
}

impl Plain<'_, '_> {
    /// The same for what `Markdown` gives to its blocks: a call that reads its text, or the blocks themselves if the text was read already. The library has
    /// written it, so each text in it is one of the program or harmless.
    fn blocks(&mut self, comp: Option<CompId>, e: &Expr) -> bool {
        let mut inside = Inside {
            plain: self,
            comp,
            is_plain: true,
        };
        inside.expr(e);
        inside.is_plain
    }

    fn all(&mut self, sources: Option<&Vec<Source>>) -> bool {
        let mut sources = sources.into_iter().flatten();
        sources.all(|(comp, e)| self.text(*comp, e))
    }

    fn text(&mut self, comp: Option<CompId>, e: &Expr) -> bool {
        let program = self.look.program;
        match &e.kind {
            _ if e.ty == TypeTable::NEVER => true,
            // Such as a text with a condition.
            _ if !self.look.is_text(e.ty) => false,
            ExprKind::Const(Const::Str(text)) => !may_have_language(text.as_str()),
            ExprKind::If(_, then, Some(or_else)) => {
                self.text(comp, then) && self.text(comp, or_else)
            }
            ExprKind::Match(_, arms) => arms.iter().all(|arm| self.text(comp, &arm.body)),
            ExprKind::Block(_, Some(value)) => self.text(comp, value),
            ExprKind::Global(id) => self.text(None, &program.globals[*id].value.expr),
            ExprKind::Cell(id) => comp.is_some_and(|comp| self.cell(comp, *id)),
            ExprKind::Field(of, at) => match program.types.get(of.ty) {
                Ty::Struct(id, _) => self.field(*id, *at),
                _ => false,
            },
            _ => false,
        }
    }

    fn cell(&mut self, comp: CompId, id: CellId) -> bool {
        if !self.open.insert(Origin::Cell(comp, id)) {
            return true;
        }
        let look = self.look;
        if look.written[comp].contains(id.index()) {
            return false;
        }
        match &look.program.comps[comp].cells[id].kind {
            CellKind::State(code) | CellKind::Computed(code) | CellKind::Let(code) => {
                self.text(Some(comp), &code.expr)
            }
            CellKind::Prop => {
                !look.open.contains(comp.index()) && self.all(look.given.get(&(comp, id)))
            }
            _ => false,
        }
    }

    fn field(&mut self, id: StructId, at: u32) -> bool {
        if !self.open.insert(Origin::Field(id, at)) {
            return true;
        }
        let look = self.look;
        !look.set.contains(&at)
            && !look.comes_from_outside(id)
            && self.all(look.fields.get(&(id, at)))
    }
}

struct Inside<'a, 'b, 'p> {
    plain: &'a mut Plain<'b, 'p>,
    comp: Option<CompId>,
    is_plain: bool,
}

impl Visitor for Inside<'_, '_, '_> {
    fn expr(&mut self, e: &Expr) {
        let program = self.plain.look.program;
        let is_text = matches!(program.types.get(e.ty), Ty::Str);
        match &e.kind {
            ExprKind::Const(_) | ExprKind::Field(..) | ExprKind::Global(_) if is_text => {
                self.is_plain &= self.plain.text(self.comp, e);
            }
            ExprKind::Cell(_) if is_text => self.is_plain &= self.plain.text(self.comp, e),
            // Which pictures are shown, and nothing with a text in it.
            ExprKind::Cell(_) => {
                self.is_plain &= matches!(
                    program.types.get(e.ty),
                    Ty::Enum(id, _) if program.enums[*id].cases.iter().all(|case| case.payload.is_empty())
                );
            }
            ExprKind::Global(id) => self.expr(&program.globals[*id].value.expr),
            ExprKind::Variant(case, parts) => {
                let is_code = |id: EnumId| program.enums[id].cases[*case as usize].name == "code";
                let has_language = match program.types.get(e.ty) {
                    Ty::Enum(id, _) if is_code(*id) => parts.first().is_none_or(|language| {
                        !matches!(&language.kind, ExprKind::Const(Const::Str(name)) if name.as_str().is_empty())
                    }),
                    _ => false,
                };
                self.is_plain &= !has_language;
                read::walk_expr(self, e);
            }
            _ => read::walk_expr(self, e),
        }
    }
}

/// Puts the empty name of a language into what the library shows code with.
struct Put {
    languages: IndexVec<CompId, Option<CellId>>,
    did: bool,
}

impl VisitorMut for Put {
    fn comp_use(&mut self, usage: &mut CompUse) {
        let language = self.languages[usage.comp];
        for (cell, code) in &mut usage.props {
            if Some(*cell) == language {
                let none = ExprKind::Const(Const::Str("".into()));
                *code = Code::constant(Expr::new(none, code.expr.ty, code.expr.span));
                self.did = true;
            }
        }
        write::walk_comp_use(self, usage);
    }
}
