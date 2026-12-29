//! What templates say, and `use`.

use std::sync::Arc;

use mosaic_base::{Diagnostic, Span, Symbol};
use mosaic_ir::{Code, Expr, ExprKind, FuncId, StyleCond, ThemeId, TyId, TypeTable, ViewKind};
use mosaic_syntax::ast::{self, ArgKind, StyleKind};

use super::super::infer::{Callee, Defaults, Given};
use super::super::unnamed::Matched;
use super::super::{Body, Direct, Ret};
use super::args::Use;
use super::command::Commanded;
use super::fit::Fitter;
use super::sheet::{Styling, alone};
use crate::checker::Checker;
use crate::comps::{CodeRole, Sort, ViewSig, ViewTarget};
use crate::decl::{Sig, TypeParams};
use crate::effects::Effect;
use crate::members::Env;
use crate::templates::{TemplateId, Used};

impl<'a> Checker<'a> {
    /// What a template says, in terms of its shape. The first question finds it. `None` if it isn't known because of a
    /// mistake.
    pub fn template_says(&mut self, id: TemplateId, asked: Option<Span>) -> Option<Arc<Styling>> {
        let info = &self.templates.infos[id];
        if let Some(says) = &info.says {
            return says.clone();
        }
        let (ast, shape, module) = (info.ast, info.shape, info.module);
        let asked = asked.unwrap_or(ast.name.span);
        if let Some(from) = self.templates.open.iter().position(|(open, _)| *open == id) {
            self.template_circle(from, asked);
            return None;
        }
        // Its defaults can be wrong too.
        for cell in info.params.clone() {
            self.cell_code(shape, cell, ast.name.span);
        }
        let target = self.templates.infos[id].target;
        let sig = target.and_then(|target| self.view_sig(target));
        let kind = sig.as_ref().map(|sig| sig.shows()).unwrap_or_default();
        let every = self.every(kind);
        let is_known = sig.is_some();
        // What every view takes isn't what a view has itself.
        let sig = sig.filter(|sig| sig.target != ViewTarget::Every);
        let sig = sig.unwrap_or_else(|| {
            Arc::new(ViewSig {
                sig: Arc::new(Sig {
                    name: every.sig.name,
                    generics: Vec::new(),
                    params: Vec::new(),
                    this: None,
                    ret: kind.ty(),
                    is_async: false,
                }),
                prop_defs: Vec::new(),
                cells: Vec::new(),
                events: Vec::new(),
                def: every.def,
                target: ViewTarget::Every,
            })
        });

        self.templates.open.push((id, asked));
        let generics = self.comps[shape].env.generics.clone();
        let type_args = crate::types::params_of(&generics);
        let type_args: Vec<TyId> = type_args.into_iter().map(|t| self.ty(t)).collect();
        let props = self.templates.infos[id].props.clone();
        let mut body = self.comp_body(shape, module);
        body.role = Some(CodeRole::View);
        let read = |(cell, ty): (&mosaic_ir::CellId, TyId)| {
            Code::constant(Expr::new(ExprKind::Cell(*cell), ty, ast.name.span))
        };
        let types: Vec<TyId> = sig.sig.params.iter().map(|p| p.ty).collect();
        let values = props
            .iter()
            .zip(types.iter().copied())
            .map(|one| Some(read(one)));
        let of = Use {
            on: target,
            values: values.collect(),
            types,
            type_args,
            sig,
            every,
            given: Given {
                type_args: &[],
                args: &[],
                span: ast.name.span,
                name: ast.name.span,
                children: None,
                parens: None,
            },
            own: Vec::new(),
            universal: Vec::new(),
            guarded: Vec::new(),
            commands: Commanded::default(),
            handlers: Vec::new(),
            templates: Vec::new(),
            rules: Vec::new(),
            is_wrong: false,
        };
        let styling = body.styles(&of, &ast.rules, false);
        self.templates.open.pop();
        let module = self.templates.infos[id].module;
        self.note_shades(&styling.sheet.attrs, &styling.sheet.rules, module);
        let says = is_known.then(|| Arc::new(styling));
        self.templates.infos[id].says = Some(says.clone());
        says
    }

    /// Checks the arguments of a template that a theme uses.
    pub fn theme_use_code(
        &mut self,
        theme: ThemeId,
        of: &'a ast::Use,
        sig: &Arc<Sig>,
    ) -> ThemeUseCode {
        let env = Env::module(self.themes.infos[theme].module);
        let mut body = Body::new(self, env, TypeParams::from([]), None);
        body.is_constant = true;
        body.theme = Some(theme);
        body.enter(Ret::Nothing, false);
        let values = body.template_arguments(of, sig);
        let frame = body.leave();
        let none = || vec![None; sig.params.len()];
        ThemeUseCode {
            values: values.map_or_else(none, |values| {
                let values = values.into_iter();
                values.map(|v| v.map(|v| alone(&frame.locals, v))).collect()
            }),
            effects: frame.effects,
            closures: frame.closures,
        }
    }

