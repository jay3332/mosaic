//! What every part of the generator looks at: the program, and everything that was decided about it before any text is written.

use std::collections::BTreeSet;
use std::sync::Mutex;

use crate::maps::{HashMap, HashSet};

use crate::known::Known;
use crate::parallel::beside;
use mosaic_base::{IndexVec, SourceMap, Span, Symbol};
use mosaic_ir::effects::{self, Effects};
use mosaic_ir::uses::Calls;
use mosaic_ir::{Code, EnumId, FuncBody, FuncId, GlobalId, Optimize, Program, StructId, Ty, TyId};

use crate::analysis::Analysis;
use crate::circles::Circles;
use crate::code::value::Fx;
use crate::code::{closure, function};
use crate::names::{self, Names};
use crate::services::Services;
use crate::target::Target;
use crate::types::layout::{Layouts, Repr};

/// What to make.
#[derive(Clone, Debug)]
pub struct Options {
    /// Where the program will run.
    pub target: Target,
    /// What release builds favor. Chooses flags, and how much is written out.
    pub optimize: Optimize,
    /// For people who are writing the program: C lines point to the source, and functions are spread over files, so that a small change
    /// compiles fast.
    pub develop: bool,
    /// Finds wrong use of memory and what C leaves undefined, while the program runs.
    pub sanitize: bool,
    /// What the core checks about itself: counts of blocks, and functions that are kept by mistake.
    pub check_core: bool,
    /// Functions that other C files call, besides `main`.
    pub exports: Vec<FuncId>,
    /// Versions of kernels that measuring has shown to be not worth having: functions of [`mosaic_ir::Kernel::impls`].
    pub without: Vec<FuncId>,
    /// For WebAssembly: a page runs the program, which paints into a canvas there.
    pub page: bool,
    /// A program that runs its tests: what [`crate::testing::prepare`] gave is among the roots.
    pub tests: bool,
    /// What is made when it isn't a program.
    pub library: Option<Linked>,
    /// What a program with a window is painted with.
    pub renderer: Renderer,
    /// Lets a graphics card compute kernels with `impl gpu`, for programs that are linked with the feature `kernels` of the library.
    pub kernels: bool,
    /// Names that nothing in the C gets.
    pub reserved: Vec<String>,
    /// Makes `T_show` for the results of the exported functions, for the tests of this crate.
    pub show_results: bool,
    /// Lets threads do every loop in pieces that can be cut, however little it does, for the same tests.
    pub cut_all: bool,
}

/// What a program with a window is painted with: `renderer` in `mosaic.toml`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Renderer {
    /// The graphics card if [`crate::whole::Card`] has a reason for it.
    #[default]
    Auto,
    /// The graphics card, and the processor on computers that have none.
    Gpu,
    /// The processor alone. The program doesn't have the renderer for cards.
    Software,
}

impl Options {
    /// For a program that is finished.
    pub fn release(target: Target, optimize: Optimize) -> Self {
        Self {
            target,
            optimize,
            develop: false,
            sanitize: false,
            check_core: false,
            exports: Vec::new(),
            without: Vec::new(),
            page: false,
            tests: false,
            library: None,
            renderer: Renderer::Auto,
            kernels: false,
            reserved: Vec::new(),
            show_results: false,
            cut_all: false,
        }
    }
    /// For a program that is being written.
    pub fn develop(target: Target) -> Self {
        Self {
            develop: true,
            ..Self::release(target, Optimize::Balanced)
        }
    }
}

/// How other programs get a library.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Linked {
    /// It becomes a part of the program: `libmusic.a`.
    Static,
    /// The system loads it when the program starts: `libmusic.so`.
    Shared,
}

/// How a function takes one of its parameters.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Param {
    /// The caller keeps its owner until the call returns.
    Lent,
    /// The function takes the owner over.
    Given,
    /// A pointer to a variable that the function changes.
    Changed,
    /// Two parameters in C: the first item of a list and how many there are. The function only looks at them, so a part of a list needs no
    /// copy. See `lent.rs`.
    Part,
}

