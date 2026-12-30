//! Files whose path is computed, such as `asset("photos/$name")`.
//!
//! Such a call stays in the program until all code is there. Then [`mosaic_ir::opt::paths`] finds out which paths come out, [`Opener`] opens
//! them, and [`Checker::put_files_in`] writes what was found into the program: in place of the call if there is one path, and otherwise as a
//! table with what each path gives, in which the program looks up the path. So nothing after the checker sees a path that isn't known.
//!
//! Files with values need the checker, which can't be asked while something is evaluated. Those are read between two rounds: in the first one it is
//! found out which files are wanted, and in the next one they are known. That one can want others, such as one that is named in the first.

mod unknown;

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use mosaic_base::{Diagnostic, IndexVec, Span, Symbol};
use mosaic_ir::opt::evaluate::{Evaluator, Files, Opening};
use mosaic_ir::opt::paths::{Unknown, find};
use mosaic_ir::visit::{VisitorMut, write};
use mosaic_ir::{Code, Const, Expr, ExprKind, FuncId, Global, GlobalId, Ty, TyId, TypeTable};

use crate::assets::{Asset, Seen, Wanted, Written, shipped};
use crate::checker::Checker;
use crate::decl::ModuleId;
use crate::hash::{Map, Set};
use crate::project::{PackageId, Project};

/// How many wrong paths of one call are reported.
const MOST_WRONG: usize = 3;

/// What is said about a wrong path that is one of several.
const EVERY: &str = "every path that can come out is read, also one that an `if` leaves out; `filter` the list to leave some out";

/// A call whose path isn't written out.
#[derive(Clone, Copy)]
pub(crate) struct Computed {
    pub func: FuncId,
    pub wanted: Wanted,
    /// The type of what it gives.
    pub ty: TyId,
    /// Where the path is.
    pub path: Span,
    /// The path is written as an `if` or a `match`.
    pub is_choice: bool,
}

/// What a call opens: its function, the type of what it gives, and the path in a package.
type Key = (FuncId, TyId, PackageId, String);

/// Opens files whose path is computed, and remembers what each call opened.
pub(crate) struct Opener<'a> {
    project: &'a Project,
    /// The functions that open files, as far as they are called with a computed path.
    funcs: Vec<FuncId>,
    /// The calls, by their places.
    calls: Map<Span, Computed>,
    /// Some text has the address of a picture in it, which is an address only while the program runs.
    pub has_addresses: bool,
    /// What the checker has read between two rounds. `None` if it is wrong, which was reported.
    read: Map<Key, Option<Expr>>,
    state: Mutex<State>,
}

#[derive(Clone, Default)]
struct State {
    /// What each path gives. `None` if it is wrong.
    known: Map<Key, Option<Expr>>,
    /// What the checker has to read, with a call that wants it.
    wanted: BTreeMap<Key, Wish>,
    /// What each call opened, by path.
    opened: Map<Span, BTreeMap<String, (PackageId, Expr)>>,
    /// How many paths of each call are wrong.
    wrong: Map<Span, usize>,
    seen: Vec<Seen>,
    assets: Vec<Asset>,
    /// With the call, if the path is made around it and not by whoever calls the function that it is in.
    problems: Vec<(Option<Span>, Diagnostic)>,
}

/// A call that opens a file with values.
#[derive(Clone, Copy)]
struct Wish {
    call: Span,
    computed: Computed,
    /// What is outside of the library and leads to the call.
    place: Span,
}

impl Clone for Opener<'_> {
    fn clone(&self) -> Self {
        Self {
            project: self.project,
            funcs: self.funcs.clone(),
            calls: self.calls.clone(),
            has_addresses: self.has_addresses,
            read: self.read.clone(),
            state: Mutex::new(self.state().clone()),
        }
    }
}

impl<'a> Opener<'a> {
    pub fn new(project: &'a Project) -> Self {
        Self {
            project,
            funcs: Vec::new(),
            calls: Map::default(),
            has_addresses: false,
            read: Map::default(),
            state: Mutex::default(),
        }
    }

    /// Goes on with a project that has the same library.
    pub fn turn_to(&mut self, project: &'a Project) {
        self.project = project;
    }

    /// Adds a call.
    pub fn add(&mut self, call: Span, computed: Computed) {
        if !self.funcs.contains(&computed.func) {
            self.funcs.push(computed.func);
        }
        self.calls.insert(call, computed);
    }

