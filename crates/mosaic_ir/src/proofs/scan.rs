//! A first look at a program: who can give values to what, how large functions are, and which ones call each other.

use mosaic_base::{BitSet, Idx};

use crate::{
    BinaryOp, CellId, CellKind, CompId, CompKind, Component, Expr, ExprKind, Func, FuncBody,
    FuncId, Handler, HandlerEvent, JsonOp, Pattern, PatternVar, Program, Spec, Ty, TyId,
    effects::components,
    visit::{Visitor, each_expr, read},
};

/// How much an expression is to go through.
pub(super) fn size(e: &Expr) -> u32 {
    let mut count = 0;
    each_expr(e, &mut |_| count += 1);
    count
}

/// Functions that a function written in Mosaic calls directly.
fn calls(f: &Func) -> Vec<usize> {
    let mut out = Vec::new();
    if let FuncBody::Expr(e) = &f.body {
        each_expr(e, &mut |e| {
            if let ExprKind::Call(func, ..) | ExprKind::CallMut(func, ..) = &e.kind {
                out.push(func.index());
            }
        });
        out.sort_unstable();
        out.dedup();
    }
    out
}

/// Functions in groups that call each other, each group after the ones it calls.
pub(super) fn groups(program: &Program) -> Vec<Vec<FuncId>> {
    let edges: Vec<Vec<usize>> = program.funcs.iter().map(calls).collect();
    let groups = components(&edges, |to| *to).into_iter();
    groups
        .map(|group| group.into_iter().map(|i| FuncId(i as u32)).collect())
        .collect()
}

pub(super) fn is_recursive(program: &Program, group: &[FuncId]) -> bool {
    match group {
        [one] => calls(&program.funcs[*one]).contains(&one.index()),
        _ => true,
    }
}

/// Types whose values can be made by something else than the code that is looked at.
pub(super) struct OpenTypes {
    pub structs: Vec<bool>,
    pub enums: Vec<bool>,
}

/// Who can give values to functions, cells and types.
pub(super) struct Scan<'p> {
    program: &'p Program,
    /// Functions that get arguments from elsewhere than calls that are looked at.
    pub open_funcs: Vec<bool>,
    /// Functions that are made with captures in code that isn't looked at.
    pub open_captures: Vec<bool>,
    /// Components whose instances aren't all made by code that is looked at.
    open_comps: Vec<bool>,
    /// The component being looked at, and cells that are names in patterns of its views.
    comp: CompId,
    named: Vec<BitSet>,
    types: OpenTypes,
    seen_types: Vec<bool>,
    /// By function: how often it is mentioned, and how many of those are direct calls, or only for tools.
    mentions: Vec<u32>,
    calls: Vec<u32>,
    listed: Vec<u32>,
    /// In code that isn't looked at.
    is_outside: bool,
}

impl<'p> Scan<'p> {
    pub fn of(program: &'p Program) -> Self {
        let funcs = program.funcs.len();
        let mut scan = Self {
            program,
            open_funcs: vec![false; funcs],
            open_captures: vec![false; funcs],
            open_comps: program.comps.iter().map(|c| c.exported).collect(),
            comp: CompId(0),
            named: vec![BitSet::new(); program.comps.len()],
            types: OpenTypes {
                structs: vec![false; program.structs.len()],
                enums: vec![false; program.enums.len()],
            },
            seen_types: vec![false; program.types.len()],
            mentions: vec![0; funcs],
            calls: vec![0; funcs],
            listed: vec![0; funcs],
            is_outside: false,
        };
        scan.walk();
        for (i, f) in program.funcs.iter().enumerate() {
            let is_known = scan.calls[i] > 0 && scan.calls[i] + scan.listed[i] == scan.mentions[i];
            scan.open_funcs[i] |= !is_known;
            if scan.mentions[i] == scan.listed[i] {
                // It is there for someone from outside, with values of their own.
                params(f).for_each(|ty| scan.open_type(ty));
            }
        }
        for (i, comp) in program.comps.iter().enumerate() {
            if scan.open_comps[i] {
                let props = comp.props.iter().map(|prop| comp.cells[prop.cell].ty);
                props.for_each(|ty| scan.open_type(ty));
            }
        }
        scan
    }

    pub fn open_types(&self) -> &OpenTypes {
        &self.types
    }

    /// Whether something else than code that is looked at can store something in a cell.
    pub fn is_open_cell(&self, comp: CompId, cell: CellId) -> bool {
        let decl = &self.program.comps[comp];
        if let CompKind::Gesture { phase, .. } = &decl.kind
            && *phase == cell
        {
            return true;
        }
        match decl.cells[cell].kind {
            CellKind::Prop => self.open_comps[comp.index()],
            CellKind::State(_) | CellKind::Computed(_) | CellKind::Let(_) => false,
            CellKind::Item | CellKind::Bound => !self.named[comp.index()].contains(cell.index()),
            _ => true,
        }
    }