/// The program and what is known about it.
pub struct Cx<'p> {
    /// What to translate.
    pub program: &'p Program,
    /// The text of the program, for lines.
    pub sources: &'p SourceMap,
    /// What to make.
    pub options: &'p Options,
    /// Types in C.
    pub layouts: Layouts,
    /// Every name that is taken.
    pub(crate) names: Names,
    /// Types that stand in JSON in a way of their own.
    pub json_forms: mosaic_ir::json::JsonForms,
    /// Names of functions.
    pub funcs: IndexVec<FuncId, String>,
    /// Names of constants.
    pub globals: IndexVec<GlobalId, String>,
    /// What calls do.
    pub calls: Calls<'p>,
    /// Checks that can be left out.
    pub proofs: Known<'p>,
    /// What functions read and change.
    pub effects: Effects,
    /// Who calls whom, and who takes what over.
    pub analysis: Analysis,
    /// Works in the background that run on another thread, by their functions.
    pub(crate) apart: HashMap<FuncId, crate::background::Work>,
    /// The loops that several threads do together. See [`crate::background::pieces`].
    pub(crate) pieces: HashSet<FuncId>,
    /// What the works call that run on other threads.
    pub(crate) in_works: HashSet<FuncId>,
    /// Services that are only functions.
    pub services: Services,
    /// Values that can refer to themselves.
    pub(crate) circles: Circles,
    /// Calls of foreign and library functions, for those that are used as values.
    pub wrappers: HashMap<FuncId, Code>,
    /// What calling a value of each function type can do.
    pub values_fx: HashMap<TyId, Fx>,
    /// Names of the functions that work on lanes.
    pub lane_names: HashSet<String>,
    /// Functions of the library that need the tables of the program's languages, as far as something calls them.
    pub(crate) language_calls: Mutex<BTreeSet<&'static str>>,
}

/// Endings of names that are made for types and functions. Functions of the program with such a name get a `_`.
const MADE: &[&str] = &[
    "answer",
    "appear",
    "arrange",
    "as_view",
    "ask",
    "at",
    "call",
    "called",
    "calls",
    "cells",
    "change",
    "close",
    "concat",
    "contains",
    "copy",
    "cut",
    "data",
    "decode",
    "disappear",
    "done",
    "dress",
    "dress_cx",
    "drop",
    "drop_all",
    "drop_at",
    "drop_entries",
    "drop_fn",
    "drop_result",
    "drop_some",
    "each",
    "each_kind",
    "entry",
    "eq",
    "eq_at",
    "events",
    "fetch",
    "find",
    "fn",
    "free",
    "function",
    "get",
    "given",
    "global",
    "hash",
    "hash_at",
    "insert",
    "item",
    "item_type",
    "keep",
    "keep_all",
    "keep_at",
    "keep_entries",
    "keep_some",
    "keys",
    "kind",
    "leave",
    "list",
    "loading",
    "made",
    "make",
    "mark",
    "mark_at",
    "mounted",
    "names",
    "new",
    "nodes",
    "of",
    "on",
    "op_kind",
    "open",
    "order",
    "own",
    "pack",
    "paint",
    "pixel",
    "places",
    "props",
    "provided",
    "push",
    "put",
    "read",
    "read_key",
    "remove",
    "resized",
    "result",
    "rules",
    "same",
    "same_at",
    "same_key",
    "same_key_at",
    "seek",
    "set",
    "set_some",
    "shader",
    "show",
    "slice",
    "some_type",
    "spread",
    "start",
    "states",
    "tell",
    "theme",
    "tokens",
    "told",
    "type",
    "unpack",
    "update",
    "use",
    "value",
    "values",
    "view",
    "see",
    "visit",
    "waiting",
    "watch",
    "write",
    "write_key",
];

impl<'p> Cx<'p> {
    /// Looks at a program that went through [`mosaic_ir::mono`] and [`mosaic_ir::opt`].
    pub fn new(program: &'p Program, sources: &'p SourceMap, options: &'p Options) -> Self {
        // Four that need nothing of each other, and take most of the time for large programs.
        let (proofs, calls, effects, services, (layouts, funcs, globals, names)) =
            std::thread::scope(|scope| {
                let proofs = beside(scope, || Known::of(program, !options.develop));
                let calls = beside(scope, || Calls::of(program));
                let effects = beside(scope, || {
                    (
                        effects::analyze(program),
                        Services::of(program, options.tests),
                    )
                });
                let mut names = Names::default();
                options.reserved.iter().for_each(|name| names.reserve(name));
                let layouts = Layouts::new(program, sources, &mut names);
                let funcs = func_names(program, &mut names);
                let globals = program
                    .globals
                    .iter()
                    .map(|g| names.unique(func_name(g.name.as_str())))
                    .collect();
                let (effects, services) = effects();
                let named = (layouts, funcs, globals, names);
                (proofs(), calls(), effects, services, named)
            });
        let analysis = Analysis::of(
            program,
            &calls,
            &proofs,
            &layouts,
            &services,
            &options.exports,
            options.develop,
        );
        let wrappers = function::wrappers(program, &analysis);
        let circles = Circles::of(program, &layouts, &services);
        let values_fx = HashMap::default();
        let mut cx = Self {
            program,
            sources,
            options,
            json_forms: mosaic_ir::json::JsonForms::of(program),
            layouts,
            names,
            funcs,
            globals,
            calls,
            proofs,
            effects,
            analysis,
            apart: HashMap::default(),
            pieces: HashSet::default(),
            in_works: HashSet::default(),
            services,
            circles,
            wrappers,
            values_fx,
            lane_names: HashSet::default(),
            language_calls: Mutex::default(),
        };
        cx.values_fx = closure::values_fx(&cx);
        (cx.apart, cx.in_works) = crate::background::apart(&cx);
        cx.pieces = crate::background::pieces(&cx);
        if program.kernels.iter().any(|k| !k.impls.is_empty()) {
            cx.lane_names = program
                .funcs
                .iter_enumerated()
                .filter(|(id, _)| cx.has_lanes(*id))
                .map(|(id, _)| cx.funcs[id].clone())
                .collect();
        }
        cx
    }