    /// Reports a template that uses itself, through the others that are being checked.
    fn template_circle(&mut self, from: usize, asked: Span) {
        let circle: Vec<(TemplateId, Span)> = self.templates.open[from..].to_vec();
        let name = |id: TemplateId, c: &Self| c.templates.infos[id].ast.name.name;
        let first = name(circle[0].0, self);
        let mut diagnostic = Diagnostic::error(
            "template.cycle",
            asked,
            match &circle[..] {
                [_] => format!("the template `{first}` uses itself"),
                _ => format!("the template `{first}` uses itself through others"),
            },
        );
        for pair in circle.windows(2) {
            let (user, used) = (name(pair[0].0, self), name(pair[1].0, self));
            diagnostic = diagnostic.label(pair[1].1, format!("`{user}` uses `{used}` here"));
        }
        self.report(diagnostic);
    }
}

impl<'a> Body<'_, 'a> {
    /// What stands after `use`. If that is nothing, its arguments are looked at on their own.
    pub(super) fn used(&mut self, of: &Use<'a>, asked: &'a ast::Use) -> Option<Used> {
        let module = self.env.module;
        let found = of.on.and_then(|on| self.c.used(&asked.name, module, on));
        if found.is_none() {
            self.unknown_arguments(asked.args.as_deref().unwrap_or(&[]));
        }
        found
    }

    /// `use` among styles, where only templates can stand.
    pub(super) fn template_in_style(
        &mut self,
        of: &Use<'a>,
        asked: &'a ast::Use,
        is_live: bool,
    ) -> Styling {
        match self.used(of, asked) {
            Some(Used::Template(id)) => self.template(of, id, asked, is_live),
            Some(Used::Gesture) => {
                self.gesture_in_rule(&asked.name);
                self.unknown_arguments(asked.args.as_deref().unwrap_or(&[]));
                Styling::default()
            }
            None => Styling::default(),
        }
    }

    /// What a template says about a view, with the values that it has here. `is_live` says that a condition around it
    /// depends on the pointer or the focus.
    pub(super) fn template(
        &mut self,
        of: &Use<'a>,
        id: TemplateId,
        asked: &'a ast::Use,
        is_live: bool,
    ) -> Styling {
        let name = place_of(&asked.name);
        let sig = self.c.templates.infos[id].sig.clone();
        self.enter(Ret::Nothing, false);
        let values = self.apart(|b| b.template_arguments(asked, &sig));
        let whole = self.end_code(Expr::new(ExprKind::Error, TypeTable::ERROR, name));
        // A mistake in it is reported in any case.
        let says = self.c.template_says(id, Some(name));
        let (Some(values), Some(_)) = (values, says) else {
            return Styling::default();
        };
        let params: Vec<Option<Code>> = values
            .into_iter()
            .map(|value| value.map(|value| alone(&whole.locals, value)))
            .collect();
        let styling = self.fitted(id, params, of, name);
        if is_live && let Some(own) = styling.own.first() {
            let (prop, of) = (of.sig.sig.params[own.prop].name, of.sig.sig.name);
            self.report(Diagnostic::error(
                "style.rule_property",
                name,
                format!("the template sets `{prop}`, a property of `{of}`, whose code can't know about the pointer and the focus"),
            ));
            return Styling::default();
        }
        styling
    }

    /// What the themes say about a component with the templates that they use for it.
    /// `last` is what the last one says about properties, which the caller notes for the next template.
    pub(super) fn theme_templates(&mut self, call: &mut Use<'a>, last: &mut Styling) -> Styling {
        let mut all = Styling::default();
        for at in 0..self.c.themes.uses.len() {
            let one = &self.c.themes.uses[at];
            if Some(one.on) != call.on {
                continue;
            }
            let (template, holds, name) = (one.template, one.holds, call.given.name);
            let args = one.args.clone();
            self.weaker_values(call, &std::mem::take(last));
            let args = args.into_iter().map(|token| {
                let ty = self.c.program.tokens[token?].ty;
                Some(Code::constant(Expr::new(ExprKind::Token(token?), ty, name)))
            });
            let args = args.collect();
            let holds = Expr::new(ExprKind::Token(holds), TypeTable::BOOL, name);
            let styling = self.fitted(template, args, call, name);
            let styling = styling.when(&StyleCond::Code(Code::constant(holds)));
            last.own.clone_from(&styling.own);
            all.over(styling, &self.c.program.types);
        }
        all
    }

    /// What a template says with these arguments.
    fn fitted(
        &mut self,
        id: TemplateId,
        params: Vec<Option<Code>>,
        of: &Use<'a>,
        at: Span,
    ) -> Styling {
        let Some(says) = self.c.template_says(id, Some(at)) else {
            return Styling::default();
        };
        let info = &self.c.templates.infos[id];
        let mut missing = info.sig.params.iter().zip(&params);
        if missing.any(|(param, value)| value.is_none() && !param.has_default) {
            return Styling::default();
        }
        let (shape, is_own) = (info.shape, info.target == of.on);
        let to = self.here();
        let mut fitter = Fitter::new(self.c, shape, to, at);
        fitter.params(id, params);
        if is_own {
            fitter.props(id, of);
        }
        fitter.styling(&says)
    }

    /// The values that a `use` gives to the parameters of a template. `None` if something about them was reported.
    fn template_arguments(
        &mut self,
        asked: &'a ast::Use,
        sig: &Arc<Sig>,
    ) -> Option<Vec<Option<Expr>>> {
        let args = asked.args.as_deref().unwrap_or(&[]);
        let name = place_of(&asked.name);
        let given = Given {
            type_args: &[],
            args,
            span: args.last().map_or(name, |arg| name.to(arg.span)),
            name,
            children: None,
            parens: None,
        };
        let callee = Callee {
            sig: sig.clone(),
            known: Vec::new(),
            this: None,
            defaults: Defaults::None,
            direct: Direct::No,
        };
        let marks = self.c.diagnostics.len();
        let mut failed = false;
        let mut args = self.arguments_with(given, true, &mut failed);
        self.match_arguments(sig, &mut args, given, &mut failed);
        let found = self.infer(&callee, args, given, None, failed);
        self.missed_names(
            Matched {
                sig,
                types: &found.types,
                defaults: callee.defaults,
                given,
                order: &found.order,
            },
            marks,
        );
        (!found.failed).then_some(found.values)
    }

    /// What the code is for, if that knows nothing of itself: a component that is a thing, or a built-in view that has a template. The size
    /// is all that others with one can be asked for.
    pub(in crate::body) fn without_facts(&self) -> Option<(Symbol, ViewKind)> {
        let comp = self.comp()?;
        let Sort::Template(id) = self.c.comps[comp].sort else {
            let of = &self.c.program.comps[comp];
            return (of.shows == ViewKind::Thing).then_some((of.name, of.shows));
        };
        let target = self.c.templates.infos[id].target;
        let sig = target.and_then(|target| self.c.view_sig(target))?;
        let has_size = sig.shows() == ViewKind::Flat && matches!(sig.target, ViewTarget::Comp(_));
        (!has_size).then(|| (sig.sig.name, sig.shows()))
    }

    /// Reports something that a view would know about itself, such as `self.width`, where there is nothing to know.
    pub(in crate::body) fn no_own_fact(
        &mut self,
        of: Symbol,
        kind: ViewKind,
        fact: &str,
        at: Span,
    ) {
        if kind == ViewKind::Thing {
            let note = match fact {
                "self.width" | "self.height" => "a property can say how large its shapes are",
                _ => {
                    "the component that shows the `Scene3D` knows it, and can hand it on as a property"
                }
            };
            self.report(
                Diagnostic::error(
                    "space.argument",
                    at,
                    format!("`{of}` is a thing in space, which has no `{fact}`"),
                )
                .note(note),
            );
            return;
        }
        self.report(
            Diagnostic::error(
                "template.property",
                at,
                format!("only components know their size, and `{of}` is a view that is built in"),
            )
            .note(format!(
                "make a component that shows it, which can use its own `{fact}`, or use `{}`",
                fact.replace("self", "window")
            )),
        );
    }

    /// Looks at arguments of something that isn't known.
    fn unknown_arguments(&mut self, args: &'a [ast::Arg]) {
        for arg in args {
            if let ArgKind::Value { value, .. } = &arg.kind {
                self.code(|b| b.expr(value, Some(TypeTable::ERROR)));
            }
        }
    }

    /// Whether the code is that of a template.
    pub(in crate::body) fn is_template(&self) -> bool {
        let sort = self.comp().map(|comp| self.c.comps[comp].sort);
        matches!(sort, Some(Sort::Template(_)))
    }
}

/// The arguments of a template that a theme uses.
pub(crate) struct ThemeUseCode {
    /// For each parameter.
    pub values: Vec<Option<Code>>,
    pub effects: Vec<Effect>,
    pub closures: Vec<FuncId>,
}

/// Where the name of a template is.
pub(super) fn place_of(path: &ast::Path) -> Span {
    match &path.parts[..] {
        [first, .., last] => first.span.to(last.span),
        [one] => one.span,
        [] => Span::default(),
    }
}

/// Whether styles name a template.
pub(super) fn has_use(styles: &[ast::Style]) -> bool {
    styles.iter().any(|style| match &style.kind {
        StyleKind::Use(_) => true,
        StyleKind::When { rules, .. } => has_use(rules),
        StyleKind::Set { .. } => false,
    })
}