    fn walk(&mut self) {
        let program = self.program;
        program.funcs.iter().for_each(|f| self.func(f));
        for (id, comp) in program.comps.iter_enumerated() {
            self.comp = id;
            self.component(comp);
        }
        for s in &program.structs {
            s.fields
                .iter()
                .filter_map(|f| f.default.as_ref())
                .for_each(|code| self.code(code));
        }
        for case in program.enums.iter().flat_map(|e| &e.cases) {
            (case.defaults.iter().flatten()).for_each(|code| self.code(code));
        }
        program.contexts.iter().for_each(|c| self.code(&c.default));
        program.globals.iter().for_each(|g| self.code(&g.value));
        for (_, provided) in program.app.iter().flat_map(|app| &app.provides) {
            self.provided(provided);
        }
        for (_, value) in program.app.iter().flat_map(|app| &app.contexts) {
            self.code(value);
        }

        // Functions that something else calls.
        let mut open = Vec::new();
        open.extend(program.refined.iter().map(|r| r.condition));
        open.extend(program.opaques.iter().filter_map(|o| o.close));
        open.extend(program.opaques.iter().filter_map(|o| o.cancel));
        open.extend(program.traits.iter().flat_map(|t| &t.methods));
        open.extend(program.impls.iter().flat_map(|i| &i.methods));
        open.extend(program.services.iter().flat_map(|s| &s.methods));
        open.extend(
            program
                .externs
                .iter()
                .flat_map(|e| &e.funcs)
                .map(|f| f.func),
        );
        for k in &program.kernels {
            open.extend([k.func, k.reference]);
            open.extend(k.impls.iter().map(|(_, func)| func));
            open.extend(k.keep);
        }
        for test in &program.tests {
            open.push(test.func);
            params(&program.funcs[test.func]).for_each(|ty| self.open_type(ty));
        }
        open.extend(program.app.iter().filter_map(|app| app.on_stop));
        for func in open {
            self.open_funcs[func.index()] = true;
        }

        // Code that isn't looked at.
        self.is_outside = true;
        program
            .tokens
            .iter()
            .filter_map(|t| t.derived.as_ref())
            .for_each(|e| self.expr(e));
        program
            .themes
            .iter()
            .flat_map(|t| &t.values)
            .for_each(|e| self.expr(e));
        for test in &program.tests {
            test.services.iter().for_each(|(_, code)| self.code(code));
            test.contexts.iter().for_each(|(_, code)| self.code(code));
        }
        for x in &program.explores {
            self.open_comps[x.comp.index()] = true;
            for d in x.vary.iter().chain(&x.across) {
                self.code(&d.values);
            }
        }
        if let Some(app) = &program.app {
            for window in &app.windows {
                self.open_comps[window.comp.index()] = true;
                window.args.iter().for_each(|(_, e)| self.expr(e));
            }
            for route in &app.routes {
                self.open_comps[route.comp.index()] = true;
            }
        }
        self.is_outside = false;

        self.open_types_from_outside();
    }

    fn open_types_from_outside(&mut self) {
        let program = self.program;
        let mut open: Vec<TyId> = Vec::new();
        for f in &program.funcs {
            let is_ours = match &f.body {
                FuncBody::Expr(_) => true,
                // What these give was given to them.
                FuncBody::Intrinsic(name) => {
                    let name = crate::intrinsics::normalized(name.as_str());
                    let mut ours = ["list.", "map.", "set."].iter();
                    ours.any(|p| name.starts_with(p))
                        || matches!(name.as_str(), "encode" | "json.encode" | "print" | "panic")
                }
                _ => false,
            };
            if !is_ours {
                open.extend(params(f));
                open.push(f.ret);
            }
        }
        for s in &program.services {
            open.extend(s.cells.iter().map(|(_, ty)| ty));
            for func in &s.methods {
                open.extend(params(&program.funcs[*func]));
                open.push(program.funcs[*func].ret);
            }
        }
        open.extend(program.tokens.iter().map(|t| t.ty));
        open.extend(program.contexts.iter().map(|c| c.ty));
        for comp in &program.comps {
            match &comp.kind {
                CompKind::Layout(func) | CompKind::Draw(func) => {
                    open.extend(params(&program.funcs[*func]));
                    if let Some(pixel) = &comp.pixel {
                        open.extend(params(&program.funcs[pixel.func]));
                    }
                }
                CompKind::Platform(_) => {
                    let events = comp.events.iter().flat_map(|event| &event.params);
                    open.extend(events.map(|(_, ty)| ty));
                }
                _ => {}
            }
            for cell in &comp.cells {
                match &cell.kind {
                    CellKind::Environment(_) => open.push(cell.ty),
                    // The runtime makes the value around the result, which comes from the program.
                    CellKind::Async { .. } => {
                        if let Ty::Enum(id, _) = program.types.get(cell.ty) {
                            self.types.enums[id.index()] = true;
                        }
                    }
                    _ => {}
                }
            }
        }
        open.into_iter().for_each(|ty| self.open_type(ty));
        for (_, id) in &program.lang.structs {
            self.open_struct(id.index());
        }
        for (_, id) in &program.lang.enums {
            self.open_enum(id.index());
        }
    }

