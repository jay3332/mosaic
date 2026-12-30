//! Walkers over every part of a program.
//!
//! [`Visitor`] reads and [`VisitorMut`] changes. Both come from one definition, so they always visit the same things in
//! the same order. Implement the methods you care about; each default goes on into the children, so call the matching
//! `walk_*` function (from [`read`] or [`mod@write`]) in an override to continue inside.
//!
//! Every mention of an id goes through a hook (`ty`, `local`, `cell`, `func`, …), which makes renumbering passes short:
//! override the hook and walk the program.
//!
//! ```
//! use mosaic_ir::{Expr, ExprKind, visit::{Visitor, read}};
//!
//! /// Counts calls.
//! struct Calls(usize);
//! impl Visitor for Calls {
//!     fn expr(&mut self, e: &Expr) {
//!         self.0 += usize::from(matches!(e.kind, ExprKind::Call(..)));
//!         read::walk_expr(self, e);
//!     }
//! }
//! ```

use mosaic_base::BitSet;

use crate::{
    Arm, Attr, Block, BlockId, Cell, CellId, CellKind, Code, CompId, CompKind, CompUse, Component,
    ContextId, Dimension, DimensionKind, Expr, ExprKind, ExternId, Func, FuncBody, FuncId,
    GenericParam, GlobalId, Handler, Iter, KernelId, LocalId, Node, Pattern, PatternVar, Place,
    PlaceRoot, PlaceStep, Program, Provided, RefinedId, Rule, ServiceId, Spec, Stmt, StmtKind,
    StyleCond, ThemeId, TokenId, TraitId, Ty, TyId, View,
};

