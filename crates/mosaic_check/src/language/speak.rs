//! Puts the translations into the program.
//!
//! A text with translations becomes ordinary code, so that nobody after the checker has to know about languages:
//!
//! ```text
//! let name = person.full_name()
//! match language_index(locale.tag) {
//!   case 1 => "$name hat ein Foto hinzugefügt"
//!   case _ => "$name added a photo"
//! }
//! ```
//!
//! What stands in holes is evaluated before, once and in the order of the source, because a translation can have it in another order, twice
//! or not at all. Forms for numbers and for `by` are further choices inside, see [`Choice`].

use mosaic_abi::NodeKind;
use mosaic_base::{Idx, IndexVec, Span, Symbol};
use mosaic_ir::builder::{block, eq, if_else, make, match_on, stmt, string};
use mosaic_ir::visit::{Visitor, VisitorMut, read, write};
use mosaic_ir::{
    BlockId, Code, Component, Const, Conversion, Expr, ExprKind, Func, FuncBody, FuncId, Local,
    LocalId, Pattern, Stmt, StmtKind, Ty, TypeTable, View,
};
use mosaic_locale::files::{File, Hole, Message, Part, Shown, Texts, files_for, said};
use mosaic_syntax::ast::StrPart;

use super::choice::{Choice, Test};
use super::numbers::{Known, Library, Made, Plural, number_in, number_mut};
use super::tag::language_index;
use crate::checker::{Checker, Mention};
use crate::hash::Map;
use crate::project::PackageId;

/// What is shown at a place instead of its own text.
pub(super) struct Plan {
    pub text: Message,
    pub choice: Choice<Message>,
}

impl Checker<'_> {
    /// Notes what the translations are going to call of the library. They are made when all code is checked already.
    pub fn uses_forms(&mut self) {
        if !self.notes.is_on {
            return;
        }
        let funcs = self.program.funcs.iter_enumerated();
        let called = funcs.filter(|(_, func)| Library::has(func.name.as_str()));
        for id in called.map(|(id, _)| id).collect::<Vec<_>>() {
            self.uses(Mention::Func(id));
        }
    }

    /// Puts the translations of all texts into the program. `files` are those of each package.
    pub(super) fn speak(&mut self, texts: &Texts, files: &IndexVec<PackageId, Vec<File>>) {
        let plans = self.plans(texts, files);
        if plans.is_empty() {
            return;
        }
        let current = self.program.funcs.iter_enumerated().find(|(_, func)| {
            matches!(&func.body, FuncBody::Intrinsic(name)
                if mosaic_ir::intrinsics::normalized(name.as_str()) == mosaic_ir::locale::CURRENT)
        });
        let Some((current, locale)) = current.map(|(id, func)| (id, func.ret)) else {
            return;
        };
        let mut library = Library::default();
        for (id, func) in self.program.funcs.iter_enumerated() {
            library.add(func.name.as_str(), id);
        }
        let program = &mut self.program;
        let mut speak = Speak {
            plans: &plans,
            written: &self.notes.strings,
            types: std::mem::take(&mut program.types),
            funcs: (program.funcs.iter())
                .map(|func| (func.name, func.is_pure))
                .collect(),
            made: Made {
                first: program.funcs.len(),
                funcs: Vec::new(),
            },
            library,
            plural: Plural::default(),
            languages: program.languages.clone(),
            index: None,
            tag: Expr::new(
                ExprKind::Field(
                    Box::new(make(
                        ExprKind::Call(current, Vec::new(), Vec::new()),
                        locale,
                    )),
                    0,
                ),
                TypeTable::STR,
                Span::default(),
            ),
            locals: IndexVec::new(),
            in_func: false,
            blocks: 0,
            new_blocks: Vec::new(),
        };
        // Arguments of windows are known when the program is built, so they stay as they are.
        let mut app = program.app.take();
        write::walk_program(&mut speak, program);
        for (_, provided) in app.iter_mut().flat_map(|app| &mut app.provides) {
            speak.provided(provided);
        }
        for (_, value) in app.iter_mut().flat_map(|app| &mut app.contexts) {
            speak.code(value);
        }
        let mut titles = std::mem::take(&mut self.notes.titles);
        for title in &mut titles {
            speak.code(&mut title.code);
        }
        let (types, made) = (speak.types, speak.made);
        program.app = app;
        program.types = types;
        program.funcs.raw.extend(made.funcs);
        mosaic_ir::effects::compute(program);
        self.say_titles(&titles);
    }

    /// The texts that aren't the same in all languages of the program.
    fn plans(&self, texts: &Texts, files: &IndexVec<PackageId, Vec<File>>) -> Map<Span, Plan> {
        let Some(root) = self.project.root() else {
            return Map::default();
        };
        let modules = self.modules.iter();
        let packages: Map<_, _> = modules.map(|m| (m.file, m.package)).collect();
        // The files that each language takes translations from, for each package.
        let languages = || self.program.languages.iter();
        let sources: Vec<Vec<Vec<&File>>> = languages()
            .map(|tag| {
                let files = files.iter();
                files.map(|files| files_for(files, tag.as_str())).collect()
            })
            .collect();
        let mut plans = Map::default();
        for used in texts.list() {
            let package = packages.get(&used.at.file).copied().unwrap_or(root);
            let mut choices = languages().zip(&sources).map(|(tag, files)| {
                let own = said(&files[root.index()], used);
                let found = own.or_else(|| said(&files[package.index()], used))?;
                Choice::of(used, found, tag.as_str())
            });
            let own = |choice: Option<_>| choice.unwrap_or_else(|| Choice::Is(used.text.clone()));
            let first = own(choices.next().flatten());
            let others = choices
                .enumerate()
                .map(|(i, choice)| (i as u64 + 1, Some(own(choice))));
            let choice = Choice::new(&Test::Language, others, Some(first));
            let text = used.text.clone();
            if let Some(choice) = choice.filter(|choice| *choice != Choice::Is(text.clone())) {
                plans.insert(used.at, Plan { text, choice });
            }
        }
        plans
    }
}