    /// Values of this type, with all that is in them, can come from anywhere.
    fn open_type(&mut self, ty: TyId) {
        if std::mem::replace(&mut self.seen_types[ty.index()], true) {
            return;
        }
        let program = self.program;
        match program.types.get(ty) {
            Ty::Optional(t) | Ty::List(t) | Ty::Set(t) | Ty::Task(t) => self.open_type(*t),
            Ty::Map(k, t) => {
                self.open_type(*k);
                self.open_type(*t);
            }
            Ty::Tuple(ts) => ts.iter().for_each(|t| self.open_type(*t)),
            Ty::Func { params, ret, .. } => {
                params.iter().for_each(|t| self.open_type(*t));
                self.open_type(*ret);
            }
            Ty::Refined(id) => self.open_type(program.refined[*id].base),
            Ty::Struct(id, _) => self.open_struct(id.index()),
            Ty::Enum(id, _) => self.open_enum(id.index()),
            _ => {}
        }
    }

    fn open_struct(&mut self, at: usize) {
        if !std::mem::replace(&mut self.types.structs[at], true) {
            let fields = self.program.structs.raw[at].fields.iter();
            fields.for_each(|f| self.open_type(f.ty));
        }
    }

    fn open_enum(&mut self, at: usize) {
        // Opened for its cases alone, what is in them can still be unseen.
        self.types.enums[at] = true;
        let cases = self.program.enums.raw[at].cases.iter();
        cases
            .flat_map(|c| &c.payload)
            .for_each(|(_, ty)| self.open_type(*ty));
    }
}

fn params(f: &Func) -> impl Iterator<Item = TyId> + '_ {
    f.locals
        .iter()
        .take((f.captures + f.params) as usize)
        .map(|l| l.ty)
}

impl Visitor for Scan<'_> {
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.mentions[id.index()] += 1;
        self.open_funcs[id.index()] |= self.is_outside;
    }

    fn comp_id(&mut self, id: &CompId, _: Option<&Vec<TyId>>) {
        self.open_comps[id.index()] |= self.is_outside;
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Call(func, _, args) => {
                let f = &self.program.funcs[*func];
                self.calls[func.index()] += u32::from(args.len() >= f.params as usize);
            }
            ExprKind::CallMut(func, _, _, args) => {
                let f = &self.program.funcs[*func];
                self.calls[func.index()] += u32::from(args.len() + 1 >= f.params as usize);
            }
            ExprKind::Closure(func, _) | ExprKind::Background(func, _) if self.is_outside => {
                self.open_captures[func.index()] = true;
                let f = &self.program.funcs[*func];
                params(f).for_each(|ty| self.open_type(ty));
            }
            ExprKind::Struct(_) | ExprKind::Variant(..) if self.is_outside => self.open_type(e.ty),
            ExprKind::Json(JsonOp::Decode, _) => self.open_type(e.ty),
            _ => {}
        }
        read::walk_expr(self, e);
    }

    fn pattern(&mut self, pattern: &Pattern) {
        // Views are the only ones that have cells in patterns.
        if let Pattern::Bind(PatternVar::Cell(cell)) = pattern {
            self.named[self.comp.index()].insert(cell.index());
        }
        read::walk_pattern(self, pattern);
    }

    fn handler(&mut self, handler: &Handler) {
        self.func_id(&handler.func, None);
        if matches!(handler.event, HandlerEvent::Scene(_)) {
            let f = &self.program.funcs[handler.func];
            params(f).for_each(|ty| self.open_type(ty));
        }
    }

    fn component(&mut self, comp: &Component) {
        for (_, func) in &comp.funcs {
            self.listed[func.index()] += 1;
        }
        read::walk_component(self, comp);
    }

    fn spec(&mut self, spec: &Spec) {
        let was_outside = std::mem::replace(&mut self.is_outside, true);
        read::walk_spec(self, spec);
        self.is_outside = was_outside;
    }
}

impl BinaryOp {
    /// Whether it gives a `bool`.
    pub(super) const fn compares(self) -> bool {
        matches!(
            self,
            Self::Eq | Self::Ne | Self::Lt | Self::Le | Self::Gt | Self::Ge
        )
    }
}
