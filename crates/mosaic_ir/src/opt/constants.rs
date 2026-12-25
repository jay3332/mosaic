//! Evaluates what is constant as a whole: module constants, tokens in every theme, and codes of views.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use mosaic_base::{BitSet, Idx};

use super::eval::{Eval, Tokens};
use super::evaluate::MOST_WORK;
use super::shape::binds_cells;
use super::value::{Value, from_expr, is_constant, size_of_text, to_expr};
use super::{Budget, OptLevel, OptOptions};
use crate::{
    Attr, Code, Component, Const, Conversion, Expr, ExprKind, FuncBody, FuncId, GlobalId, Pattern,
    Program, Spec, Token, TokenId, TyId, mono, print,
    visit::{Visitor, VisitorMut, read, write},
};

/// Largest constant that is written down as data, if it isn't smaller than what it is made of.
const LARGEST: usize = 50_000;

/// Values that are the same wherever they are used.
pub(super) struct Constants {
    /// By [`GlobalId`].
    pub globals: Vec<Option<Value>>,
    /// Tokens with the same value in every theme, by [`TokenId`].
    pub tokens: Vec<Option<Value>>,
}

impl Constants {
    /// Evaluates everything that is constant and writes the results into the program. The first time, constants and tokens get as much work as
    /// the specification asks for. Those that are left then are too much work, too large, or can't be evaluated here.
    pub fn fold(
        program: &mut Program,
        options: &OptOptions,
        left: &Cell<u64>,
        is_first: bool,
    ) -> Self {
        let work = Work {
            steps: options.steps,
            left,
            is_first,
        };
        let globals = fold_globals(program, &work);
        split_dark(program);
        let themes = fold_themes(program, &globals, &work);
        let count = program.tokens.len();
        // An exploration can change tokens.
        let fixed =
            options.level == OptLevel::Release && program.explores.is_empty() && !themes.is_empty();
        let mut tokens = vec![None; count];
        if fixed {
            for (i, token) in tokens.iter_mut().enumerate() {
                let first = themes[0][i].as_ref().filter(|v| v.is_data());
                let everywhere = |v: &&Value| {
                    themes
                        .iter()
                        .all(|t| t[i].as_ref().is_some_and(|w| w.same(v)))
                };
                *token = first.filter(everywhere).cloned();
            }
        }
        let mut constants = Self { globals, tokens };
        let mut folder = Folder {
            constants: &constants,
            work: &work,
            themes: &themes,
            most: match options.level {
                OptLevel::Release => Budget::new(options.favor).value,
                _ => 256,
            },
            derived: HashMap::new(),
            new: Vec::new(),
            count,
        };
        for id in program.comps.indices() {
            let empty = mono::empty_component(&program.comps[id]);
            let mut comp = std::mem::replace(&mut program.comps[id], empty);
            InComponent {
                program,
                folder: &mut folder,
            }
            .component(&mut comp);
            program.comps[id] = comp;
        }
        let new = folder.new;
        for (i, (expr, values)) in new.into_iter().enumerate() {
            let (ty, span) = (expr.ty, expr.span);
            for (theme, value) in program.themes.iter_mut().zip(values) {
                theme.values.push(value);
                theme.spans.push(span);
            }
            program.tokens.push(Token {
                name: format!("derived.{}", count + i).as_str().into(),
                ty,
                derived: Some(expr),
            });
            constants.tokens.push(None);
        }
        constants
    }
}

struct Work<'a> {
    steps: u64,
    left: &'a Cell<u64>,
    is_first: bool,
}

impl Work<'_> {
    /// Evaluates a constant, or a token if others are given.
    fn constant(
        &self,
        program: &Program,
        globals: &[Option<Value>],
        tokens: Option<Tokens<'_>>,
        locals: usize,
        e: &Expr,
    ) -> Option<Value> {
        if !self.is_first {
            return self.eval(program, globals, tokens, locals, e);
        }
        let (_, result) = Eval::constant(
            program,
            globals,
            MOST_WORK,
            |eval| {
                eval.tokens = tokens;
                eval.has_pictures = tokens.is_none();
            },
            |eval| eval.run(e, &mut vec![None; locals]),
        );
        result.ok()
    }

    fn eval(
        &self,
        program: &Program,
        globals: &[Option<Value>],
        tokens: Option<Tokens<'_>>,
        locals: usize,
        e: &Expr,
    ) -> Option<Value> {
        let fuel = self.steps.min(self.left.get());
        let mut eval = Eval::new(program, globals, fuel);
        eval.tokens = tokens;
        eval.has_pictures = tokens.is_none();
        let value = eval.run(e, &mut vec![None; locals]).ok();
        self.left
            .set(self.left.get().saturating_sub(fuel - eval.fuel));
        value
    }
}