    /// Whether every path in the program is written out.
    pub fn is_empty(&self) -> bool {
        self.calls.is_empty()
    }

    /// Whether some path has led to a file that the checker has to read.
    pub fn wants_more(&self) -> bool {
        !self.state().wanted.is_empty()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The last of these places that isn't in the library.
    fn outside(&self, places: impl DoubleEndedIterator<Item = Span>) -> Option<Span> {
        places.rev().find(|place| !self.project.is_std(place.file))
    }
}

impl Files for Opener<'_> {
    fn opens(&self, func: FuncId) -> bool {
        self.funcs.contains(&func)
    }

    fn is_computed(&self, call: Span) -> bool {
        self.calls.contains_key(&call)
    }

    fn open(&self, opening: &Opening<'_>) -> Option<Expr> {
        let computed = self.calls.get(&opening.span)?;
        // A function of the library opens the files of the package that calls it.
        let calls = opening.calls.iter().copied().chain([opening.span]);
        let place = self.outside(calls).unwrap_or(opening.span);
        let package = self.project.package_of(place.file);
        let mut state = self.state();
        let key = (opening.func, computed.ty, package, opening.path.to_owned());
        let found = match self.read.get(&key).or_else(|| state.known.get(&key)) {
            Some(known) => known.clone(),
            None => {
                let written = Written {
                    project: self.project,
                    package,
                    path: opening.path,
                    literal: computed.path,
                    wanted: computed.wanted,
                    seen_from: None,
                };
                state.seen.extend(written.see());
                if computed.wanted.has_type() && written.problem().is_none() {
                    let call = opening.span;
                    let wish = Wish {
                        call,
                        computed: *computed,
                        place,
                    };
                    // The calls come in any order, and what is said about the files is the same each time.
                    let first = state.wanted.entry(key).or_insert(wish);
                    if (call.file, call.start) < (first.call.file, first.call.start) {
                        *first = wish;
                    }
                    return None;
                }
                let made = read(opening.func, written, &mut state.assets);
                let found = made.map(|made| Expr::new(made, computed.ty, computed.path));
                let found = found.map_err(|problem| self.wrong(&mut state, *problem, opening));
                state.known.insert(key, found.clone().ok());
                found.ok()
            }
        }?;
        let opened = state.opened.entry(opening.span).or_default();
        let known = opened
            .entry(opening.path.to_owned())
            .or_insert_with(|| (package, found.clone()));
        if known.0 != package {
            let message = format!("two packages open `{}` through this call", opening.path);
            let problem = Diagnostic::error("asset.constant", place, message);
            state.problems.push((None, problem));
            return None;
        }
        Some(found)
    }
}

impl Opener<'_> {
    /// Keeps a problem with a path, which is about a string that is written out nowhere.
    fn wrong(&self, state: &mut State, mut problem: Diagnostic, opening: &Opening<'_>) {
        let count = state.wrong.entry(opening.span).or_default();
        *count += 1;
        if *count > MOST_WRONG {
            return;
        }
        let path = opening.path;
        let path = format!("`{path}`");
        if !problem.message.contains(&path) {
            problem.message = format!("{path}: {}", problem.message);
        }
        for fix in std::mem::take(&mut problem.fixes) {
            let better = fix.edits.into_iter().map(|edit| edit.text);
            let better = better.map(|text| format!("there is `{}`", text.trim_matches('"')));
            problem.notes.extend(better);
        }
        let calls = opening.calls.iter().copied();
        let caller = self.outside(calls.filter(|call| !is_around(*call, opening.span)));
        if self.project.is_std(problem.span.file) {
            problem.span = caller.unwrap_or(problem.span);
        } else if let Some(caller) = caller {
            problem = problem.label(caller, "the path comes from here");
        }
        let own = caller.is_none().then_some(opening.span);
        state.problems.push((own, problem));
    }
}

fn is_around(outer: Span, inner: Span) -> bool {
    outer.file == inner.file && outer.start <= inner.start && inner.end <= outer.end
}

/// How the function is called that opens something.
pub(crate) fn called(wanted: Wanted) -> String {
    if wanted == Wanted::Texts {
        return "markdown.files".to_owned();
    }
    let member = match wanted {
        Wanted::Picture | Wanted::Model | Wanted::Media | Wanted::Icon | Wanted::Texts => "",
        Wanted::Text => ".text",
        Wanted::Bytes => ".bytes",
        Wanted::Names => ".names",
        Wanted::Value => ".value",
    };
    format!("asset{member}")
}

