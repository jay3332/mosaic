//! Puts the pieces of a program into files.
//!
//! Functions are translated first, each on its own and many at the same time. A file starts with the functions that belong to it; what they
//! need goes before them, and what that needs before that. So everything is there exactly when it is used, and nothing else is in the file.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use mosaic_base::{Idx, IndexVec};
use mosaic_ir::{ExternId, FuncBody, FuncId, GlobalId, StructId};

use crate::Output;
use crate::code::Problem;
use crate::code::function::{self, Made};
use crate::context::Cx;
use crate::host::Host;
use crate::items::{Item, Needs};

/// Room for the calls of the generator, which follow how deep the program is.
const STACK: usize = 512 << 20;
/// How many functions of one source file go into the same C file while a program is being written.
const IN_ONE_FILE: usize = 48;

/// A C file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    /// Its name, as in `main_1.c`.
    pub name: String,
    /// The text.
    pub text: String,
}

/// Which file each function belongs to.
struct Homes {
    funcs: Vec<u32>,
    globals: Vec<u32>,
    names: Vec<String>,
}

impl Homes {
    /// Functions of one source file stay together, and where a function goes depends on its name alone, so that a change of one leaves the other
    /// files as they are.
    fn of(cx: &Cx, funcs: &[FuncId]) -> Self {
        let mut counts: HashMap<u32, usize> = HashMap::new();
        for func in funcs {
            *counts
                .entry(cx.program.funcs[*func].span.file.0)
                .or_default() += 1;
        }
        let mut files: HashMap<(u32, u64), u32> = HashMap::new();
        let mut names = Vec::new();
        let mut place = |file: mosaic_base::FileId, name: &str| {
            let parts = counts
                .get(&file.0)
                .map_or(1, |n| n.div_ceil(IN_ONE_FILE).next_power_of_two())
                as u64;
            let part = crate::names::hash(name) % parts;
            *files.entry((file.0, part)).or_insert_with(|| {
                let path = if (file.0 as usize) < cx.sources.iter().count() {
                    cx.sources.file(file).path.to_owned()
                } else {
                    "std".to_owned()
                };
                let name = path.rsplit(['/', '\\']).next().unwrap_or("");
                let stem = mosaic_base::source::without_ending(name).unwrap_or(name);
                let stem = crate::names::plain(stem);
                names.push(if parts > 1 {
                    format!("{stem}_{}_{part}.c", file.0)
                } else {
                    format!("{stem}_{}.c", file.0)
                });
                names.len() as u32 - 1
            })
        };
        let mut of_funcs = vec![0; cx.program.funcs.len()];
        for func in funcs {
            of_funcs[func.index()] = place(cx.program.funcs[*func].span.file, &cx.funcs[*func]);
        }
        let of_globals = cx
            .program
            .globals
            .iter_enumerated()
            .map(|(id, g)| place(g.span.file, &cx.globals[id]))
            .collect();
        Self {
            funcs: of_funcs,
            globals: of_globals,
            names,
        }
    }
}

/// What was translated already.
type Lowered = IndexVec<FuncId, OnceLock<Made>>;

/// The text of a file while it is put together.
pub struct Pieces<'a> {
    /// Views.
    pub host: &'a dyn Host,
    /// What couldn't be translated.
    pub problems: Vec<Problem>,
    text: String,
    done: HashSet<Item>,
    circles: HashSet<u32>,
    lowered: &'a Lowered,
    homes: Option<(&'a Homes, u32)>,
    /// Functions that were started, and whether all of their text is there.
    funcs: HashMap<FuncId, bool>,
    declared: HashSet<Item>,
    wires: Vec<StructId>,
    foreign_names: HashSet<String>,
    foreign: Used,
}

/// Which functions of each foreign library are called.
type Used = BTreeMap<ExternId, BTreeSet<u32>>;