/// Evaluates module constants, each after those it needs.
fn fold_globals(program: &mut Program, work: &Work<'_>) -> Vec<Option<Value>> {
    let mut values = vec![None; program.globals.len()];
    for id in global_order(program, program.globals.indices()) {
        let code = &program.globals[id].value;
        let value = if is_constant(&code.expr) {
            from_expr(program, &code.expr)
        } else {
            work.constant(program, &values, None, code.locals.len(), &code.expr)
        };
        let Some(value) = value else { continue };
        let is_written = is_constant(&code.expr);
        let most = LARGEST.max(if is_written { 0 } else { size_of(&code.expr) });
        if !is_written && value.size(most).is_some() {
            let written = to_expr(program, &value, program.globals[id].ty, code.expr.span);
            if let Some(e) = written {
                program.globals[id].value = Code::constant(e);
            }
        }
        // Function values are only good in the code that they were made for.
        if value.is_data() {
            values[id.index()] = Some(value);
        }
    }
    // Only constants can have pictures in them: a token that is made of one couldn't be a variable of a page.
    for value in &mut values {
        let has_picture = |value: &Value| value.has(&mut |part| matches!(part, Value::File(..)));
        *value = value.take().filter(|value| !has_picture(value));
    }
    values
}

/// How large an expression is, as [`Value::size`] counts it.
fn size_of(e: &Expr) -> usize {
    struct Size(usize);
    impl Visitor for Size {
        fn expr(&mut self, e: &Expr) {
            self.0 += match &e.kind {
                ExprKind::Const(Const::Str(text)) => size_of_text(text.as_str()),
                _ => 1,
            };
            read::walk_expr(self, e);
        }
    }
    let mut size = Size(0);
    size.expr(e);
    size.0
}

/// A constant or a function.
#[derive(Clone, Copy)]
enum Mentioned {
    Global(GlobalId),
    Func(FuncId),
}

/// Constants and functions that code mentions.
#[derive(Default)]
struct Mentions(Vec<Mentioned>);

impl Visitor for Mentions {
    fn global_id(&mut self, id: &GlobalId) {
        self.0.push(Mentioned::Global(*id));
    }
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.0.push(Mentioned::Func(*id));
    }
    fn refined_id(&mut self, _: &crate::RefinedId) {}
}

impl Mentions {
    fn of(program: &Program, what: Mentioned) -> Vec<Mentioned> {
        let mut used = Self::default();
        match what {
            Mentioned::Global(id) => used.expr(&program.globals[id].value.expr),
            Mentioned::Func(id) => {
                if let FuncBody::Expr(body) = &program.funcs[id].body {
                    used.expr(body);
                }
            }
        }
        used.0
    }
}

/// Constants that expressions mention, directly or through functions.
pub(super) fn globals_of<'e>(
    program: &Program,
    exprs: impl IntoIterator<Item = &'e Expr>,
) -> Vec<GlobalId> {
    let mut used = Mentions::default();
    exprs.into_iter().for_each(|e| used.expr(e));
    let (mut globals, mut funcs) = (Vec::new(), BitSet::new());
    while let Some(next) = used.0.pop() {
        match next {
            Mentioned::Global(id) => globals.push(id),
            Mentioned::Func(id) => {
                if funcs.insert(id.index()) {
                    used.0.extend(Mentions::of(program, next));
                }
            }
        }
    }
    globals
}

/// Constants and everything that they use, directly or through functions, each after those it needs.
pub(super) fn global_order(
    program: &Program,
    roots: impl IntoIterator<Item = GlobalId>,
) -> Vec<GlobalId> {
    let (mut globals, mut funcs) = (BitSet::new(), BitSet::new());
    let mut order = Vec::with_capacity(program.globals.len());
    for root in roots {
        if !globals.insert(root.index()) {
            continue;
        }
        let root = Mentioned::Global(root);
        let mut work = vec![(root, Mentions::of(program, root))];
        while let Some((node, next)) = work.last_mut() {
            match next.pop() {
                Some(next) => {
                    let new = match next {
                        Mentioned::Global(id) => globals.insert(id.index()),
                        Mentioned::Func(id) => funcs.insert(id.index()),
                    };
                    if new {
                        work.push((next, Mentions::of(program, next)));
                    }
                }
                None => {
                    if let Mentioned::Global(id) = node {
                        order.push(*id);
                    }
                    work.pop();
                }
            }
        }
    }
    order
}