    /// Whether a function gets the instance of the component or service that it belongs to.
    pub fn has_instance(&self, func: FuncId) -> bool {
        self.services.has_instance(func)
    }

    /// Whether a function is the built-in one with this name.
    pub fn is_intrinsic(&self, func: FuncId, name: &str) -> bool {
        matches!(&self.program.funcs[func].body, FuncBody::Intrinsic(of) if of.as_str().eq_ignore_ascii_case(name))
    }

    /// `MOS_AT(3, 14)`: a place in the source for messages.
    pub fn at(&self, span: Span) -> String {
        match self.line(span) {
            Some((file, line)) => format!("MOS_AT({file}, {line})"),
            None => "0".into(),
        }
    }

    /// The number of the file and the line.
    pub fn line(&self, span: Span) -> Option<(u32, u32)> {
        let file = span.file;
        if file.0 as usize >= self.sources.iter().count() || file.0 as usize >= 1 << 12 {
            return None;
        }
        let line = self.sources.file(file).line_index(span.start) as u32 + 1;
        Some((file.0, line.min((1 << 20) - 1)))
    }

    /// How a function takes each parameter, without captures.
    pub fn params(&self, func: FuncId) -> &[Param] {
        &self.analysis.params[func]
    }

    /// The names of the functions that give default values of fields.
    pub fn default_name(&self, of: StructId, field: u32) -> String {
        let name = names::plain(self.program.structs[of].name.as_str());
        format!(
            "{name}_{}_default_{}",
            of.0,
            self.layouts.field_name(of, field)
        )
    }

    /// The names of those for parts of cases.
    pub fn part_default_name(&self, of: EnumId, case: u32, part: u32) -> String {
        let name = names::plain(self.program.enums[of].name.as_str());
        format!("{name}_{}_default_{case}_{part}", of.0)
    }

    /// The name of a string that is written in the program.
    pub fn text_name(text: Symbol) -> String {
        let text = text.as_str();
        let mut short: String = text.chars().take(24).collect();
        short = names::plain(&short);
        if short == text {
            format!("s_{text}")
        } else {
            format!("s_{short}_{:x}", names::hash(text) as u32)
        }
    }

    /// Whether functions give nothing for this type.
    pub fn is_unit(&self, ty: TyId) -> bool {
        matches!(self.layouts.get(ty).repr, Repr::Unit | Repr::Nothing)
    }

    /// Whether `ty` is `never`: an expression of this type doesn't end normally.
    pub fn is_never(&self, ty: TyId) -> bool {
        matches!(self.program.types.get(ty), Ty::Never)
    }

    /// The body of a function, if it is written in Mosaic.
    pub fn body(&self, func: FuncId) -> Option<&'p mosaic_ir::Expr> {
        match &self.program.funcs[func].body {
            FuncBody::Expr(body) => Some(body),
            FuncBody::Kernel(kernel) => self.body(self.program.kernels[*kernel].reference),
            _ => None,
        }
    }
}

/// Endings of names that are made for one function.
const PARTS: &[&str] = &[
    "accepts",
    "call",
    "cancel",
    "case",
    "data",
    "done",
    "drop",
    "frame",
    "kind",
    "lanes",
    "lanes_wide",
    "over",
    "run",
    "task_kind",
    "value",
];

/// The name of each function.
fn func_names(program: &Program, names: &mut Names) -> IndexVec<FuncId, String> {
    let mut all: IndexVec<FuncId, String> = program
        .funcs
        .iter()
        .map(|f| names.unique(func_name(f.name.as_str())))
        .collect();
    // A function `load_run` beside an async function `load`.
    loop {
        let known: HashSet<&str> = all.iter().map(String::as_str).collect();
        let is_part = |name: &str| {
            PARTS.iter().any(|part| {
                name.strip_suffix(part)
                    .and_then(|n| n.strip_suffix('_'))
                    .is_some_and(|of| known.contains(of))
            })
        };
        let taken: Vec<FuncId> = all
            .iter_enumerated()
            .filter(|(_, name)| is_part(name))
            .map(|(id, _)| id)
            .collect();
        if taken.is_empty() {
            return all;
        }
        for id in taken {
            all[id] = names.unique(all[id].clone());
        }
    }
}

/// `Shape_area` for a function of a type, and `f_area` for one of a module.
fn func_name(name: &str) -> String {
    let made = names::plain(name);
    match name.rsplit_once('.') {
        Some((_, last)) if MADE.contains(&last) => format!("{made}_"),
        Some(_) if made.starts_with(|c: char| c.is_ascii_uppercase()) => made,
        _ => format!("f_{made}"),
    }
}
