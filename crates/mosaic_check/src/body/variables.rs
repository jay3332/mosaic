//! Names that code gives to values, and the locals and cells that hold those.

use mosaic_base::{Diagnostic, Edit, FixStatus, Span, Symbol};
use mosaic_ir::{CellId, Expr, ExprKind, Local, LocalId, PatternVar, TyId};
use mosaic_syntax::ast;

use super::{Body, LocalName, VarId, VarKind, Variable};
use crate::index::{DefinitionId, DefinitionKind, Meaning};

impl<'a> Body<'_, 'a> {
    /// A local without a name.
    pub(super) fn temporary(&mut self, ty: TyId, span: Span) -> LocalId {
        let frame = self.frame();
        frame.vars.push(None);
        frame.locals.push(Local {
            name: Symbol::EMPTY,
            ty,
            mutable: false,
            span,
        })
    }

    /// Introduces a name for a value in the innermost block. In a pattern of a view, it is a cell.
    pub(super) fn bind_name(
        &mut self,
        name: ast::Ident,
        ty: TyId,
        kind: VarKind,
    ) -> (VarId, PatternVar) {
        let Some(block) = self.binding else {
            let (var, local) = self.declare(name, ty, kind);
            return (var, PatternVar::Local(local));
        };
        let cell = self.new_bound(block, name, ty);
        (self.declare_cell(name, ty, cell), PatternVar::Cell(cell))
    }

    /// Introduces a name for a cell in the innermost block.
    pub(super) fn declare_cell(&mut self, name: ast::Ident, ty: TyId, cell: CellId) -> VarId {
        self.c.check_reserved(name);
        self.check_duplicate(
            name,
            "views are made again whenever something changes, so a name stands for one thing",
        );
        let kind = DefinitionKind::Let;
        let def = self.c.index.define(name.name, kind, name.span, None, None);
        self.c.index.definitions[def].meaning = Meaning::Type(ty);
        let var = self.vars.push(Variable {
            name: name.name,
            span: name.span,
            def,
            // Without a function around it, the name is only read by functions inside of its block.
            frame: self.frames.len().wrapping_sub(1),
            local: LocalId(u32::MAX),
            cell: Some(cell),
            ty,
            kind: VarKind::Let,
            used: false,
            mentions: Vec::new(),
            instead: None,
            like_case: false,
            like_constant: false,
            opened: false,
            item_of: None,
            start: None,
            copy_of: None,
        });
        self.names.push((name.name, LocalName::Var(var)));
        self.track(var);
        var
    }

    /// Introduces a name for a value in the innermost block.
    pub(super) fn declare(
        &mut self,
        name: ast::Ident,
        ty: TyId,
        kind: VarKind,
    ) -> (VarId, LocalId) {
        let what = match kind {
            VarKind::Var => DefinitionKind::Var,
            VarKind::Param
            | VarKind::LentParam
            | VarKind::LambdaParam
            | VarKind::SelfValue
            | VarKind::MutableSelf => DefinitionKind::Param,
            VarKind::Let | VarKind::Pattern => DefinitionKind::Let,
        };
        let is_self = matches!(kind, VarKind::SelfValue | VarKind::MutableSelf);
        if !is_self && !matches!(kind, VarKind::Param | VarKind::LentParam) {
            self.c.check_reserved(name);
            self.check_duplicate(
                name,
                match kind {
                    VarKind::LambdaParam => "",
                    _ => "a `var` can get a new value: leave out the `let`",
                },
            );
        }
        let def = if is_self {
            DefinitionId(u32::MAX)
        } else {
            let def = self.c.index.define(name.name, what, name.span, None, None);
            self.c.index.definitions[def].meaning = Meaning::Type(ty);
            def
        };
        let frame = self.frames.len() - 1;
        let var = self.vars.next_id();
        let into = &mut self.frames[frame];
        into.vars.push(Some(var));
        let local = into.locals.push(Local {
            name: name.name,
            ty,
            mutable: kind.is_mutable(),
            span: name.span,
        });
        self.vars.push(Variable {
            name: name.name,
            span: name.span,
            def,
            frame,
            local,
            cell: None,
            ty,
            kind,
            used: false,
            mentions: Vec::new(),
            instead: None,
            like_case: false,
            like_constant: false,
            opened: false,
            item_of: None,
            start: None,
            copy_of: None,
        });
        self.names.push((name.name, LocalName::Var(var)));
        self.track(var);
        (var, local)
    }

    /// Introduces a name again that is there already, for a value that it has in an arm. It is the same thing for editors, and
    /// needn't be used.
    pub(super) fn bind_again(
        &mut self,
        name: Symbol,
        span: Span,
        ty: TyId,
        def: DefinitionId,
    ) -> PatternVar {
        let (cell, frame) = match self.binding {
            Some(block) => (
                Some(self.new_bound(block, ast::Ident { name, span }, ty)),
                self.frames.len().wrapping_sub(1),
            ),
            None => (None, self.frames.len() - 1),
        };
        let var = self.vars.next_id();
        let local = match cell {
            Some(_) => LocalId(u32::MAX),
            None => {
                let into = &mut self.frames[frame];
                into.vars.push(Some(var));
                into.locals.push(Local {
                    name,
                    ty,
                    mutable: false,
                    span,
                })
            }
        };
        self.vars.push(Variable {
            name,
            span,
            def,
            frame,
            local,
            cell,
            ty,
            kind: VarKind::Param,
            used: true,
            opened: false,
            mentions: Vec::new(),
            instead: None,
            like_case: false,
            like_constant: false,
            item_of: None,
            start: None,
            copy_of: None,
        });
        self.names.push((name, LocalName::Var(var)));
        self.track(var);
        cell.map_or(PatternVar::Local(local), PatternVar::Cell)
    }

    /// Without a note, it is a parameter.
    pub(super) fn check_duplicate(&mut self, name: ast::Ident, note: &str) {
        let same = self.names[self.block..]
            .iter()
            .rev()
            .find(|(n, _)| *n == name.name);
        if let Some((_, LocalName::Var(first))) = same {
            let first = &mut self.vars[*first];
            first.used = true;
            let first = first.span;
            let shown = name.name;
            let diagnostic = if note.is_empty() {
                Diagnostic::error(
                    "function.duplicate_parameter",
                    name.span,
                    format!("there are two parameters with the name `{shown}`"),
                )
            } else {
                Diagnostic::error(
                    "name.duplicate",
                    name.span,
                    format!("this block already has a `{shown}`"),
                )
                .note(note)
            };
            self.c
                .report(diagnostic.label(first, "the first one is here"));
        }
    }

    /// Runs something in a block of its own, so that the names in it end with it.
    pub(super) fn scoped<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let outer = std::mem::replace(&mut self.block, self.names.len());
        let result = f(self);
        self.end_names(self.block);
        self.block = outer;
        result
    }

    pub(super) fn end_names(&mut self, from: usize) {
        for (name, what) in self.names.split_off(from) {
            let LocalName::Var(var) = what else {
                continue;
            };
            let var = &self.vars[var];
            let counts = matches!(
                var.kind,
                VarKind::Let | VarKind::Var | VarKind::Pattern | VarKind::LambdaParam
            );
            if var.like_case {
                let of = self.c.below_optionals(self.c.underlying(var.ty));
                let of = self.c.show(self.c.underlying(of));
                let diagnostic = Diagnostic::warning(
                    "match.new_name",
                    var.span,
                    format!("`{name}` is a new name here, and not the case `.{name}` of `{of}`"),
                );
                self.c.report(if var.used {
                    diagnostic.note("with another name, nobody takes it for the case")
                } else {
                    let title = "match the case";
                    diagnostic.fix(FixStatus::Likely, title, var.span.at_start(), ".")
                });
                continue;
            }
            if var.like_constant && !var.used {
                let diagnostic = Diagnostic::warning(
                    "match.constant",
                    var.span,
                    format!(
                        "`{name}` is a new name here, not the constant, so it fits every value"
                    ),
                )
                .note(format!(
                    "`case x if x == {name}` compares with the constant"
                ));
                self.c.report(diagnostic);
                continue;
            }
            // A value with a mistake is used once that is corrected.
            if !var.used && counts && name != Symbol::EMPTY && !self.c.has_error(var.ty) {
                let what = if var.kind == VarKind::LambdaParam {
                    "parameter"
                } else {
                    "name"
                };
                let diagnostic = Diagnostic::warning(
                    "name.unused",
                    var.span,
                    format!("nothing uses the {what} `{name}`"),
                );
                self.c.report(match &var.instead {
                    Some((span, test)) => diagnostic.fix(
                        FixStatus::Certain,
                        "only test whether there is a value",
                        *span,
                        test.clone(),
                    ),
                    None if var.opened && !self.c.behind_none.contains(&var.span) => diagnostic.note(
                        "`_` would match `none`, too, so it can stand here only behind an arm for `none`",
                    ),
                    None => {
                        let mut all = vec![var.span];
                        if var.kind == VarKind::Pattern {
                            // The other alternatives have the name too.
                            let others = self.c.index.references.iter().rev();
                            let others =
                                others.filter(|(span, def)| *def == var.def && *span != var.span);
                            all.extend(others.map(|(span, _)| *span));
                        }
                        let edits = all.into_iter().map(|span| Edit {
                            span,
                            text: "_".into(),
                        });
                        // Somebody gave a name to a whole value in order to use it.
                        let text = &self.c.project.sources.file(var.span.file).text;
                        let before = text[..var.span.start as usize].trim_end();
                        let is_whole = before.ends_with("let") || before.ends_with("var");
                        // If the arms are put in another order, `_` matches `none` again.
                        let status = if is_whole || var.opened {
                            FixStatus::Likely
                        } else {
                            FixStatus::Certain
                        };
                        diagnostic.fix_edits(
                            status,
                            "use `_` where a value isn't needed",
                            edits.collect(),
                        )
                    }
                });
            }
        }
    }

    /// The local that holds a variable in a function: its own, or a copy.
    pub(super) fn local_in(&mut self, var: VarId, frame: usize) -> LocalId {
        let variable = &self.vars[var];
        if variable.frame == frame {
            return variable.local;
        }
        let into = &mut self.frames[frame];
        if let Some((_, local)) = into.captures.iter().find(|(v, _)| *v == var) {
            return *local;
        }
        into.vars.push(Some(var));
        let local = into.locals.push(Local {
            name: variable.name,
            ty: variable.ty,
            mutable: false,
            span: variable.span,
        });
        into.captures.push((var, local));
        self.track_copy(var, frame, local);
        local
    }

    /// The value of a variable in the code of a function, for a function that is made there.
    pub(super) fn copied(&mut self, var: VarId, frame: usize, span: Span) -> Expr {
        let variable = &self.vars[var];
        let ty = variable.ty;
        let kind = match variable.cell {
            Some(cell) if variable.frame == frame => ExprKind::Cell(cell),
            _ => ExprKind::Local(self.local_in(var, frame)),
        };
        Expr::new(kind, ty, span)
    }

    /// Whether the views around the code are in the block of a cell. In `if let x = a, f(() => x)` the cell of `x` is
    /// for the block after the condition, which isn't there when the lambda is made: it gets a copy.
    pub(super) fn is_set(&self, cell: CellId) -> bool {
        let Some((comp, inside)) = self.inside else {
            return false;
        };
        let comp = &self.c.program.comps[comp];
        let Some(block) = comp.cells[cell].block else {
            return true;
        };
        std::iter::successors(Some(inside), |b| comp.blocks[*b].parent).any(|b| b == block)
    }

    /// Reads a variable.
    pub(super) fn read(&mut self, var: VarId, span: Span) -> Expr {
        self.vars[var].used = true;
        let variable = &self.vars[var];
        let home = variable.frame;
        if let Some(cell) = variable.cell
            && (home == self.frames.len().wrapping_sub(1) || self.is_set(cell))
        {
            return Expr::new(ExprKind::Cell(cell), variable.ty, span);
        }
        if let Some(around) = self.shown.iter().position(|s| home < s.frame) {
            let (cell, ty) = self.captured_cell(around, var, span);
            return Expr::new(ExprKind::Cell(cell), ty, span);
        }
        let frame = self.frames.len() - 1;
        let variable = &mut self.vars[var];
        if variable.frame < frame && variable.kind.is_mutable() {
            let between = self.frames[variable.frame + 1..].iter();
            let lambdas = between.map(|f| f.lambda).collect();
            variable.mentions.push((span, lambdas));
        }
        let ty = variable.ty;
        let local = self.local_in(var, frame);
        Expr::new(ExprKind::Local(local), ty, span)
    }
}