/// The value of a hole, as it can stand in several places.
pub(super) struct Filled {
    pub text: Expr,
    /// The number that it shows, if that decides something.
    pub number: Option<(Expr, Shown)>,
}

/// The walk over the program.
pub(super) struct Speak<'p> {
    pub plans: &'p Map<Span, Plan>,
    /// The parts of strings.
    pub written: &'p Map<Span, &'p [StrPart]>,
    pub types: TypeTable,
    /// The names of all functions, and whether they are pure. Those that are made here are, and nothing asks for their names.
    pub funcs: Vec<(Symbol, bool)>,
    pub made: Made,
    pub library: Library,
    pub plural: Plural,
    pub languages: Vec<Symbol>,
    /// The function that finds the language of a locale.
    pub index: Option<FuncId>,
    /// `locale.tag`
    pub tag: Expr,
    /// The variables of the code that is walked.
    pub locals: IndexVec<LocalId, Local>,
    /// Whether they are those of a function. Codes inside of it use them too.
    pub in_func: bool,
    /// How many blocks the component has that is walked,
    pub blocks: usize,
    /// and those that it gets.
    pub new_blocks: Vec<mosaic_ir::Block>,
}

impl VisitorMut for Speak<'_> {
    fn func(&mut self, func: &mut Func) {
        for default in func.defaults.iter_mut().flatten() {
            self.code(default);
        }
        if let FuncBody::Expr(body) = &mut func.body {
            self.locals = std::mem::take(&mut func.locals);
            self.in_func = true;
            self.expr(body);
            self.in_func = false;
            func.locals = std::mem::take(&mut self.locals);
        }
    }

    fn code(&mut self, code: &mut Code) {
        if self.in_func && code.locals.is_empty() {
            return self.expr(&mut code.expr);
        }
        let outer = std::mem::replace(&mut self.locals, std::mem::take(&mut code.locals));
        let in_func = std::mem::replace(&mut self.in_func, false);
        self.expr(&mut code.expr);
        self.in_func = in_func;
        code.locals = std::mem::replace(&mut self.locals, outer);
    }

    fn component(&mut self, comp: &mut Component) {
        self.blocks = comp.blocks.len();
        write::walk_component(self, comp);
        comp.blocks.raw.append(&mut self.new_blocks);
    }

    fn view(&mut self, block: BlockId, view: &mut View) {
        write::walk_view(self, block, view);
        if let View::Node(node) = view
            && node.kind == NodeKind::Text
            && let Some(plan) = self.plans.get(&node.span)
        {
            self.marked(block, view, plan);
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        if let ExprKind::Call(id, _, values) = &mut e.kind
            && self.name(*id) == crate::syms::sym().by
            && let [text, _] = &values[..]
            && let Some(plan) = self.plans.get(&text.span)
        {
            let has_cases = plan.has(&Test::Case);
            let case = values.pop();
            let (Some(mut case), Some(mut text)) = (case, values.pop()) else {
                return;
            };
            self.expr(&mut case);
            let is_dropped = !has_cases && self.is_calm(&case);
            self.string(&mut text, plan, (!is_dropped).then_some(case));
            *e = text;
            return;
        }
        let is_text = matches!(e.kind, ExprKind::Const(Const::Str(_)) | ExprKind::Concat(_));
        match self.plans.get(&e.span) {
            Some(plan) if is_text => self.string(e, plan, None),
            _ => write::walk_expr(self, e),
        }
    }
}