/// What a function gives for a path that is known. Files that the program has to come with are added to `assets`.
pub(crate) fn read(
    func: FuncId,
    place: Written<'_>,
    assets: &mut Vec<Asset>,
) -> Result<ExprKind, Box<Diagnostic>> {
    let constant = |text| {
        let text = ExprKind::Const(Const::Str(text));
        Expr::new(text, TypeTable::STR, place.literal)
    };
    match place.wanted {
        Wanted::Text => Ok(ExprKind::Const(Const::Str(place.read_text()?))),
        Wanted::Bytes => Ok(ExprKind::Const(Const::Bytes(place.read_bytes()?.into()))),
        // These need the checker, which says itself what is wrong in them.
        Wanted::Value | Wanted::Texts | Wanted::Model | Wanted::Media => match place.problem() {
            Some(problem) => Err(Box::new(problem)),
            None => Ok(ExprKind::Error),
        },
        Wanted::Names => {
            let names = place.read_names()?.into_iter().map(constant);
            Ok(ExprKind::List(names.collect()))
        }
        Wanted::Picture | Wanted::Icon => {
            if let Some(problem) = place.problem() {
                return Err(Box::new(problem));
            }
            let name = constant(shipped(place.project, place.package, place.path, assets));
            Ok(ExprKind::Call(func, Vec::new(), vec![name]))
        }
    }
}

/// What makes a table: the function, the type of what it gives, and the files with their packages.
type Table = (FuncId, TyId, Vec<(PackageId, String)>);

/// What is written in place of a call.
enum With {
    /// It gives the same each time.
    Always(Expr),
    /// What it gives for each path is in this constant.
    Table(GlobalId),
    /// It is wrong, which was reported.
    Wrong,
}