impl<'a> Pieces<'a> {
    fn new(host: &'a dyn Host, lowered: &'a Lowered, homes: Option<(&'a Homes, u32)>) -> Self {
        Self {
            host,
            problems: Vec::new(),
            text: String::new(),
            done: HashSet::new(),
            circles: HashSet::new(),
            lowered,
            homes,
            funcs: HashMap::new(),
            declared: HashSet::new(),
            wires: Vec::new(),
            foreign_names: HashSet::new(),
            foreign: BTreeMap::new(),
        }
    }

    /// Adds text as it is.
    pub fn push(&mut self, text: &str) {
        self.text.push_str(text);
    }

    /// Adds a function.
    pub fn push_function(&mut self, text: &str) {
        if !self.text.is_empty() && !self.text.ends_with("\n\n") {
            self.text.push('\n');
        }
        self.text.push_str(text);
        self.text.push('\n');
    }

    /// The structs of foreign libraries that are there: each function declares them again, so they are only kept by name.
    pub(crate) fn wires(&mut self) -> &mut Vec<StructId> {
        &mut self.wires
    }

    /// Whether something for a foreign library wasn't declared yet.
    pub(crate) fn declare_foreign(&mut self, name: &str) -> bool {
        self.foreign_names.insert(name.to_owned())
    }

    /// Notes that the program calls a foreign function.
    pub(crate) fn use_foreign(&mut self, library: ExternId, function: u32) {
        self.foreign.entry(library).or_default().insert(function);
    }

    /// Notes that something is there.
    pub fn done(&mut self, item: Item) {
        self.done.insert(item);
    }

    /// Whether the types of this circle weren't written yet.
    pub fn start_circle(&mut self, circle: u32) -> bool {
        self.circles.insert(circle)
    }

    /// Makes sure that all of these are there.
    pub fn need_all(&mut self, cx: &Cx, needs: &Needs) {
        for item in needs.iter() {
            self.need(cx, item);
        }
    }

    /// Makes sure that something is there, with everything that it needs.
    pub fn need(&mut self, cx: &Cx, item: Item) {
        match item {
            Item::Func(func) => return self.need_function(cx, func),
            Item::Global(id) if self.is_elsewhere(cx, id) => return self.declare_global(cx, id),
            _ => {}
        }
        if !self.done.insert(item) {
            return;
        }
        match item {
            Item::Type(ty) => cx.define_type(self, ty),
            Item::Box(ty) => cx.define_box(self, ty),
            Item::Kind(ty) => cx.define_kind(self, ty),
            Item::Some(ty) => cx.define_some(self, ty),
            Item::Op(ty, crate::items::Op::Decode) => cx.define_decode(self, ty),
            Item::Op(ty, op) => cx.define_op(self, ty, op),
            Item::At(ty, op) => cx.define_at(self, ty, op),
            Item::MapList(map, part, list) => cx.define_map_list(self, map, part, list),
            Item::Default(of, field) => cx.define_default(self, of, field),
            Item::Cases(of) => {
                if cx.program.enums[of]
                    .cases
                    .iter()
                    .all(|c| c.payload.is_empty())
                {
                    let mut text = String::new();
                    cx.write_cases(&mut text, of);
                    self.push(&text);
                }
            }
            Item::Text(text) => {
                let text = cx.define_text(text);
                self.push(&text);
            }
            Item::Languages => self.push(crate::code::locale::PLACE),
            Item::FuncValue(func) => cx.define_func_value(self, func),
            Item::Closure(func) => cx.define_closure(self, func),
            Item::ClosureKind(func) => cx.define_closure_kind(self, func),
            Item::Global(id) => cx.define_global(self, id),
            Item::Kernel(id, lists) => cx.define_kernel(self, id, lists),
            Item::Wide(func) => self.widen(cx, func),
            Item::Accepts(id) => cx.define_accepts(self, id),
            Item::Extern(func) => cx.define_extern(self, func),
            Item::Close(of) => cx.define_close(self, of),
            Item::Operation(ty) => cx.define_operation(self, ty),
            Item::MapAsync(ty) => cx.define_map_async(self, ty),
            Item::ResultDrop(ty) => cx.define_result_drop(self, ty),
            Item::Func(_) => {}
        }
    }

    fn need_function(&mut self, cx: &Cx, func: FuncId) {
        if !cx.has_lanes(func)
            && self
                .homes
                .is_some_and(|(homes, file)| homes.funcs[func.index()] != file)
        {
            self.declare(cx, func);
            return;
        }
        match self.funcs.get(&func) {
            Some(true) => {}
            Some(false) => self.declare(cx, func),
            None => {
                self.funcs.insert(func, false);
                let lowered = self.lowered;
                let made = lowered[func].get_or_init(|| function::lower(cx, self.host, func));
                self.problems.extend(made.problems.iter().cloned());
                self.need_all(cx, &made.needs);
                self.push_function(&made.text);
                self.funcs.insert(func, true);
            }
        }
    }

    /// Adds a function on 16 lanes again, for 32 of them.
    fn widen(&mut self, cx: &Cx, func: FuncId) {
        let lowered = self.lowered;
        let made = lowered[func].get_or_init(|| function::lower(cx, self.host, func));
        let mut needs = Needs::default();
        for item in made.needs.iter() {
            match item {
                Item::Func(of) if cx.has_lanes(of) => needs.add(Item::Wide(of)),
                _ => needs.add(item),
            }
        }
        self.need_all(cx, &needs);
        let text = cx.wider(&made.text);
        self.push_function(&format!("#if defined(MOS_WIDE)\n{text}#endif\n"));
    }

    fn declare(&mut self, cx: &Cx, func: FuncId) {
        if !self.declared.insert(Item::Func(func)) {
            return;
        }
        let mut needs = Needs::default();
        let head = cx.head(self.host, &mut needs, func);
        self.need_all(cx, &needs);
        self.push(&format!(
            "{}{head};\n",
            if cx.is_public(func) { "" } else { "static " }
        ));
    }

    /// Whether a constant is computed when it is used first, by a function in another file.
    fn is_elsewhere(&self, cx: &Cx, id: GlobalId) -> bool {
        self.homes
            .is_some_and(|(homes, file)| homes.globals[id.index()] != file)
            && !cx.is_static(&cx.program.globals[id].value.expr)
    }

    fn declare_global(&mut self, cx: &Cx, id: GlobalId) {
        if self.declared.insert(Item::Global(id)) {
            let mut needs = Needs::default();
            let head = function::lazy_head(cx, &mut needs, id);
            self.need_all(cx, &needs);
            self.push(&format!("{head};\n"));
        }
    }

    /// Adds `mos_cases`, a table of functions that call each of these and write what they give as text. Whoever has the table waits for async ones.
    fn write_cases(&mut self, cx: &Cx, roots: &[FuncId]) {
        let mut names = String::new();
        if roots.iter().any(|func| cx.program.funcs[*func].is_async) {
            self.push("extern bool mos_case_wait(mos_task *call, void *result);\n");
        }
        for func in roots {
            let func = crate::analysis::target(cx.program, *func);
            let f = &cx.program.funcs[func];
            if f.params > 0 || cx.has_instance(func) {
                continue;
            }
            self.need(cx, Item::Func(func));
            let (name, ty) = (&cx.funcs[func], cx.layouts.base(f.ret));
            let mut needs = Needs::default();
            let text = if cx.is_unit(ty) || cx.is_never(ty) {
                let call = if f.is_async {
                    format!("if (!mos_case_wait({name}(), NULL)) return")
                } else {
                    format!("{name}()")
                };
                format!("  {call};\n  MOS_EXTEND(to, MOS_C('_'));\n")
            } else {
                let c_type = cx.ty(&mut needs, ty).to_owned();
                let show = cx.show_place(&mut needs, ty, "x");
                let drop = cx
                    .drop(&mut needs, ty, "x")
                    .map_or(String::new(), |drop| format!("  {drop};\n"));
                let call = if f.is_async {
                    format!("{c_type} x;\n  if (!mos_case_wait({name}(&x), &x)) return")
                } else {
                    format!("{c_type} x = {name}()")
                };
                format!("  {call};\n  {show};\n{drop}")
            };
            self.need_all(cx, &needs);
            self.push_function(&format!(
                "static void {name}_case(mos_str *to) {{\n{text}}}\n"
            ));
            _ = write!(
                names,
                "{}{name}_case",
                if names.is_empty() { "" } else { ", " }
            );
        }
        self.push(&format!("extern void (*const mos_cases[])(mos_str *to);\nvoid (*const mos_cases[])(mos_str *to) = {{{names}}};\n"));
    }

    /// Whether functions of this file can only be used in it.
    pub fn is_whole(&self) -> bool {
        self.homes.is_none()
    }
}

/// Runs `work` with enough stack for programs that are very deep.
pub fn with_stack<R: Send>(work: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new()
            .stack_size(STACK)
            .spawn_scoped(scope, work);
        match thread.expect("a thread").join() {
            Ok(result) => result,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    })
}

