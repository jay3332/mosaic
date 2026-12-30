//! Evaluates what is constant as a whole: module constants, tokens in every theme, and codes of views.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use mosaic_abi::{TEXT_SIZES, follows_text};
use mosaic_base::{BitSet, Idx};

use super::eval::{Eval, Tokens};
use super::evaluate::MOST_WORK;
use super::shape::binds_cells;
use super::value::{Value, from_expr, is_constant, size_of_text, to_expr};
use super::{Budget, OptLevel, OptOptions, Sizes};
use crate::{
    Attr, Code, Component, Const, Conversion, Expr, ExprKind, Func, FuncBody, FuncId, GlobalId,
    Pattern, Program, Rule, Spec, Theme, Token, TokenId, TyId, guards, mono, print, stacks,
    visit::{Visitor, VisitorMut, read, write},
};

/// Largest constant that is written down as data, if it isn't smaller than what it is made of.
const LARGEST: usize = 50_000;

/// Values that are the same wherever they are used.
pub(super) struct Constants {
    /// By [`GlobalId`].
    pub globals: Vec<Option<Value>>,
    /// Tokens with the same value in every theme that can be in force, by [`TokenId`].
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
        // Without themes for each size of text, whoever runs the program makes texts larger, and has to work out what is made from them.
        let grows = options.sizes == Sizes::Running
            && (program.app.as_ref()).is_some_and(|app| app.follows_text_size);
        let growing = if grows {
            growing(program)
        } else {
            BitSet::new()
        };
        let sizes = is_first && options.sizes == Sizes::Each && has_sizes(program);
        let contrast = is_first.then(|| contrast(program, sizes)).flatten();
        let written = (sizes || contrast.is_some()).then(|| program.themes.raw.clone());
        let mut themes = fold_themes(program, &globals, &work, &growing);
        if let Some(written) = written {
            let more = contrast.map(|token| with_contrast(&written, token));
            if options.sizes == Sizes::Running && options.level == OptLevel::Dev {
                // Hardly anybody looks at these, so whoever runs the program works out what it needs.
                program.themes.raw.extend(more.into_iter().flatten());
            } else {
                let count = written.len();
                let mut sets = vec![(written, program.themes.raw.clone())];
                if let Some(more) = more {
                    program.themes.raw = more.clone();
                    fold_themes(program, &globals, &work, &growing);
                    sets.push((more, std::mem::take(&mut program.themes.raw)));
                }
                add_sets(program, sets, sizes);
                if sizes && let Some(app) = &mut program.app {
                    app.size_themes = count as u32;
                }
                themes = fold_themes(program, &globals, &work, &growing);
            }
        }
        let count = program.tokens.len();
        // An exploration can change tokens.
        let fixed =
            options.level == OptLevel::Release && program.explores.is_empty() && !themes.is_empty();
        let mut tokens = vec![None; count];
        if fixed {
            let used: Vec<_> = (themes_in_use(program).iter().map(|i| &themes[i])).collect();
            for (i, token) in tokens.iter_mut().enumerate() {
                let first = used[0][i].as_ref().filter(|v| v.is_data());
                let everywhere =
                    |v: &&Value| (used.iter()).all(|t| t[i].as_ref().is_some_and(|w| w.same(v)));
                let first = first.filter(|_| !growing.contains(i));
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
            // Themes that haven't been worked out get what the value is made from.
            let values = values.into_iter().chain(std::iter::repeat(expr.clone()));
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

/// The themes that can be in force somewhere: those of the app, and those that the program names. A theme that is only declared doesn't
/// count, such as `TerminalTheme` in a program for windows, where each length is another one than in all other themes.
fn themes_in_use(program: &Program) -> BitSet {
    let all = || program.themes.indices().map(Idx::index).collect();
    let Some(app) = &program.app else {
        return all();
    };
    let named = stacks::named(program);
    // `theme.dark` of a theme that is only known while running is one that the program doesn't have as such.
    if named.iter().any(|(_, form)| form.is_some()) {
        return all();
    }
    let named = named.iter().map(|(theme, _)| *theme);
    [
        app.theme,
        app.dark_theme,
        app.terminal_theme,
        app.terminal_dark_theme,
    ]
    .into_iter()
    .chain(named)
    .flat_map(|theme| app.in_each_size(theme))
    .map(Idx::index)
    .collect()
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
        if !is_written && is_small(&value, &code.expr) {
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

/// Whether a value can be written down as data in place of the code that it is made of.
pub(super) fn is_small(value: &Value, code: &Expr) -> bool {
    value.size(LARGEST).is_some() || value.size(size_of(code)).is_some()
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

/// Evaluates every token in every theme. What is made from `growing` tokens stays as it is written.
fn fold_themes(
    program: &mut Program,
    globals: &[Option<Value>],
    work: &Work<'_>,
    growing: &BitSet,
) -> Themes {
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
            .enumerate()
            .map(|(i, (value, e))| match value {
                Some(value) if !is_constant(e) => {
                    if growing.contains(i) && !follows_text(program.tokens.raw[i].name.as_str()) {
                        return None;
                    }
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

/// The tokens and functions that code names.
#[derive(Default)]
struct Used {
    tokens: Vec<TokenId>,
    funcs: Vec<FuncId>,
}

impl Visitor for Used {
    fn token_id(&mut self, id: &TokenId) {
        self.tokens.push(*id);
    }
    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        self.funcs.push(*id);
    }
    /// Only what something calls counts.
    fn func(&mut self, _: &Func) {}
}

/// The tokens that follow the size of text, and those that are made from them in some theme.
pub fn growing(program: &Program) -> BitSet {
    // What each token is made from, also through functions.
    let made_from = |id: TokenId| {
        let mut used = Used::default();
        let values = program
            .themes
            .iter()
            .filter_map(|theme| theme.values.get(id));
        (values.chain(&program.tokens[id].derived)).for_each(|e| used.expr(e));
        let mut seen = BitSet::new();
        while let Some(id) = used.funcs.pop() {
            if seen.insert(id.index())
                && let FuncBody::Expr(body) = &program.funcs[id].body
            {
                used.expr(body);
            }
        }
        used.tokens
    };
    let all: Vec<_> = program.tokens.indices().map(made_from).collect();
    let names = program.tokens.iter().enumerate();
    let mut growing: BitSet = names
        .filter(|(_, token)| follows_text(token.name.as_str()))
        .map(|(id, _)| id)
        .collect();
    loop {
        let mut is_over = true;
        for (id, from) in all.iter().enumerate() {
            if from.iter().any(|from| growing.contains(from.index())) {
                is_over &= !growing.insert(id);
            }
        }
        if is_over {
            return growing;
        }
    }
}

/// Whether the program gets its themes for each size of text.
fn has_sizes(program: &mut Program) -> bool {
    // Compiled programs have a byte for the number of a theme.
    let is_possible = program.themes.len() * TEXT_SIZES.len() < usize::from(u8::MAX);
    let Some(app) = &mut program.app else {
        return false;
    };
    // Tests and what other programs have in them only know the usual size.
    app.follows_text_size &= is_possible && !app.windows.is_empty();
    app.follows_text_size
}

/// The token `look.high_contrast`, if the program gets its themes for more contrast, and a note in the program where these begin. `sizes` says whether it has
/// themes for each size of text. If nothing reads the token, the themes would be the same once more.
fn contrast(program: &mut Program, sizes: bool) -> Option<TokenId> {
    let token = (program.tokens.iter_enumerated())
        .find(|(_, token)| token.name == "look.high_contrast")?
        .0;
    let begin = program.themes.len() * if sizes { TEXT_SIZES.len() } else { 1 };
    let is_read = is_read(program, token);
    let is_wanted = program.usual.contrast_themes.is_some();
    let (note, is_shown) = match &mut program.app {
        Some(app) => (
            &mut app.contrast_themes,
            is_wanted || !app.windows.is_empty(),
        ),
        None => (&mut program.usual.contrast_themes, is_wanted),
    };
    if *note != Some(0) {
        return None;
    }
    // As in `has_sizes`.
    if begin * 2 >= usize::from(u8::MAX) || !is_shown || !is_read {
        *note = None;
        return None;
    }
    *note = Some(begin as u32);
    Some(token)
}

/// The tokens that whoever runs a program reads by themselves, also if its code names none.
const READ_BY_ITSELF: [&str; 7] = [
    "color.surface",
    "color.text",
    "color.focus",
    "font.body",
    "motion.enter",
    "motion.exit",
    "motion.settle",
];

/// Whether a token can make a difference: the code of the program reads it, or a token that is made from it in a theme that can be in force. A theme has
/// values for tokens that only other themes declare too, so what nobody reads doesn't count.
fn is_read(program: &mut Program, token: TokenId) -> bool {
    if program.app.is_none() {
        // Who shows its parts can ask for every theme.
        return true;
    }
    let in_force = themes_in_use(program);
    let themes = std::mem::take(&mut program.themes);
    let mut used = Used::default();
    read::walk_program(&mut used, program);
    let names = program.tokens.iter_enumerated();
    let by_itself = names.filter(|(_, token)| READ_BY_ITSELF.contains(&token.name.as_str()));
    used.tokens.extend(by_itself.map(|(id, _)| id));
    let (mut tokens, mut funcs) = (BitSet::new(), BitSet::new());
    loop {
        if let Some(id) = used.funcs.pop() {
            if funcs.insert(id.index()) {
                read::walk_func(&mut used, &program.funcs[id]);
            }
        } else if let Some(id) = used.tokens.pop() {
            if tokens.insert(id.index()) {
                let values = in_force.iter().filter_map(|i| themes.raw[i].values.get(id));
                values.for_each(|e| used.expr(e));
            }
        } else {
            break;
        }
    }
    program.themes = themes;
    tokens.contains(token.index())
}

/// Themes as they are where the person wants more contrast.
fn with_contrast(written: &[Theme], token: TokenId) -> Vec<Theme> {
    let mut more = written.to_vec();
    for theme in &mut more {
        theme.values[token].kind = ExprKind::Const(Const::Bool(true));
    }
    more
}

/// Gives a program its themes, and behind each set the same ones for each larger size of text, if it has `sizes`. Fonts and controls have their larger
/// values there, and what else is made from them is worked out again. A set is what the themes were before their values were worked out, and after it.
fn add_sets(program: &mut Program, sets: Vec<(Vec<Theme>, Vec<Theme>)>, sizes: bool) {
    program.themes.raw.clear();
    for (written, usual) in sets {
        program.themes.raw.extend(usual.iter().cloned());
        if sizes {
            add_sizes(program, &written, &usual);
        }
    }
}

fn add_sizes(program: &mut Program, written: &[Theme], usual: &[Theme]) {
    let follows: Vec<TokenId> = (program.tokens.iter_enumerated())
        .filter(|(_, token)| follows_text(token.name.as_str()))
        .map(|(id, _)| id)
        .collect();
    for step in 1..TEXT_SIZES.len() as u8 {
        for (theme, usual) in written.iter().zip(usual) {
            let mut theme = theme.clone();
            for id in &follows {
                // From the usual value: one that is made from another one is larger once, and not twice.
                let mut value = usual.values[*id].clone();
                stacks::make_larger(program, &mut value, step);
                theme.values[*id] = value;
            }
            program.themes.push(theme);
        }
    }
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

    /// Takes away what [`guards`] has put around the value of a rule, if the value turned out to be a constant or a token, which can't stop.
    /// Otherwise a view would have to ask whether there is a value each time the condition changes.
    fn unguard(&self, code: &mut Code, known: &Code) {
        let ExprKind::If(cond, value, Some(none)) = &code.expr.kind else {
            return;
        };
        let value = match &value.kind {
            ExprKind::Some(value) => value,
            _ => value,
        };
        let is_plain = matches!(value.kind, ExprKind::Token(_)) || is_constant(value);
        let written = |code: &Code, e: &Expr| print::expr(self.program, None, &code.locals, e);
        if is_plain
            && matches!(none.kind, ExprKind::None)
            && written(code, cond) == written(known, &known.expr)
        {
            *code = Code {
                needs_size: code.needs_size,
                ..Code::constant((**value).clone())
            };
        }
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

    fn rule(&mut self, rule: &mut Rule) {
        write::walk_rule(self, rule);
        if let Some(known) = guards::known(&rule.cond, true) {
            for attr in &mut rule.attrs {
                self.unguard(&mut attr.value, &known);
            }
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