/// Values of tokens by theme and token.
type Themes = Vec<Vec<Option<Value>>>;

/// An app without a dark theme uses its own one with `look.dark`. Other tokens can follow from that one, so it becomes a theme of its own before
/// values are written into the usual one.
fn split_dark(program: &mut Program) {
    let Some(app) = &mut program.app else {
        return;
    };
    let mut tokens = program.tokens.iter_enumerated();
    let look = tokens
        .find(|(_, token)| token.name.as_str() == "look.dark")
        .map(|(id, _)| id);
    let (Some(look), true) = (look, app.dark_theme == app.theme) else {
        return;
    };
    let mut dark = program.themes[app.theme].clone();
    match dark.values.iter_mut().nth(look.index()) {
        Some(value) if !matches!(value.kind, ExprKind::Const(Const::Bool(true))) => {
            value.kind = ExprKind::Const(Const::Bool(true));
        }
        _ => return,
    }
    let mut name = format!("{}Dark", dark.name);
    while program
        .themes
        .iter()
        .any(|theme| theme.name.as_str() == name)
    {
        name.push('_');
    }
    dark.name = name.as_str().into();
    app.dark_theme = program.themes.push(dark);
}

/// Evaluates every token in every theme.
fn fold_themes(program: &mut Program, globals: &[Option<Value>], work: &Work<'_>) -> Themes {
    /// A token whose value was looked for, and found or not.
    type Seen = Option<Option<Value>>;
    struct Theme<'a> {
        program: &'a Program,
        values: &'a [Expr],
        globals: &'a [Option<Value>],
        /// See [`Work`], which can't go to another thread.
        steps: u64,
        is_first: bool,
        seen: Mutex<Vec<Seen>>,
    }
    impl Theme<'_> {
        /// Never held while something is evaluated.
        fn seen(&self) -> MutexGuard<'_, Vec<Seen>> {
            self.seen.lock().unwrap_or_else(PoisonError::into_inner)
        }

        fn value(&self, id: TokenId) -> Option<Value> {
            if let Some(seen) = &self.seen()[id.index()] {
                return seen.clone();
            }
            // One that needs itself is an error of the program, and must not hang here.
            self.seen()[id.index()] = Some(None);
            let e = self.values.get(id.index())?;
            let tokens = |id| self.value(id);
            let (steps, is_first) = (self.steps, self.is_first);
            let left = Cell::new(steps);
            let work = Work {
                steps,
                left: &left,
                is_first,
            };
            let value = work.constant(self.program, self.globals, Some(&tokens), 0, e);
            self.seen()[id.index()] = Some(value.clone());
            value
        }
    }
    let mut themes = Vec::with_capacity(program.themes.len());
    for id in program.themes.indices() {
        let theme = Theme {
            program,
            values: &program.themes[id].values.raw,
            globals,
            steps: work.steps,
            is_first: work.is_first,
            seen: Mutex::new(vec![None; program.tokens.len()]),
        };
        let values: Vec<Option<Value>> = program.tokens.indices().map(|t| theme.value(t)).collect();
        let written: Vec<Option<Expr>> = (values.iter().zip(theme.values))
            .map(|(value, e)| match value {
                Some(value) if !is_constant(e) => {
                    value.size(LARGEST)?;
                    to_expr(program, value, e.ty, e.span)
                }
                _ => None,
            })
            .collect();
        for (e, new) in program.themes[id].values.iter_mut().zip(written) {
            if let Some(new) = new {
                *e = new;
            }
        }
        themes.push(values);
    }
    themes
}

/// A new token: what it is made from, and its value in every theme.
type NewToken = (Expr, Vec<Expr>);

struct Folder<'a> {
    constants: &'a Constants,
    work: &'a Work<'a>,
    themes: &'a Themes,
    /// Largest value to write down in place of a computation.
    most: usize,
    /// Tokens made so far, by what they are made from and their type.
    derived: HashMap<(String, TyId), TokenId>,
    new: Vec<NewToken>,
    /// Number of tokens the program had.
    count: usize,
}

struct InComponent<'p, 'f, 'a> {
    program: &'p Program,
    folder: &'f mut Folder<'a>,
}

/// What an expression depends on.
#[derive(Default)]
struct Needs {
    tokens: bool,
    /// Something only known while running, or in some place.
    others: bool,
}