macro_rules! visitor {
    ($(#[$meta:meta])* $module:ident, $Visitor:ident, [$($m:ident)?]) => {
        $(#[$meta])*
        pub mod $module {
            use super::*;

            /// A walk over a program. See the [module](super) for how to use it.
            #[allow(unused_variables)]
            pub trait $Visitor {
                // Ids

                /// A type, wherever one is mentioned.
                fn ty(&mut self, id: &$($m)? TyId) {}
                /// A local of the code or function being walked, where it is read, written or set.
                fn local(&mut self, id: &$($m)? LocalId) {}
                /// A cell of the component being walked, where it is read, written, set or listed.
                fn cell(&mut self, id: &$($m)? CellId) {}
                /// A set of cells of the component being walked: dependencies, reads and writes.
                fn cells(&mut self, set: &$($m)? BitSet) {}
                /// A cell of another component, such as a property being given a value. `comp` is that component's id before
                /// the [`Self::comp_id`] hook ran.
                fn foreign_cell(&mut self, comp: CompId, id: &$($m)? CellId) {}
                /// A block of the component being walked.
                fn block_id(&mut self, id: &$($m)? BlockId) {}
                /// A function. `args` are its type arguments where the IR has a place for them; they are not
                /// passed to [`Self::ty`] unless this calls [`walk_type_args`], as the default does.
                fn func_id(&mut self, id: &$($m)? FuncId, args: Option<&$($m)? Vec<TyId>>) {
                    walk_type_args(self, args);
                }
                /// A component. `args` as for [`Self::func_id`].
                fn comp_id(&mut self, id: &$($m)? CompId, args: Option<&$($m)? Vec<TyId>>) {
                    walk_type_args(self, args);
                }
                /// A constant.
                fn global_id(&mut self, id: &$($m)? GlobalId) {}
                /// A token.
                fn token_id(&mut self, id: &$($m)? TokenId) {}
                /// A theme.
                fn theme_id(&mut self, id: &$($m)? ThemeId) {}
                /// A refinement type mentioned outside of the type table.
                fn refined_id(&mut self, id: &$($m)? RefinedId) {}
                /// A service.
                fn service_id(&mut self, id: &$($m)? ServiceId) {}
                /// A context.
                fn context_id(&mut self, id: &$($m)? ContextId) {}
                /// A trait.
                fn trait_id(&mut self, id: &$($m)? TraitId) {}
                /// A kernel.
                fn kernel_id(&mut self, id: &$($m)? KernelId) {}
                /// A foreign function: its library and position there.
                fn extern_id(&mut self, id: &$($m)? ExternId, index: &$($m)? u32) {}

                // Code

                /// An expression with its own locals.
                fn code(&mut self, code: &$($m)? Code) { walk_code(self, code) }
                /// An expression.
                fn expr(&mut self, expr: &$($m)? Expr) { walk_expr(self, expr) }
                /// A statement.
                fn stmt(&mut self, stmt: &$($m)? Stmt) { walk_stmt(self, stmt) }
                /// A pattern.
                fn pattern(&mut self, pattern: &$($m)? Pattern) { walk_pattern(self, pattern) }
                /// A target of an assignment or of a call that changes its first argument.
                fn place(&mut self, place: &$($m)? Place) { walk_place(self, place) }

                // Views

                /// Called when the walk of a component enters code or views that can use the cells of `block` (and of
                /// the blocks around it), or only members when `None`.
                fn scope(&mut self, block: Option<BlockId>) {}
                /// A view block, after [`Self::scope`] was called for it.
                fn block(&mut self, block: &$($m)? Block) { walk_block(self, block) }
                /// A view in `block`.
                fn view(&mut self, block: BlockId, view: &$($m)? View) { walk_view(self, block, view) }
                /// A scene node in `block`.
                fn node(&mut self, block: BlockId, node: &$($m)? Node) { walk_node(self, block, node) }
                /// An instance of a component.
                fn comp_use(&mut self, usage: &$($m)? CompUse) { walk_comp_use(self, usage) }
                /// An instance of a service implementation.
                fn provided(&mut self, provided: &$($m)? Provided) { walk_provided(self, provided) }
                /// A property and its value.
                fn attr(&mut self, attr: &$($m)? Attr) { self.code(&$($m)? attr.value) }
                /// A `when` rule.
                fn rule(&mut self, rule: &$($m)? Rule) { walk_rule(self, rule) }
                /// The condition of a rule.
                fn style_cond(&mut self, cond: &$($m)? StyleCond) { walk_style_cond(self, cond) }
                /// An event handler.
                fn handler(&mut self, handler: &$($m)? Handler) {
                    self.func_id(&$($m)? handler.func, None);
                }

                // Declarations

                /// A cell.
                fn cell_decl(&mut self, cell: &$($m)? Cell) { walk_cell(self, cell) }
                /// A `spec`.
                fn spec(&mut self, spec: &$($m)? Spec) { walk_spec(self, spec) }
                /// A component.
                fn component(&mut self, comp: &$($m)? Component) { walk_component(self, comp) }
                /// A function.
                fn func(&mut self, func: &$($m)? Func) { walk_func(self, func) }
            }

            /// Visits type arguments.
            pub fn walk_type_args<V: $Visitor + ?Sized>(v: &mut V, args: Option<&$($m)? Vec<TyId>>) {
                if let Some(args) = args {
                    for ty in args { v.ty(ty) }
                }
            }

            /// Visits what is inside a code.
            pub fn walk_code<V: $Visitor + ?Sized>(v: &mut V, code: &$($m)? Code) {
                for local in &$($m)? code.locals.raw { v.ty(&$($m)? local.ty) }
                v.cells(&$($m)? code.deps);
                v.expr(&$($m)? code.expr);
            }

            /// Visits what is inside an expression, in evaluation order.
            pub fn walk_expr<V: $Visitor + ?Sized>(v: &mut V, e: &$($m)? Expr) {
                v.ty(&$($m)? e.ty);
                match &$($m)? e.kind {
                    ExprKind::Const(_) | ExprKind::None | ExprKind::SpecSelf | ExprKind::Error => {}
                    ExprKind::Local(id) => v.local(id),
                    ExprKind::Cell(id) | ExprKind::Reload(id) | ExprKind::Known(id) => v.cell(id),
                    ExprKind::Global(id) => v.global_id(id),
                    ExprKind::Token(id) => v.token_id(id),
                    ExprKind::Unary(_, a)
                    | ExprKind::Convert(_, a)
                    | ExprKind::Field(a, _)
                    | ExprKind::Some(a)
                    | ExprKind::Try { value: a, .. }
                    | ExprKind::Await(a)
                    | ExprKind::Spawn(a)
                    | ExprKind::Panic(a)
                    | ExprKind::Json(_, a)
                    | ExprKind::SpecAttr(a, _) => v.expr(a),
                    ExprKind::Binary(_, a, b) | ExprKind::And(a, b) | ExprKind::Or(a, b) => {
                        v.expr(a);
                        v.expr(b);
                    }
                    ExprKind::Struct(parts)
                    | ExprKind::Tuple(parts)
                    | ExprKind::Variant(_, parts)
                    | ExprKind::List(parts)
                    | ExprKind::Concat(parts)
                    | ExprKind::Emit(_, parts) => {
                        for part in parts { v.expr(part) }
                    }
                    ExprKind::Map(entries) => {
                        for (key, value) in entries {
                            v.expr(key);
                            v.expr(value);
                        }
                    }
                    ExprKind::Call(id, args, values) => {
                        v.func_id(id, Some(args));
                        for value in values { v.expr(value) }
                    }
                    ExprKind::CallMut(id, args, place, values) => {
                        v.func_id(id, Some(args));
                        v.place(place);
                        for value in values { v.expr(value) }
                    }
                    ExprKind::CallValue(callee, values) => {
                        v.expr(callee);
                        for value in values { v.expr(value) }
                    }
                    ExprKind::CallTrait { of, args, method: _, self_ty, type_args, values } => {
                        v.trait_id(of);
                        for ty in args { v.ty(ty) }
                        v.ty(self_ty);
                        for ty in type_args { v.ty(ty) }
                        for value in values { v.expr(value) }
                    }
                    ExprKind::CallService(id, _, values) => {
                        v.service_id(id);
                        for value in values { v.expr(value) }
                    }
                    ExprKind::ServiceCell(id, _) => v.service_id(id),
                    ExprKind::Closure(id, captures) | ExprKind::Background(id, captures) => {
                        v.func_id(id, None);
                        for value in captures { v.expr(value) }
                    }
                    ExprKind::Block(stmts, value) => {
                        for stmt in stmts { v.stmt(stmt) }
                        if let Some(value) = value { v.expr(value) }
                    }
                    ExprKind::If(cond, then, or_else) => {
                        v.expr(cond);
                        v.expr(then);
                        if let Some(or_else) = or_else { v.expr(or_else) }
                    }
                    ExprKind::Match(value, arms) => {
                        v.expr(value);
                        for Arm { pattern, guard, body } in arms {
                            v.pattern(pattern);
                            if let Some(guard) = guard { v.expr(guard) }
                            v.expr(body);
                        }
                    }
                    ExprKind::Is(value, pattern) => {
                        v.expr(value);
                        v.pattern(pattern);
                    }
                    ExprKind::CheckRefined(id, value) => {
                        v.refined_id(id);
                        v.expr(value);
                    }
                    ExprKind::ViewBlock(id) => v.block_id(id),
                    ExprKind::MakeView(usage) => v.comp_use(usage),
                    ExprKind::MakeService(id, props) => {
                        let comp = *id;
                        v.comp_id(id, None);
                        for (cell, value) in props {
                            v.foreign_cell(comp, cell);
                            v.expr(value);
                        }
                    }
                    ExprKind::Render(render) => {
                        let comp = render.comp;
                        v.comp_id(&$($m)? render.comp, None);
                        for (cell, value) in &$($m)? render.props {
                            v.foreign_cell(comp, cell);
                            v.expr(value);
                        }
                        for (id, value) in &$($m)? render.services {
                            v.service_id(id);
                            v.expr(value);
                        }
                        for (id, value) in &$($m)? render.contexts {
                            v.context_id(id);
                            v.expr(value);
                        }
                        if let Some((width, height)) = &$($m)? render.size {
                            v.expr(width);
                            v.expr(height);
                        }
                    }
                    ExprKind::Quantifier(q) => {
                        v.expr(&$($m)? q.domain);
                        for name in &$($m)? q.names { v.local(name) }
                        if let Some(filter) = &$($m)? q.filter { v.expr(filter) }
                        v.expr(&$($m)? q.body);
                    }
                    ExprKind::SpecCall(value, _, args) => {
                        v.expr(value);
                        for arg in args { v.expr(arg) }
                    }
                    ExprKind::SpecStateIs(value, cell, pattern) => {
                        v.expr(value);
                        v.cell(cell);
                        v.pattern(pattern);
                    }
                }
            }

            /// Visits what is inside a statement, in evaluation order.
            pub fn walk_stmt<V: $Visitor + ?Sized>(v: &mut V, s: &$($m)? Stmt) {
                match &$($m)? s.kind {
                    StmtKind::Let(local, value) => {
                        v.expr(value);
                        v.local(local);
                    }
                    StmtKind::LetPattern(pattern, value, or_else) => {
                        v.expr(value);
                        v.pattern(pattern);
                        if let Some(or_else) = or_else { v.expr(or_else) }
                    }
                    StmtKind::Assign(place, value) | StmtKind::AssignOp(_, place, value) => {
                        v.place(place);
                        v.expr(value);
                    }
                    StmtKind::Expr(e) | StmtKind::Defer(e) | StmtKind::Expect(e) => v.expr(e),
                    StmtKind::Return(value) => {
                        if let Some(value) = value { v.expr(value) }
                    }
                    StmtKind::Break | StmtKind::Continue => {}
                    StmtKind::While(cond, body) => {
                        v.expr(cond);
                        v.expr(body);
                    }
                    StmtKind::For { pattern, iter, body } => {
                        match iter {
                            Iter::Value(value) => v.expr(value),
                            Iter::Range { start, end, exclusive: _ } => {
                                v.expr(start);
                                v.expr(end);
                            }
                        }
                        v.pattern(pattern);
                        v.expr(body);
                    }
                }
            }

            /// Visits what is inside a pattern.
            pub fn walk_pattern<V: $Visitor + ?Sized>(v: &mut V, p: &$($m)? Pattern) {
                match p {
                    Pattern::Any | Pattern::Const(_) | Pattern::Range(..) | Pattern::None => {}
                    Pattern::Bind(PatternVar::Local(id)) => v.local(id),
                    Pattern::Bind(PatternVar::Cell(id)) => v.cell(id),
                    Pattern::Some(p) => v.pattern(p),
                    Pattern::Variant(_, ps) | Pattern::Tuple(ps) | Pattern::Or(ps) => {
                        for p in ps { v.pattern(p) }
                    }
                }
            }

            /// Visits what is inside a place.
            pub fn walk_place<V: $Visitor + ?Sized>(v: &mut V, p: &$($m)? Place) {
                match &$($m)? p.root {
                    PlaceRoot::Local(id) => v.local(id),
                    PlaceRoot::Cell(id) => v.cell(id),
                }
                v.ty(&$($m)? p.ty);
                for step in &$($m)? p.path {
                    match step {
                        PlaceStep::Field(_) => {}
                        PlaceStep::Index(e) | PlaceStep::Key(e) => v.expr(e),
                    }
                }
            }

            /// Visits the views of a block.
            pub fn walk_block<V: $Visitor + ?Sized>(v: &mut V, b: &$($m)? Block) {
                if let Some(parent) = &$($m)? b.parent { v.block_id(parent) }
                for cell in &$($m)? b.params { v.cell(cell) }
                for cell in &$($m)? b.lets { v.cell(cell) }
            }

            /// Visits what is inside a view.
            pub fn walk_view<V: $Visitor + ?Sized>(v: &mut V, block: BlockId, view: &$($m)? View) {
                match view {
                    View::Node(node) => v.node(block, node),
                    View::Comp(usage) => v.comp_use(usage),
                    View::If { cond, then, or_else, span: _ } => {
                        v.code(cond);
                        v.block_id(then);
                        if let Some(or_else) = or_else { v.block_id(or_else) }
                    }
                    View::Match { value, arms, span: _ } => {
                        v.code(value);
                        for arm in arms {
                            v.scope(Some(arm.body));
                            v.pattern(&$($m)? arm.pattern);
                            if let Some(guard) = &$($m)? arm.guard { v.code(guard) }
                            v.scope(Some(block));
                            v.block_id(&$($m)? arm.body);
                        }
                    }
                    View::For { iter, range: _, pattern, key, body, span: _ } => {
                        v.code(iter);
                        v.scope(Some(*body));
                        v.pattern(pattern);
                        if let Some(key) = key { v.code(key) }
                        v.scope(Some(block));
                        v.block_id(body);
                    }
                    View::Slot { value, span: _ } => v.code(value),
                    View::ProvideContext { context, value, body } => {
                        v.context_id(context);
                        v.code(value);
                        v.block_id(body);
                    }
                    View::ProvideService { service, value, body } => {
                        v.service_id(service);
                        v.provided(value);
                        v.block_id(body);
                    }
                }
            }

            /// Visits what is inside a node, and its children.
            pub fn walk_node<V: $Visitor + ?Sized>(v: &mut V, block: BlockId, n: &$($m)? Node) {
                if let Some(usage) = &$($m)? n.comp { v.comp_use(usage) }
                for attr in &$($m)? n.attrs { v.attr(attr) }
                for rule in &$($m)? n.rules { v.rule(rule) }
                for handler in &$($m)? n.handlers { v.handler(handler) }
                for gesture in &$($m)? n.gestures { v.comp_use(gesture) }
                for child in &$($m)? n.children { v.view(block, child) }
            }

            /// Visits what is inside an instance of a component.
            pub fn walk_comp_use<V: $Visitor + ?Sized>(v: &mut V, u: &$($m)? CompUse) {
                let comp = u.comp;
                v.comp_id(&$($m)? u.comp, Some(&$($m)? u.type_args));
                for (cell, value) in &$($m)? u.props {
                    v.foreign_cell(comp, cell);
                    v.code(value);
                }
                for handler in &$($m)? u.handlers { v.handler(handler) }
                for attr in &$($m)? u.outer { v.attr(attr) }
                for rule in &$($m)? u.outer_rules { v.rule(rule) }
                for handler in &$($m)? u.outer_handlers { v.handler(handler) }
                for gesture in &$($m)? u.outer_gestures { v.comp_use(gesture) }
            }

            /// Visits what is inside an instance of a service implementation.
            pub fn walk_provided<V: $Visitor + ?Sized>(v: &mut V, p: &$($m)? Provided) {
                let comp = p.comp;
                v.comp_id(&$($m)? p.comp, None);
                for (cell, value) in &$($m)? p.props {
                    v.foreign_cell(comp, cell);
                    v.code(value);
                }
            }

            /// Visits what is inside a rule.
            pub fn walk_rule<V: $Visitor + ?Sized>(v: &mut V, r: &$($m)? Rule) {
                v.style_cond(&$($m)? r.cond);
                for attr in &$($m)? r.attrs { v.attr(attr) }
            }

            /// Visits what is inside the condition of a rule.
            pub fn walk_style_cond<V: $Visitor + ?Sized>(v: &mut V, c: &$($m)? StyleCond) {
                match c {
                    StyleCond::Interaction(_)
                    | StyleCond::Dark
                    | StyleCond::ReducedMotion
                    | StyleCond::CanHover
                    | StyleCond::SelfWidth(..)
                    | StyleCond::WindowWidth(..) => {}
                    StyleCond::Code(code) => v.code(code),
                    StyleCond::Not(c) => v.style_cond(c),
                    StyleCond::All(cs) | StyleCond::Any(cs) => {
                        for c in cs { v.style_cond(c) }
                    }
                }
            }

            /// Visits what is inside a cell.
            pub fn walk_cell<V: $Visitor + ?Sized>(v: &mut V, c: &$($m)? Cell) {
                v.ty(&$($m)? c.ty);
                if let Some(block) = &$($m)? c.block { v.block_id(block) }
                match &$($m)? c.kind {
                    CellKind::State(code)
                    | CellKind::Computed(code)
                    | CellKind::Let(code) => v.code(code),
                    CellKind::Async { call, fallible: _, text } => {
                        v.code(call);
                        if let Some(text) = text {
                            for cell in &$($m)? text.inputs { v.cell(cell) }
                            v.cells(&$($m)? text.written);
                            v.cells(&$($m)? text.sources);
                        }
                    }
                    CellKind::LastValue(cell) => v.cell(cell),
                    CellKind::Context(id) => v.context_id(id),
                    CellKind::Service(id, _) => v.service_id(id),
                    CellKind::Prop
                    | CellKind::Item
                    | CellKind::Bound
                    | CellKind::SlotParam
                    | CellKind::SelfWidth
                    | CellKind::SelfHeight
                    | CellKind::SelfIs(_)
                    | CellKind::Environment(_) => {}
                }
            }

            /// Visits what is inside a spec.
            pub fn walk_spec<V: $Visitor + ?Sized>(v: &mut V, s: &$($m)? Spec) {
                for code in &$($m)? s.givens { v.code(code) }
                for code in &$($m)? s.asserts { v.code(code) }
                for (code, _) in &$($m)? s.budgets { v.code(code) }
            }

            /// Visits what is inside a component: cells, members, specs, then blocks with their views.
            pub fn walk_component<V: $Visitor + ?Sized>(v: &mut V, c: &$($m)? Component) {
                walk_generics(v, &$($m)? c.generics);
                for cell in &$($m)? c.cells.raw {
                    v.scope(cell.block);
                    v.cell_decl(cell);
                }
                v.scope(None);
                v.cells(&$($m)? c.kept);
                for prop in &$($m)? c.props {
                    v.cell(&$($m)? prop.cell);
                    if let Some(default) = &$($m)? prop.default { v.code(default) }
                }
                for event in &$($m)? c.events {
                    for (_, ty) in &$($m)? event.params { v.ty(ty) }
                }
                for service in &$($m)? c.consumes { v.service_id(service) }
                for (_, func) in &$($m)? c.funcs { v.func_id(func, None) }
                for watch in &$($m)? c.watches {
                    v.code(&$($m)? watch.value);
                    v.func_id(&$($m)? watch.func, None);
                }
                for func in &$($m)? c.mounts { v.func_id(func, None) }
                for (_, code) in &$($m)? c.page { v.code(code) }
                match &$($m)? c.kind {
                    CompKind::View | CompKind::Service | CompKind::Platform(_) => {}
                    CompKind::Gesture { phase, phases } => {
                        v.cell(phase);
                        for handlers in phases {
                            for handler in handlers { v.handler(handler) }
                        }
                    }
                    CompKind::Layout(func) | CompKind::Draw(func) => v.func_id(func, None),
                }
                if let Some(pixel) = &$($m)? c.pixel { v.func_id(&$($m)? pixel.func, None) }
                if let Some(implements) = &$($m)? c.implements {
                    v.service_id(&$($m)? implements.service);
                    for func in &$($m)? implements.methods { v.func_id(func, None) }
                    for cell in &$($m)? implements.cells { v.cell(cell) }
                }
                for spec in &$($m)? c.specs { v.spec(spec) }
                for (i, block) in (&$($m)? c.blocks.raw).into_iter().enumerate() {
                    let id = BlockId(i as u32);
                    v.scope(Some(id));
                    v.block(block);
                    for view in &$($m)? block.views { v.view(id, view) }
                }
                v.scope(None);
            }

            /// Visits the bounds of type parameters.
            pub fn walk_generics<V: $Visitor + ?Sized>(v: &mut V, generics: &$($m)? Vec<GenericParam>) {
                for param in generics {
                    for (of, args) in &$($m)? param.bounds {
                        v.trait_id(of);
                        for ty in args { v.ty(ty) }
                    }
                }
            }

            /// Visits what is inside a function.
            pub fn walk_func<V: $Visitor + ?Sized>(v: &mut V, f: &$($m)? Func) {
                if let Some((comp, block)) = &$($m)? f.owner {
                    v.comp_id(comp, None);
                    v.block_id(block);
                }
                walk_generics(v, &$($m)? f.generics);
                for local in &$($m)? f.locals.raw { v.ty(&$($m)? local.ty) }
                v.ty(&$($m)? f.ret);
                for default in &$($m)? f.defaults {
                    if let Some(default) = default { v.code(default) }
                }
                match &$($m)? f.body {
                    FuncBody::Expr(e) => v.expr(e),
                    FuncBody::Extern(id, index) => v.extern_id(id, index),
                    FuncBody::Kernel(id) => v.kernel_id(id),
                    FuncBody::Intrinsic(_) | FuncBody::None => {}
                }
                for service in &$($m)? f.needs { v.service_id(service) }
                v.cells(&$($m)? f.reads);
                v.cells(&$($m)? f.writes);
            }

            /// Visits the types directly inside a type.
            pub fn walk_ty<V: $Visitor + ?Sized>(v: &mut V, ty: &$($m)? Ty) {
                match ty {
                    Ty::Optional(t) | Ty::List(t) | Ty::Set(t) | Ty::Task(t) => v.ty(t),
                    Ty::Map(k, t) => {
                        v.ty(k);
                        v.ty(t);
                    }
                    Ty::Tuple(ts) | Ty::Struct(_, ts) | Ty::Enum(_, ts) => {
                        for t in ts { v.ty(t) }
                    }
                    Ty::Func { is_async: _, params, ret } => {
                        for t in params { v.ty(t) }
                        v.ty(ret);
                    }
                    Ty::Refined(id) => v.refined_id(id),
                    Ty::Service(service, comp) => {
                        v.service_id(service);
                        v.comp_id(comp, None);
                    }
                    Ty::Rendered(comp) | Ty::StateRef(comp) | Ty::TransitionRef(comp) => v.comp_id(comp, None),
                    Ty::Error | Ty::Never | Ty::Void | Ty::Bool | Ty::Char | Ty::Str | Ty::Color | Ty::Int(_)
                    | Ty::Float32 | Ty::Float | Ty::Dim(_) | Ty::View | Ty::ScenePart | Ty::Opaque(_)
                    | Ty::ViewRef | Ty::Param(..) | Ty::SelfTy | Ty::Infer(_) => {}
                }
            }

            /// Visits every declaration of a program except the type table itself.
            pub fn walk_program<V: $Visitor + ?Sized>(v: &mut V, p: &$($m)? Program) {
                for s in &$($m)? p.structs.raw {
                    walk_generics(v, &$($m)? s.generics);
                    for field in &$($m)? s.fields {
                        v.ty(&$($m)? field.ty);
                        if let Some(default) = &$($m)? field.default { v.code(default) }
                    }
                }
                for e in &$($m)? p.enums.raw {
                    walk_generics(v, &$($m)? e.generics);
                    for case in &$($m)? e.cases {
                        for (_, ty) in &$($m)? case.payload { v.ty(ty) }
                        for default in &$($m)? case.defaults {
                            if let Some(default) = default { v.code(default) }
                        }
                    }
                }
                for r in &$($m)? p.refined.raw {
                    v.ty(&$($m)? r.base);
                    v.func_id(&$($m)? r.condition, None);
                }
                for o in &$($m)? p.opaques.raw {
                    if let Some(close) = &$($m)? o.close { v.func_id(close, None) }
                    if let Some(cancel) = &$($m)? o.cancel { v.func_id(cancel, None) }
                }
                for t in &$($m)? p.traits.raw {
                    walk_generics(v, &$($m)? t.generics);
                    for func in &$($m)? t.methods { v.func_id(func, None) }
                }
                for i in &$($m)? p.impls {
                    v.trait_id(&$($m)? i.of);
                    for ty in &$($m)? i.args { v.ty(ty) }
                    walk_generics(v, &$($m)? i.generics);
                    v.ty(&$($m)? i.ty);
                    for func in &$($m)? i.methods { v.func_id(func, None) }
                }
                for g in &$($m)? p.globals.raw {
                    v.ty(&$($m)? g.ty);
                    v.code(&$($m)? g.value);
                }
                for func in &$($m)? p.funcs.raw { v.func(func) }
                for comp in &$($m)? p.comps.raw { v.component(comp) }
                for s in &$($m)? p.services.raw {
                    for func in &$($m)? s.methods { v.func_id(func, None) }
                    for (_, ty) in &$($m)? s.cells { v.ty(ty) }
                    if let Some(default) = &$($m)? s.default { v.comp_id(default, None) }
                }
                for c in &$($m)? p.contexts.raw {
                    v.ty(&$($m)? c.ty);
                    v.code(&$($m)? c.default);
                }
                for t in &$($m)? p.tokens.raw {
                    v.ty(&$($m)? t.ty);
                    if let Some(derived) = &$($m)? t.derived { v.expr(derived) }
                }
                for t in &$($m)? p.themes.raw {
                    for value in &$($m)? t.values.raw { v.expr(value) }
                }
                for e in &$($m)? p.externs.raw {
                    for func in &$($m)? e.funcs { v.func_id(&$($m)? func.func, None) }
                }
                for k in &$($m)? p.kernels.raw {
                    v.func_id(&$($m)? k.func, None);
                    v.func_id(&$($m)? k.reference, None);
                    for (_, func) in &$($m)? k.impls { v.func_id(func, None) }
                    if let Some(keep) = &$($m)? k.keep { v.func_id(keep, None) }
                }
                for t in &$($m)? p.tests {
                    v.func_id(&$($m)? t.func, None);
                    for (id, code) in &$($m)? t.services {
                        v.service_id(id);
                        v.code(code);
                    }
                    for (id, code) in &$($m)? t.contexts {
                        v.context_id(id);
                        v.code(code);
                    }
                }
                for x in &$($m)? p.explores {
                    let comp = x.comp;
                    v.comp_id(&$($m)? x.comp, None);
                    for d in &$($m)? x.vary { walk_dimension(v, comp, d) }
                    for d in &$($m)? x.across { walk_dimension(v, comp, d) }
                }
                if let Some(app) = &$($m)? p.app {
                    v.theme_id(&$($m)? app.theme);
                    v.theme_id(&$($m)? app.dark_theme);
                    v.theme_id(&$($m)? app.terminal_theme);
                    v.theme_id(&$($m)? app.terminal_dark_theme);
                    for w in &$($m)? app.windows {
                        v.comp_id(&$($m)? w.comp, None);
                        for (_, e) in &$($m)? w.args { v.expr(e) }
                    }
                    for route in &$($m)? app.routes {
                        if let Some(items) = &$($m)? route.items { v.global_id(items) }
                        v.comp_id(&$($m)? route.comp, None);
                    }
                    for file in &$($m)? app.files { v.global_id(&$($m)? file.content) }
                    if let Some(func) = &$($m)? app.own_answer { v.func_id(func, None) }
                    for (service, provided) in &$($m)? app.provides {
                        v.service_id(service);
                        v.provided(provided);
                    }
                    for (context, value) in &$($m)? app.contexts {
                        v.context_id(context);
                        v.code(value);
                    }
                    if let Some(func) = &$($m)? app.on_stop { v.func_id(func, None) }
                }
            }

            /// Visits a dimension of an exploration of `comp`.
            pub fn walk_dimension<V: $Visitor + ?Sized>(v: &mut V, comp: CompId, d: &$($m)? Dimension) {
                match &$($m)? d.what {
                    DimensionKind::Property(cell) => v.foreign_cell(comp, cell),
                    _ => {}
                }
                v.code(&$($m)? d.values);
            }
        }
    };
}

visitor! {
    /// Walkers that only read.
    read, Visitor, []
}
visitor! {
    /// Walkers that can change what they visit.
    write, VisitorMut, [mut]
}

pub use read::Visitor;
pub use write::VisitorMut;

/// Calls `f` for `expr` and everything inside it, outside first.
pub fn each_expr(expr: &Expr, f: &mut dyn FnMut(&Expr)) {
    struct Each<'a>(&'a mut dyn FnMut(&Expr));
    impl Visitor for Each<'_> {
        fn expr(&mut self, e: &Expr) {
            (self.0)(e);
            read::walk_expr(self, e);
        }
    }
    Each(f).expr(expr);
}