impl Plan {
    /// Whether something is asked anywhere.
    fn has(&self, test: &Test) -> bool {
        let mut found = false;
        self.choice.each_test(&mut |own| found |= own == test);
        found
    }

    /// The holes whose numbers decide something.
    pub fn numbers(choice: &Choice<impl Clone + PartialEq>) -> Vec<usize> {
        let mut found = Vec::new();
        choice.each_test(&mut |test| {
            if let Test::Exactly(hole) | Test::Form(hole, _) = test {
                found.push(*hole);
            }
        });
        found
    }

    /// Which hole of the text the `nth` hole like this is.
    pub fn hole(&self, hole: &Hole, nth: usize) -> Option<usize> {
        let same = || {
            let holes = self.text.holes().enumerate();
            holes.filter(|(_, own)| *own == hole).map(|(i, _)| i)
        };
        same().nth(nth).or_else(|| same().last())
    }

    /// Texts and the places of holes.
    pub fn parts(&self, parts: &[Part]) -> Vec<Result<String, usize>> {
        let mut all: Vec<Result<String, usize>> = Vec::with_capacity(parts.len());
        let mut before: Vec<&Hole> = Vec::new();
        for part in parts {
            match part {
                Part::Text(text) => match all.last_mut() {
                    Some(Ok(last)) => last.push_str(text),
                    _ => all.push(Ok(text.clone())),
                },
                Part::Hole(hole) => {
                    let nth = before.iter().filter(|other| **other == hole).count();
                    before.push(hole);
                    all.extend(self.hole(hole, nth).map(Err));
                }
                Part::Open(_) | Part::Close(_) => {}
            }
        }
        all
    }
}