impl Checker<'_> {
    /// The evaluator for constants, which opens files if some path has to be computed.
    pub fn evaluator(&self) -> Evaluator<'_> {
        let evaluator = Evaluator::new(&self.program, crate::consts::STEPS);
        match self.opener.is_empty() && !self.opener.has_addresses {
            true => evaluator,
            false => evaluator.with_files(&self.opener),
        }
    }

    /// Opens all files whose path is computed, and gives what isn't known.
    pub fn open_files(&self, evaluator: &mut Evaluator<'_>) -> Vec<Unknown> {
        if self.opener.is_empty() {
            return Vec::new();
        }
        let effects = mosaic_ir::effects::analyze(&self.program);
        find(evaluator, &self.opener, &effects)
    }

    /// Reads the files with values that some path has led to. Then [`Self::open_files`] has to be asked again, and what it said doesn't count.
    pub fn read_wanted(&mut self) {
        let mut state = self.opener.state();
        let wanted = std::mem::take(&mut state.wanted);
        // What is wrong is found again.
        state.known.retain(|_, known| known.is_some());
        state.problems.clear();
        state.wrong.clear();
        state.opened.clear();
        drop(state);
        for (key, wish) in wanted {
            let (_, ty, package, path) = &key;
            let file = Written {
                project: self.project,
                package: *package,
                path,
                literal: wish.computed.path,
                wanted: wish.computed.wanted,
                seen_from: None,
            };
            let module = self
                .module_of(wish.place)
                .or_else(|| self.module_of(wish.call));
            let found = module.and_then(|module| self.read_typed(module, file, *ty, wish.place));
            self.opener.read.insert(key, found);
        }
        self.used_code();
    }

    fn module_of(&self, place: Span) -> Option<ModuleId> {
        let mut modules = self.modules.iter_enumerated();
        let found = modules.find(|(_, module)| module.file == place.file);
        found.map(|(id, _)| id)
    }

    /// Writes what was opened into the program, and reports what went wrong.
    pub fn put_files_in(&mut self, unknown: &[Unknown]) {
        if self.opener.is_empty() {
            return;
        }
        let mut state = self.take_files();
        let found: Vec<Diagnostic> = unknown
            .iter()
            .filter_map(|u| self.unknown_path(u))
            .collect();
        self.diagnostics.extend(found);

        let is_wrong: Set<Span> = unknown.iter().map(|unknown| unknown.call).collect();
        let is_wrong = |call: &Span| is_wrong.contains(call) || state.wrong.contains_key(call);
        let calls: Vec<(Span, Computed)> =
            (self.opener.calls.iter().map(|(call, c)| (*call, *c))).collect();
        // Hashing gives them in any order, and the program is the same each time.
        let mut calls: Vec<_> = calls
            .into_iter()
            .filter(|(call, _)| !is_wrong(call))
            .collect();
        calls.sort_by_key(|(call, _)| (call.file, call.start, call.end));
        let mut with = Map::default();
        // Several calls can open the same files.
        let mut tables: Map<Table, GlobalId> = Map::default();
        for (call, computed) in calls {
            let opened = state.opened.remove(&call).unwrap_or_default();
            let instead = match opened.len() {
                1 => {
                    let mut files = opened.into_values().map(|(_, file)| With::Always(file));
                    files.next().unwrap_or(With::Wrong)
                }
                _ => {
                    let files = opened.iter().map(|(path, (of, _))| (*of, path.clone()));
                    let key = (computed.func, computed.ty, files.collect());
                    let table = tables.entry(key);
                    With::Table(*table.or_insert_with(|| self.table(call, computed, opened)))
                }
            };
            with.insert(call, instead);
        }
        let lookup = self.lang.asset_opened;
        let calls = &self.opener;
        let mut put = PutIn {
            calls,
            with,
            types: self
                .program
                .globals
                .iter()
                .map(|global| global.ty)
                .collect(),
            lookup,
        };
        write::walk_program(&mut put, &mut self.program);
    }

    /// Reports what was wrong with files since the last time, and keeps what the program depends on and comes with.
    pub fn close_files(&mut self) {
        self.take_files();
    }

    fn take_files(&mut self) -> State {
        let mut state = std::mem::take(&mut *self.opener.state());
        let problems = std::mem::take(&mut state.problems);
        let paths = |call: &Span| {
            let opened = state.opened.get(call).map_or(0, BTreeMap::len);
            opened + state.wrong.get(call).copied().unwrap_or_default()
        };
        for (call, problem) in problems {
            self.diagnostics.push(match call {
                Some(call) if paths(&call) > 1 => problem.note(EVERY),
                _ => problem,
            });
        }
        for seen in std::mem::take(&mut state.seen) {
            if !self.seen.contains(&seen) {
                self.seen.push(seen);
            }
        }
        for asset in std::mem::take(&mut state.assets) {
            if !self.assets.contains(&asset) {
                self.assets.push(asset);
            }
        }
        state
    }

    /// Makes a constant with what each path gives.
    fn table(
        &mut self,
        call: Span,
        computed: Computed,
        opened: BTreeMap<String, (PackageId, Expr)>,
    ) -> GlobalId {
        let ty = self.ty(Ty::Map(TypeTable::STR, computed.ty));
        let entries = opened.into_iter().map(|(path, (_, file))| {
            let path = ExprKind::Const(Const::Str(Symbol::new(&path)));
            (Expr::new(path, TypeTable::STR, computed.path), file)
        });
        let table = ExprKind::Map(entries.collect());
        self.program.globals.push(Global {
            name: Symbol::new("files"),
            ty,
            value: Code::constant(Expr::new(table, ty, computed.path)),
            span: call,
        })
    }
}

/// Puts what was opened in the place of the calls.
struct PutIn<'p, 'a> {
    calls: &'p Opener<'a>,
    with: Map<Span, With>,
    /// The type of each constant.
    types: IndexVec<GlobalId, TyId>,
    /// The function that looks up a path in a table.
    lookup: Option<FuncId>,
}

impl VisitorMut for PutIn<'_, '_> {
    fn expr(&mut self, e: &mut Expr) {
        write::walk_expr(self, e);
        let ExprKind::Call(func, _, path) = &mut e.kind else {
            return;
        };
        if !self.calls.opens(*func) || !self.calls.is_computed(e.span) {
            return;
        }
        let wrong = Expr::new(ExprKind::Error, e.ty, e.span);
        *e = match (self.with.get(&e.span), self.lookup, path.pop()) {
            // It has the place of the path, so that nobody takes it for a call whose path is still to be found out.
            (Some(With::Always(file)), ..) => file.clone(),
            (Some(With::Table(table)), Some(lookup), Some(path)) => {
                let table = Expr::new(ExprKind::Global(*table), self.types[*table], path.span);
                let call = ExprKind::Call(lookup, vec![e.ty], vec![table, path]);
                Expr::new(call, e.ty, e.span)
            }
            _ => wrong,
        };
    }
}
