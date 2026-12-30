//! A program for the command line as plain functions, for whoever makes machine code of it without C.

use mosaic_base::Symbol;
use mosaic_ir::{App, BlockId, ExprKind, FuncBody, FuncId, Program, View, mono, opt};

use super::Error;
use crate::Problem;
use crate::context::Options;

/// A program whose `app` has `run`, without the component that calls it.
#[derive(Debug)]
pub struct Line {
    /// What the function needs, improved, and nothing else.
    pub program: Program,
    /// It takes the arguments and gives the exit code.
    pub main: FuncId,
    /// What the program says about itself. The numbers in it are those from before.
    pub app: App,
}

impl Line {
    /// Takes the function out of a program that the checker has accepted.
    ///
    /// # Errors
    ///
    /// When it shows views, waits for something, or has something else around its function.
    pub fn of(mut program: Program, options: &Options) -> Result<Self, Error> {
        let mut app = program.app.take().ok_or(Error::NothingToShow)?;
        let span = app.span;
        let problem = |text: &str| {
            Err(Error::Problems(vec![Problem {
                span,
                text: text.to_owned(),
            }]))
        };
        if !app.is_command {
            return problem("programs without `run`, which show views");
        }
        if app.windows.len() > 1 {
            return problem("views below the prompt");
        }
        if app.on_stop.is_some() {
            return problem("`on stop`");
        }
        if !app.provides.is_empty() {
            return problem("services that an app provides");
        }
        let Some(main) = called(&program, &app) else {
            return problem("a function in `run` that waits");
        };
        let given = app.clone();
        app.windows.clear();
        program.app = Some(app);
        crate::exports::keep(&mut program, &[main]);
        let only = mono::MonoOptions {
            tests: true,
            target: Some(Symbol::new(options.target.system.name())),
            ..mono::MonoOptions::app()
        };
        let program = mono::mono_with(program, &only).map_err(Error::Program)?;
        let mut program = opt::opt(program, &opt::OptOptions::release(options.optimize));
        let kept = crate::exports::take(&mut program);
        let [main] = kept[..] else {
            unreachable!("the function that was kept")
        };
        Ok(Self {
            program,
            main,
            app: given,
        })
    }
}

/// The function that `run` names, or its lambda. `None` when it is an async one.
fn called(program: &Program, app: &App) -> Option<FuncId> {
    let comp = &program.comps[app.windows.first()?.comp];
    let Some(View::Comp(runner)) = comp.blocks[BlockId(0)].views.first() else {
        return None;
    };
    let ExprKind::Closure(caller, _) = &runner.props.first()?.1.expr.kind else {
        return None;
    };
    let f = &program.funcs[*caller];
    if !f.is_async {
        return Some(*caller);
    }
    // The checker makes an async lambda around a function that needs services, whether it waits or not.
    let FuncBody::Expr(body) = &f.body else {
        return None;
    };
    match &body.kind {
        ExprKind::Call(func, ..) if !program.funcs[*func].is_async => Some(*func),
        _ => None,
    }
}