impl Speak<'_> {
    fn name(&self, id: FuncId) -> Symbol {
        let func = self.funcs.get(id.index());
        func.map_or(Symbol::EMPTY, |func| func.0)
    }

    /// Replaces a string, after everything in its holes. `case` is what `by` gives.
    fn string(&mut self, e: &mut Expr, plan: &Plan, case: Option<Expr>) {
        let Some(written) = self.written.get(&e.span).copied() else {
            return;
        };
        let (span, ty) = (e.span, e.ty);
        let whole = std::mem::replace(e, Expr::new(ExprKind::Error, ty, span));
        let mut holes: Vec<Option<Expr>> = values(whole, written).map(Some).collect();
        for hole in holes.iter_mut().flatten() {
            self.expr(hole);
        }
        let mut lets = Vec::new();
        let is_calm = holes.iter().flatten().all(|hole| self.is_calm(hole));
        let holes = self.fill(holes, &Plan::numbers(&plan.choice), is_calm, &mut lets);
        let case = case.map(|case| self.keep(case, true, &mut lets));
        let mut value = self.choose(&plan.choice, &holes, case.as_ref(), &mut |message| {
            concat(&plan.parts(message.parts()), &holes)
        });
        if !lets.is_empty() {
            value = block(lets, value);
        }
        At(span).expr(&mut value);
        *e = value;
    }

    /// Makes values that can stand in several places. The order in which they are evaluated stays the same.
    pub fn fill(
        &mut self,
        holes: Vec<Option<Expr>>,
        numbers: &[usize],
        is_calm: bool,
        lets: &mut Vec<Stmt>,
    ) -> Vec<Option<Filled>> {
        let mut filled = Vec::with_capacity(holes.len());
        for (i, hole) in holes.into_iter().enumerate() {
            filled.push(hole.map(|mut text| {
                let shown = numbers.contains(&i).then(|| {
                    let found = number_in(&self.types, |id| self.name(id), &text);
                    found.map(|(_, shown)| shown)
                });
                let mut number = None;
                if let Some(shown) = shown.flatten()
                    && let Some(inner) = number_mut(&mut text)
                {
                    let nothing = Expr::new(ExprKind::Error, inner.ty, inner.span);
                    let value = std::mem::replace(inner, nothing);
                    *inner = self.keep(value, is_calm, lets);
                    number = Some((inner.clone(), shown));
                }
                let text = self.keep(text, is_calm, lets);
                Filled { text, number }
            }));
        }
        filled
    }

    /// Gives a value a name, if it costs something to have it twice or if it could change meanwhile.
    fn keep(&mut self, value: Expr, is_calm: bool, lets: &mut Vec<Stmt>) -> Expr {
        fn is_cheap(e: &Expr) -> bool {
            match &e.kind {
                ExprKind::Local(_)
                | ExprKind::Cell(_)
                | ExprKind::Global(_)
                | ExprKind::ServiceCell(..) => true,
                ExprKind::Convert(Conversion::ToString, of) | ExprKind::Field(of, _) => {
                    is_cheap(of)
                }
                _ => false,
            }
        }
        if matches!(value.kind, ExprKind::Const(_)) || is_calm && is_cheap(&value) {
            return value;
        }
        let (ty, span) = (value.ty, value.span);
        let local = self.locals.push(Local {
            name: Symbol::EMPTY,
            ty,
            mutable: false,
            span,
        });
        lets.push(Stmt {
            span,
            ..stmt(StmtKind::Let(local, value))
        });
        Expr::new(ExprKind::Local(local), ty, span)
    }

    /// Whether evaluating something changes nothing.
    pub fn is_calm(&self, e: &Expr) -> bool {
        struct Changes<'f>(&'f [(Symbol, bool)], bool);
        impl Visitor for Changes<'_> {
            fn expr(&mut self, e: &Expr) {
                self.1 |= match &e.kind {
                    ExprKind::Call(id, ..) => self.0.get(id.index()).is_some_and(|func| !func.1),
                    ExprKind::CallMut(..)
                    | ExprKind::CallValue(..)
                    | ExprKind::CallTrait { .. }
                    | ExprKind::CallService(..)
                    | ExprKind::Emit(..)
                    | ExprKind::Await(_)
                    | ExprKind::Spawn(_)
                    | ExprKind::Block(..) => true,
                    _ => false,
                };
                read::walk_expr(self, e);
            }
        }
        let mut changes = Changes(&self.funcs, false);
        changes.expr(e);
        !changes.1
    }

    /// The code that chooses. `leaf` makes that of one thing.
    pub fn choose<T: Clone + PartialEq>(
        &mut self,
        choice: &Choice<T>,
        holes: &[Option<Filled>],
        case: Option<&Expr>,
        leaf: &mut dyn FnMut(&T) -> Expr,
    ) -> Expr {
        let (test, arms, rest) = match choice {
            Choice::Is(value) => return leaf(value),
            Choice::By(test, arms, rest) => (test, arms, rest),
        };
        let number = |hole: usize| holes.get(hole)?.as_ref()?.number.clone();
        let mut on = match test {
            Test::Language => Some(self.language()),
            Test::Case => case.cloned(),
            Test::Exactly(hole) => number(*hole).map(|(number, shown)| match shown {
                Shown::Digits(digits) => self.library.rounded(number, digits),
                _ => number,
            }),
            Test::Form(hole, language) => {
                let form = number(*hole).map(|number| {
                    let (types, library) = (&self.types, &self.library);
                    let funcs = &mut self.made;
                    self.plural.form(types, library, funcs, language, number)
                });
                match form {
                    Some(Known::Code(form)) => Some(form),
                    Some(Known::Is(form)) => {
                        let form = form as u64;
                        let taken = arms.iter().find(|(keys, _)| keys.contains(&form));
                        let taken = taken.map_or(&**rest, |(_, then)| then);
                        return self.choose(taken, holes, case, leaf);
                    }
                    None => None,
                }
            }
        };
        let mut found = Vec::with_capacity(arms.len());
        for (keys, then) in arms {
            let keys = on
                .as_ref()
                .map(|on| self.keys(on, keys))
                .unwrap_or_default();
            if !keys.is_empty() {
                found.push((keys, self.choose(then, holes, case, leaf)));
            }
        }
        let rest = self.choose(rest, holes, case, leaf);
        match on.take() {
            Some(on) => pick(on, found, rest),
            None => rest,
        }
    }

    /// What a value is compared with. Numbers that its type doesn't have are left out.
    fn keys(&self, on: &Expr, keys: &[u64]) -> Vec<Pattern> {
        let keys = keys.iter();
        match self.types.get(on.ty) {
            Ty::Int(int) => {
                let most = int.range().1;
                let keys = keys.map(|key| i128::from(*key)).filter(|key| *key <= most);
                keys.map(|key| Pattern::Const(Const::Int(key))).collect()
            }
            Ty::Bool => keys
                .map(|key| Pattern::Const(Const::Bool(*key == 1)))
                .collect(),
            Ty::Enum(..) => keys
                .map(|key| Pattern::Variant(*key as u32, Vec::new()))
                .collect(),
            _ => keys
                .map(|key| Pattern::Const(Const::Float(*key as f64)))
                .collect(),
        }
    }

    /// The place of the language in the list of the program.
    fn language(&mut self) -> Expr {
        let index = match self.index {
            Some(index) => index,
            None => {
                let languages: Vec<&str> = self.languages.iter().map(|l| l.as_str()).collect();
                let func = language_index(&self.library, &languages);
                *self.index.insert(self.made.push(func))
            }
        };
        let values = vec![self.tag.clone()];
        make(ExprKind::Call(index, Vec::new(), values), TypeTable::INT)
    }
}