/// Calls `f` for `expr` and everything inside it, inside first.
pub fn each_expr_mut(expr: &mut Expr, f: &mut dyn FnMut(&mut Expr)) {
    struct Each<'a>(&'a mut dyn FnMut(&mut Expr));
    impl VisitorMut for Each<'_> {
        fn expr(&mut self, e: &mut Expr) {
            write::walk_expr(self, e);
            (self.0)(e);
        }
    }
    Each(f).expr(expr);
}

/// Calls `f` for every code of a component, with the block whose cells it can use, or `None` when it can only use
/// members. Code of functions is not included.
pub fn each_code(comp: &Component, f: &mut dyn FnMut(Option<BlockId>, &Code)) {
    struct Each<'a>(Option<BlockId>, &'a mut dyn FnMut(Option<BlockId>, &Code));
    impl Visitor for Each<'_> {
        fn scope(&mut self, block: Option<BlockId>) {
            self.0 = block;
        }
        fn code(&mut self, code: &Code) {
            (self.1)(self.0, code);
        }
    }
    Each(None, f).component(comp);
}

/// Like [`each_code`], but `f` can change the code.
pub fn each_code_mut(comp: &mut Component, f: &mut dyn FnMut(Option<BlockId>, &mut Code)) {
    struct Each<'a>(
        Option<BlockId>,
        &'a mut dyn FnMut(Option<BlockId>, &mut Code),
    );
    impl VisitorMut for Each<'_> {
        fn scope(&mut self, block: Option<BlockId>) {
            self.0 = block;
        }
        fn code(&mut self, code: &mut Code) {
            (self.1)(self.0, code);
        }
    }
    Each(None, f).component(comp);
}
