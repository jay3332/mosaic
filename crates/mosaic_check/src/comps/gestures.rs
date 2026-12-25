//! What gestures look like from outside.

use mosaic_base::Symbol;
use mosaic_ir::{Cell, CellId, CellKind, Code, CompKind, Const, Expr, ExprKind, TypeTable};
use mosaic_syntax::ast;

use super::signature::view_sig;
use super::{CellInfo, Sort, ViewSig, ViewTarget, Written};
use crate::checker::Checker;
use crate::decl::{Def, ModuleId, OtherId, TypeParams};
use crate::index::DefinitionId;
use crate::members::Env;

impl<'a> Checker<'a> {
    /// Resolves the parameters and members of a gesture, and adds a state for the phase that it is in.
    pub(super) fn gesture_signature(
        &mut self,
        id: OtherId,
        ast: &'a ast::Gesture,
        module: ModuleId,
        def: DefinitionId,
    ) -> ViewSig {
        let kind = CompKind::Gesture {
            phase: CellId(u32::MAX),
            phases: Vec::new(),
        };
        let (env, names) = (Env::module(module), TypeParams::from([]));
        let comp = self.new_comp(ast.name, module, Sort::Gesture(id), kind, env, names);
        self.comps[comp].def = Some(def);
        self.program.comps[comp].exported = self.is_exported(module, ast.name.name, Def::Other(id));
        let written = ast.members.iter().map(|member| Written {
            member,
            module,
            quiet: false,
        });
        self.comps[comp].written = written.collect();
        let declared = self.declare_members(comp, &ast.params, def);
        // It comes last, so that a member with the same name is found before it.
        let span = ast.name.span;
        let first = Expr::new(ExprKind::Const(Const::Int(0)), TypeTable::INT, span);
        let cell = Cell {
            name: Symbol::new("phase"),
            ty: TypeTable::INT,
            kind: CellKind::State(Code::constant(first)),
            block: None,
            span,
        };
        let phase = self.new_cell(comp, cell, CellInfo::done(module));
        self.program.comps[comp].kind = CompKind::Gesture {
            phase,
            phases: Vec::new(),
        };
        ViewSig {
            sig: view_sig(ast.name.name, Vec::new(), declared.params),
            prop_defs: declared.prop_defs,
            cells: declared.cells,
            events: declared.events,
            def,
            target: ViewTarget::Gesture(comp),
        }
    }
}