/// `if` for one key, and `match` for more.
fn pick(on: Expr, mut arms: Vec<(Vec<Pattern>, Expr)>, rest: Expr) -> Expr {
    if let [(keys, _)] = &arms[..]
        && let [Pattern::Const(key)] = &keys[..]
    {
        let key = key.clone();
        let then = arms.remove(0).1;
        return match key {
            Const::Bool(true) => if_else(on, then, rest),
            Const::Bool(false) => if_else(on, rest, then),
            key => {
                let ty = on.ty;
                if_else(eq(on, make(ExprKind::Const(key), ty)), then, rest)
            }
        };
    }
    if arms.is_empty() {
        return rest;
    }
    // Patterns have no numbers with a point.
    if on.ty == TypeTable::FLOAT {
        return arms.into_iter().rev().fold(rest, |rest, (keys, then)| {
            keys.into_iter().rev().fold(rest, |rest, key| match key {
                Pattern::Const(key) => {
                    let key = make(ExprKind::Const(key), TypeTable::FLOAT);
                    if_else(eq(on.clone(), key), then.clone(), rest)
                }
                _ => rest,
            })
        });
    }
    let arms = arms.into_iter().map(|(mut keys, then)| {
        let pattern = match keys.len() {
            1 => keys.remove(0),
            _ => Pattern::Or(keys),
        };
        (pattern, then)
    });
    match_on(on, arms.chain([(Pattern::Any, rest)]).collect())
}

/// What stands in the holes of a string.
pub(super) fn values(whole: Expr, written: &[StrPart]) -> impl Iterator<Item = Expr> {
    let values = match whole.kind {
        ExprKind::Concat(values) => values,
        _ => vec![whole],
    };
    let parts = values.into_iter().zip(written);
    parts.filter_map(|(value, part)| matches!(part, StrPart::Expr(_)).then_some(value))
}

/// Puts a text together.
pub(super) fn concat(parts: &[Result<String, usize>], holes: &[Option<Filled>]) -> Expr {
    let mut values: Vec<Expr> = Vec::with_capacity(parts.len());
    for part in parts {
        match part {
            Ok(text) => values.push(string(text)),
            Err(hole) => values.extend(holes[*hole].as_ref().map(|hole| hole.text.clone())),
        }
    }
    match values.len() {
        0 => string(""),
        1 => values.remove(0),
        _ => make(ExprKind::Concat(values), TypeTable::STR),
    }
}

/// Gives a place to all code that has none.
pub(super) struct At(pub Span);

impl VisitorMut for At {
    fn expr(&mut self, e: &mut Expr) {
        if e.span == Span::default() {
            e.span = self.0;
        }
        write::walk_expr(self, e);
    }

    fn stmt(&mut self, stmt: &mut Stmt) {
        if stmt.span == Span::default() {
            stmt.span = self.0;
        }
        write::walk_stmt(self, stmt);
    }
}