/// Translates functions, on all processors when there are many.
fn lower_all(cx: &Cx, host: &dyn Host, funcs: &[FuncId], lowered: &Lowered) {
    let count = std::thread::available_parallelism()
        .map_or(1, std::num::NonZero::get)
        .min(8)
        .min(funcs.len() / 64 + 1);
    let next = AtomicUsize::new(0);
    let work = || {
        loop {
            let at = next.fetch_add(16, Ordering::Relaxed);
            let Some(some) = funcs.get(at..) else { return };
            for func in some.iter().take(16) {
                lowered[*func].get_or_init(|| function::lower(cx, host, *func));
            }
        }
    };
    std::thread::scope(|scope| {
        let threads: Vec<_> = (1..count)
            .map(|_| {
                std::thread::Builder::new()
                    .stack_size(STACK)
                    .spawn_scoped(scope, work)
                    .expect("a thread")
            })
            .collect();
        work();
        for thread in threads {
            if let Err(panic) = thread.join() {
                std::panic::resume_unwind(panic);
            }
        }
    });
}

/// All files of a program.
pub(crate) fn assemble(cx: &Cx, host: &dyn Host, roots: &[FuncId], extra: &[Item]) -> Output {
    let written = |f: &FuncId| matches!(cx.program.funcs[*f].body, FuncBody::Expr(_));
    let mut funcs = cx.analysis.reachable(
        roots
            .iter()
            .map(|f| crate::analysis::target(cx.program, *f)),
    );
    funcs.retain(written);
    let lowered: Lowered = cx.program.funcs.iter().map(|_| OnceLock::new()).collect();
    lower_all(cx, host, &funcs, &lowered);
    let mut problems = Vec::new();
    let mut files = Vec::new();
    if !cx.options.develop {
        let mut pieces = Pieces::new(host, &lowered, None);
        for item in extra {
            pieces.need(cx, *item);
        }
        for func in roots {
            pieces.need(cx, Item::Func(crate::analysis::target(cx.program, *func)));
        }
        if cx.options.show_results {
            pieces.write_cases(cx, roots);
        }
        problems.append(&mut pieces.problems);
        files.push(File {
            name: "program.c".into(),
            text: finish(cx, "program.c", &pieces.text),
        });
        return Output {
            files,
            libraries: cx.libraries(&pieces.foreign),
            problems,
        };
    }
    let homes = Homes::of(cx, &funcs);
    let mut foreign = Used::new();
    // The constants that need a function are asked for by functions of other files too, so each file writes its own.
    let mut lazy: Vec<Vec<GlobalId>> = vec![Vec::new(); homes.names.len()];
    let mut asked = HashSet::new();
    let mut waiting: Vec<Item> = funcs
        .iter()
        .filter_map(|f| lowered[*f].get())
        .flat_map(|made| made.needs.iter())
        .collect();
    while let Some(item) = waiting.pop() {
        let Item::Global(id) = item else { continue };
        if asked.insert(id) && !cx.is_static(&cx.program.globals[id].value.expr) {
            lazy[homes.globals[id.index()] as usize].push(id);
            waiting.extend(function::lazy(cx, host, id).needs.iter());
        }
    }
    for (file, name) in homes.names.iter().enumerate() {
        let file = file as u32;
        let mut pieces = Pieces::new(host, &lowered, Some((&homes, file)));
        if file == 0 {
            for item in extra {
                pieces.need(cx, *item);
            }
        }
        let globals = &mut lazy[file as usize];
        globals.sort_unstable();
        for id in globals {
            pieces.need(cx, Item::Global(*id));
        }
        for func in funcs.iter().filter(|f| homes.funcs[f.index()] == file) {
            pieces.need(cx, Item::Func(*func));
        }
        problems.append(&mut pieces.problems);
        for (library, funcs) in std::mem::take(&mut pieces.foreign) {
            foreign.entry(library).or_default().extend(funcs);
        }
        if !pieces.text.is_empty() {
            files.push(File {
                name: name.clone(),
                text: finish(cx, name, &pieces.text),
            });
        }
    }
    if cx.options.show_results {
        let mut pieces = Pieces::new(host, &lowered, Some((&homes, u32::MAX)));
        pieces.write_cases(cx, roots);
        files.push(File {
            name: "cases.c".into(),
            text: finish(cx, "cases.c", &pieces.text),
        });
    }
    Output {
        files,
        libraries: cx.libraries(&foreign),
        problems,
    }
}