impl Visitor for Needs {
    fn token_id(&mut self, _: &TokenId) {
        self.tokens = true;
    }
    fn local(&mut self, _: &crate::LocalId) {
        self.others = true;
    }
    fn cell(&mut self, _: &crate::CellId) {
        self.others = true;
    }
    fn expr(&mut self, e: &Expr) {
        self.others |= matches!(
            e.kind,
            ExprKind::ServiceCell(..)
                | ExprKind::CallService(..)
                | ExprKind::ViewBlock(_)
                | ExprKind::MakeView(_)
                | ExprKind::MakeService(..)
                | ExprKind::Emit(..)
                | ExprKind::Closure(..)
        );
        if !self.others {
            read::walk_expr(self, e);
        }
    }
}

/// Whether a test in this expression sets cells of a block, which needs it to stay even when it never holds.
fn sets_cells(e: &Expr) -> bool {
    struct Sets(bool);
    impl Visitor for Sets {
        fn pattern(&mut self, p: &Pattern) {
            self.0 |= binds_cells(p);
        }
    }
    let mut sets = Sets(false);
    sets.expr(e);
    sets.0
}

impl InComponent<'_, '_, '_> {
    /// Replaces a whole code by its value.
    fn fold(&mut self, code: &mut Code) -> bool {
        if is_constant(&code.expr) || !code.deps.is_empty() || sets_cells(&code.expr) {
            return false;
        }
        let constants = self.folder.constants;
        let tokens = |id: TokenId| constants.tokens.get(id.index()).cloned().flatten();
        let value = self.folder.work.eval(
            self.program,
            &constants.globals,
            Some(&tokens),
            code.locals.len(),
            &code.expr,
        );
        let Some(value) = value.filter(|v| v.size(self.folder.most).is_some() && v.is_data())
        else {
            return false;
        };
        let Some(e) = to_expr(self.program, &value, code.expr.ty, code.expr.span) else {
            return false;
        };
        *code = Code {
            needs_size: code.needs_size,
            ..Code::constant(e)
        };
        true
    }

    /// Replaces an expression that only needs tokens by a token of its own.
    fn derive(&mut self, e: &mut Expr) -> bool {
        let mut needs = Needs::default();
        needs.expr(e);
        if !needs.tokens || needs.others || matches!(e.kind, ExprKind::Token(_)) {
            return false;
        }
        let key = (
            print::expr(self.program, None, &mosaic_base::IndexVec::new(), e),
            e.ty,
        );
        if let Some(id) = self.folder.derived.get(&key) {
            e.kind = ExprKind::Token(*id);
            return true;
        }
        let globals = &self.folder.constants.globals;
        let mut values = Vec::with_capacity(self.folder.themes.len());
        for theme in self.folder.themes {
            let tokens = |id: TokenId| theme.get(id.index()).cloned().flatten();
            let value = (self.folder.work).eval(self.program, globals, Some(&tokens), 0, e);
            let value = value
                .filter(|v| v.is_data() && v.size(LARGEST).is_some())
                .and_then(|v| to_expr(self.program, &v, e.ty, e.span));
            match value {
                Some(value) => values.push(value),
                None => return false,
            }
        }
        if values.is_empty() {
            return false;
        }
        let id = TokenId::new(self.folder.count + self.folder.new.len());
        let from = std::mem::replace(&mut e.kind, ExprKind::Token(id));
        self.folder.new.push((
            Expr {
                kind: from,
                ..e.clone()
            },
            values,
        ));
        self.folder.derived.insert(key, id);
        true
    }
}

impl VisitorMut for InComponent<'_, '_, '_> {
    fn code(&mut self, code: &mut Code) {
        self.fold(code);
    }

    fn attr(&mut self, attr: &mut Attr) {
        let code = &mut attr.value;
        if !self.fold(code) && !self.derive(&mut code.expr) {
            Parts(self).expr(&mut code.expr);
        }
    }

    fn spec(&mut self, _: &mut Spec) {}

    fn component(&mut self, comp: &mut Component) {
        write::walk_component(self, comp);
    }
}

/// Derives tokens from parts of an expression that also depends on other things. Only for parts that take work: making an optional of
/// a token doesn't.
struct Parts<'b, 'p, 'f, 'a>(&'b mut InComponent<'p, 'f, 'a>);

impl VisitorMut for Parts<'_, '_, '_, '_> {
    fn expr(&mut self, e: &mut Expr) {
        let works = match &e.kind {
            ExprKind::Call(..)
            | ExprKind::Binary(..)
            | ExprKind::Unary(..)
            | ExprKind::Concat(_) => true,
            ExprKind::Convert(c, _) => matches!(c, Conversion::ToString),
            _ => false,
        };
        if !works || !self.0.derive(e) {
            write::walk_expr(self, e);
        }
    }
}