/// Adds the first lines, and turns marks into `#line`.
fn finish(cx: &Cx, name: &str, text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 256);
    out.push_str(
        "// Made by the Mosaic compiler. Changes are lost.\n#include \"mosaic/program.h\"\n",
    );
    if text.contains("mos_lanes16_") {
        out.push_str("#include \"mosaic/lanes.h\"\n");
    }
    out.push('\n');
    if !cx.options.develop {
        out.push_str(text);
        return out;
    }
    let mut own_line = out.lines().count() as u32 + 1;
    let paths: Vec<String> = cx
        .sources
        .iter()
        .map(|(_, file)| crate::code::quoted(&file.path))
        .collect();
    // Where the compiler believes to be: `None` in this file.
    let mut at: Option<(u32, u32)> = None;
    let mut wanted = None;
    for line in text.split_inclusive('\n') {
        if let Some(mark) = line.strip_prefix('\u{1}') {
            let mut parts = mark
                .trim_end()
                .split(' ')
                .map(|n| n.parse::<u32>().unwrap_or(0));
            wanted = parts.next().zip(parts.next());
            continue;
        }
        let is_outside = !line.starts_with([' ', '}', '\n', '#']);
        if let Some((file, number)) = wanted.take() {
            if at != Some((file, number)) {
                _ = writeln!(
                    out,
                    "#line {number} {}",
                    paths.get(file as usize).map_or("\"?\"", String::as_str)
                );
                own_line += 1;
            }
            at = Some((file, number + 1));
        } else if is_outside && at.is_some() {
            own_line += 1;
            _ = writeln!(out, "#line {} \"{name}\"", own_line);
            at = None;
        } else if let Some((_, number)) = &mut at {
            *number += 1;
        }
        out.push_str(line);
        own_line += 1;
    }
    out
}
