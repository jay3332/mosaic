//! Which works run in a worker, and the script for that: `runtime/src/apart.js` is what both sides do.
//!
//! A work can leave the page if only data goes in and comes out, and if nothing that it reaches belongs to the page. This is decided twice. [`Reach`] looks
//! at the program. When the script for workers is there, [`unfit`] looks at what is really in it: only parts of the runtime that need no page, and only names
//! of the browser that are known to be the same in a worker. A work that has something else runs in the page, as before.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use mosaic_base::{Idx, Span, Symbol};
use mosaic_ir::pieces::{self, Cut};
use mosaic_ir::visit::{Visitor, read as walk};
use mosaic_ir::{
    Expr, ExprKind, Func, FuncBody, FuncId, GlobalId, KernelId, Program, Stmt, StmtKind, Ty, TyId,
};

use super::expr::Want;
use super::{Gen, Order, Slot};
use crate::js;
use crate::js::tree::Binding;
use crate::js::tree::StmtKind as Js;
use crate::js::walk::{Visit, VisitMut, read, write};
use crate::js::{Item, Script, Var};
use crate::runtime::{self, Part, Runtime};
use crate::{Options, Workers};

/// The file with the script for workers.
pub(crate) const WORKER: &str = "work.js";
/// Its address before it is known what is in it. [`finished`] puts the right number there.
pub(crate) const ADDRESS: &str = "work.js?xxxxxxxxxxxx";

/// Modules of the runtime that need no page.
const EVERYWHERE: &[&str] = &[
    "stop", "number", "text", "value", "bytes", "color", "json", "moment", "locale",
];

/// Functions of other modules that need none either.
const ALSO: &[&str] = &[
    "once",
    "print",
    "mayCut",
    "inPieces",
    "cutting",
    "CUT_ALL",
    "mayCard",
    "onCard",
    "gpu",
    "joinLists",
    "takeLong",
    "isLong",
    "putBack",
    "grown",
];

/// Names of the browser that mean the same in a worker.
const GLOBALS: &[&str] = &[
    "Array",
    "ArrayBuffer",
    "BigInt",
    "BigInt64Array",
    "BigUint64Array",
    "Boolean",
    "DataView",
    "Date",
    "Error",
    "Float32Array",
    "Float64Array",
    "Infinity",
    "Int32Array",
    "Intl",
    "JSON",
    "Map",
    "Math",
    "NaN",
    "Number",
    "Object",
    "RangeError",
    "RegExp",
    "Set",
    "String",
    "SyntaxError",
    "TextDecoder",
    "TextEncoder",
    "TypeError",
    "URIError",
    "Uint16Array",
    "Uint32Array",
    "Uint8Array",
    "Uint8ClampedArray",
    "WeakMap",
    "WeakSet",
    "console",
    "decodeURIComponent",
    "encodeURIComponent",
    "isFinite",
    "isNaN",
    "parseFloat",
    "parseInt",
    "performance",
    "undefined",
];

/// The program with its loops cut that several workers can do together, for the same loops as in native programs, but only in finished pages: before that, a
/// `map` calls a function value, which can't go to a worker. What the page itself runs isn't cut, see [`uncut`].
pub fn cut<'p>(program: Cow<'p, Program>, options: &Options) -> Cow<'p, Program> {
    if options.workers == Workers::Never {
        return program;
    }
    struct Works(Vec<FuncId>);
    impl Visitor for Works {
        fn expr(&mut self, e: &Expr) {
            if let ExprKind::Background(id, _) = e.kind {
                self.0.push(id);
            }
            walk::walk_expr(self, e);
        }
    }
    let mut works = Works(Vec::new());
    walk::walk_program(&mut works, &program);
    if works.0.is_empty() {
        return program;
    }
    let mut program = program.into_owned();
    let all = options.workers == Workers::Cut;
    pieces::cut(&mut program, works.0, Cut::Outer, all);
    Cow::Owned(program)
}

/// Takes the pieces out of a script again: the page does whole loops.
pub(super) fn uncut(script: &mut Script, runtime: &Runtime, works: &Works) {
    struct Whole(Vec<Var>);
    impl VisitMut for Whole {
        fn stmts(&mut self, stmts: &mut Vec<js::Stmt>) {
            let is_cut = |s: &js::Stmt| {
                matches!(&s.kind, Js::If(js::Expr::Call(call), ..)
                    if matches!(&call.callee, js::Expr::Var(var) if self.0.contains(var)))
            };
            if stmts.iter().any(is_cut) {
                let all = std::mem::take(stmts);
                for mut s in all {
                    match s.kind {
                        Js::If(_, _, whole) if is_cut(&s) => stmts.extend(whole),
                        kind => {
                            s.kind = kind;
                            stmts.push(s);
                        }
                    }
                }
            }
            write::stmts(self, stmts);
        }
    }
    let asks = ["mayCut", "mayCard"].map(|name| runtime.known(name));
    let asks: Vec<Var> = asks.into_iter().flatten().collect();
    if asks.is_empty() {
        return;
    }
    let mut whole = Whole(asks);
    for item in &mut script.items {
        whole.expr(&mut item.value);
    }
    struct Named(HashSet<Var>);
    impl Visit for Named {
        fn expr(&mut self, e: &js::Expr) {
            if let js::Expr::Var(var) = e {
                self.0.insert(*var);
            }
            read::expr(self, e);
        }
    }
    // Nobody but workers calls the functions for pieces, or knows what a card needs.
    let mut named = Named(script.exports.iter().map(|(var, _)| *var).collect());
    script.items.iter().for_each(|item| named.expr(&item.value));
    named.stmts(&script.start);
    let cards = works.1.iter().filter_map(|(_, var)| *var);
    let works = works.0.iter().map(|(_, var)| *var);
    let works: HashSet<Var> = works.chain(cards).collect();
    (script.items).retain(|item| !works.contains(&item.var) || named.0.contains(&item.var));
}

impl<'p> Gen<'p> {
    /// Whether to do a loop in pieces: `mayCut(3, xs.length)`.
    pub(super) fn may_cut(&mut self, piece: &str, args: &'p [Expr], at: Span) -> js::Expr {
        let piece = FuncId::new(piece.parse().expect("the number of a function"));
        if !self.can_cut(piece) {
            return js::Expr::Bool(false);
        }
        let n = self.number_of_work(piece);
        let [first, count] = self.range_of_pieces(args);
        let count = match first {
            js::Expr::Num(0.0) => count,
            first => js::Expr::binary(js::tree::Binary::Sub, count, first),
        };
        self.runtime.parts.add(Part::CUT);
        self.call("mayCut", vec![js::Expr::int(n as i64), count], at)
    }

    /// Does it: `inPieces(3, 1, 0, xs.length, [xs], work)`. The number after that of the loop says more about it, see `inPieces`.
    pub(super) fn in_pieces(&mut self, args: &'p [Expr], at: Span) -> js::Expr {
        let ExprKind::Closure(piece, captures) = &args[3].kind else {
            unreachable!("a piece is always a lambda");
        };
        if !self.can_cut(*piece) {
            // Nobody comes here.
            return js::Expr::Array(Vec::new());
        }
        let n = self.number_of_work(*piece);
        let func = &self.program.funcs[*piece];
        let locals = func.locals.iter().take(func.captures as usize);
        let types: Vec<TyId> = locals.map(|local| local.ty).chain([func.ret]).collect();
        let nests = types.into_iter().any(|ty| self.nests(ty));
        // A loop through a list counts it, and the list is what the piece has first.
        let goes_through = matches!(&args[1].kind, ExprKind::Call(_, _, of)
            if matches!((of.first().map(|e| &e.kind), captures.first().map(|e| &e.kind)),
                (Some(ExprKind::Local(a)), Some(ExprKind::Local(b))) if a == b));
        let flags = u8::from(nests)
            | u8::from(goes_through) << 1
            | u8::from(func.name.as_str() == pieces::WHOLE) << 2;
        let [first, count] = self.range_of_pieces(args);
        let parts: Vec<_> = captures.iter().map(|e| (e, Want::Keep)).collect();
        let values = js::Expr::Array(self.values(&parts));
        let work = self.works.0[n].1.into();
        let args = vec![
            js::Expr::int(n as i64),
            js::Expr::int(flags.into()),
            first,
            count,
            values,
            work,
        ];
        self.call("inPieces", args, at)
    }

    /// The first item of a loop and the one after the last, by what native programs give to the functions for pieces. Both are constants or locals.
    fn range_of_pieces(&mut self, args: &'p [Expr]) -> [js::Expr; 2] {
        let mut values = self.values(&[(&args[0], Want::Read), (&args[1], Want::Read)]);
        let (last, first) = (values.pop(), values.pop());
        let (Some(first), Some(last)) = (first, last) else {
            unreachable!("there are two");
        };
        let is_exclusive = matches!(args[2].kind, ExprKind::Const(mosaic_ir::Const::Bool(true)));
        let end = if is_exclusive {
            last
        } else {
            js::Expr::binary(js::tree::Binary::Add, last, js::Expr::int(1))
        };
        [first, end]
    }

    /// Whether only data goes to a piece and comes out.
    fn can_cut(&self, piece: FuncId) -> bool {
        let func = &self.program.funcs[piece];
        let mut captures = func.locals.iter().take(func.captures as usize);
        self.options.workers != Workers::Never
            && !self.stays.contains(&piece)
            && can_go(self.program, func.ret)
            && captures.all(|local| can_go(self.program, local.ty))
    }

    /// The place of a work among those that workers know, which it gets now if it has none.
    fn number_of_work(&mut self, id: FuncId) -> usize {
        let found = self.works.0.iter().position(|(of, _)| *of == id);
        found.unwrap_or_else(|| self.add_work(id))
    }

    /// The steps of a work that can run in a worker: `workApart(0, (rows, word) => …, [rows, word])`. Nothing if it has to stay.
    pub(super) fn work_apart(&mut self, id: FuncId, captures: &'p [Expr]) -> Option<js::Expr> {
        if !self.can_leave(id) {
            return None;
        }
        let n = self.number_of_work(id);
        let nests = {
            let func = &self.program.funcs[id];
            let locals = func.locals.iter().take(func.captures as usize);
            let types: Vec<TyId> = locals.map(|local| local.ty).chain([func.ret]).collect();
            types.into_iter().any(|ty| self.nests(ty))
        };
        let parts: Vec<_> = captures.iter().map(|e| (e, Want::Keep)).collect();
        let values = self.values(&parts);
        let mut args = vec![
            js::Expr::int(n as i64),
            self.works.0[n].1.into(),
            js::Expr::Array(values),
        ];
        if nests {
            args.push(js::Expr::Bool(true));
        }
        Some(self.call("workApart", args, self.at))
    }

    /// Makes the function of a work, which gets what the lambda captured as its parameters. Gives its number.
    fn add_work(&mut self, id: FuncId) -> usize {
        let program = self.program;
        let func = &program.funcs[id];
        let var = self.var("work");
        // What it does can add others.
        let n = self.works.0.len();
        self.works.0.push((id, var));
        let locals = func.locals.iter().take(func.captures as usize);
        let params: Vec<Var> = locals.map(|local| self.var(local.name.as_str())).collect();
        let value = if params.is_empty() {
            self.whole_function(id)
        } else {
            let slots: Vec<Slot> = (params.iter())
                .map(|var| Slot {
                    value: (*var).into(),
                    owns: false,
                })
                .collect();
            let in_call = self.in_call.take();
            let mut made = self.function(id, &slots, None);
            self.in_call = in_call;
            let params = params.into_iter().map(|var| (Binding::Var(var), None));
            made.params.splice(0..0, params);
            made
        };
        let item = Item {
            var,
            value: value.into(),
            at: func.span,
            pure: true,
        };
        self.items.push((Order::Func(id), item));
        n
    }

    /// Whether a work can run in a worker, as far as the program says. What it needs of the runtime is only known at the end.
    pub fn can_leave(&self, id: FuncId) -> bool {
        if self.options.workers == Workers::Never
            || self.stays.contains(&id)
            || self.tasks.needs_owner(id)
        {
            return false;
        }
        let program = self.program;
        let func = &program.funcs[id];
        let mut captures = func.locals.iter().take(func.captures as usize);
        if func.owner.is_some()
            || !can_go(program, func.ret)
            || !captures.all(|local| can_go(program, local.ty))
        {
            return false;
        }
        let mut reach = Reach {
            program,
            waiting: vec![id],
            funcs: HashSet::new(),
            globals: HashSet::new(),
            is_free: true,
            is_long: false,
        };
        while let Some(func) = reach.waiting.pop() {
            if reach.funcs.insert(func) {
                reach.function(&program.funcs[func]);
            }
        }
        reach.is_free && (reach.is_long || self.options.workers != Workers::Long)
    }

    /// Whether there can be something with an owner inside of a value.
    fn nests(&mut self, ty: TyId) -> bool {
        let mut parts = parts(self.program, ty);
        let mut seen: HashSet<TyId> = parts.iter().copied().collect();
        while let Some(ty) = parts.pop() {
            if self.types.owns(ty) {
                return true;
            }
            parts.extend(
                self::parts(self.program, ty)
                    .into_iter()
                    .filter(|ty| seen.insert(*ty)),
            );
        }
        false
    }
}

/// The works that run in a worker, with the variables of their functions. Then the constants of kernels for a graphics card, or nothing where none can compute
/// them, by the kernel and by which of its parameters have a value for each item.
#[derive(Default)]
pub(super) struct Works(
    Vec<(FuncId, Var)>,
    pub(super) Vec<((KernelId, u32), Option<Var>)>,
);

impl Works {
    /// What is known about a kernel for a card.
    pub fn card(&self, id: KernelId, lists: u32) -> Option<Option<Var>> {
        let mut all = self.1.iter();
        all.find(|(of, _)| *of == (id, lists)).map(|(_, var)| *var)
    }

    /// The script for workers, before anything of the runtime is in it. `script` is that of the page.
    pub fn script(&self, script: &Script, runtime: &Runtime) -> Option<(Script, Runtime)> {
        if self.0.is_empty() {
            return None;
        }
        let mut runtime = runtime.clone();
        let mut vars = script.vars.clone();
        let serve = runtime.var(&mut vars, "serveWorks");
        let works = self.0.iter().map(|(_, var)| (*var).into()).collect();
        let start = js::Expr::call(serve.into(), vec![js::Expr::Array(works)], Span::default());
        let used = reached(script, self.0.iter().map(|(_, var)| *var));
        let used = script.items.iter().zip(used).filter(|(_, used)| *used);
        let worker = Script {
            items: used.map(|(item, _)| item.clone()).collect(),
            vars,
            start: vec![js::Stmt::expr(start)],
            imports: script.imports.clone(),
            ..Script::default()
        };
        Some((worker, runtime))
    }

    /// The works that turn out to need the page, by the script for workers with everything in it.
    pub fn unfit(&self, worker: &Script) -> Vec<FuncId> {
        let everywhere = runtime::names_of(EVERYWHERE);
        let is_fit = |work: Var| {
            let used = reached(worker, std::iter::once(work));
            let mut items = worker.items.iter().enumerate().zip(used);
            items.all(|((i, item), used)| {
                let name = worker.vars.name(item.var);
                let is_ours = i >= worker.of_runtime;
                let is_known = everywhere.contains(&name) || ALSO.contains(&name.as_str());
                !used || (is_ours || is_known) && !asks_more(worker, item)
            })
        };
        let unfit = self.0.iter().filter(|(_, work)| !is_fit(*work));
        unfit.map(|(id, _)| *id).collect()
    }
}

/// Which items of a script some variables need.
fn reached(script: &Script, from: impl Iterator<Item = Var>) -> Vec<bool> {
    struct Vars(Vec<Var>);
    impl Visit for Vars {
        fn expr(&mut self, e: &js::Expr) {
            if let js::Expr::Var(var) = e {
                self.0.push(*var);
            }
            read::expr(self, e);
        }
    }
    let by_var: HashMap<Var, usize> = (script.items.iter().enumerate())
        .map(|(i, item)| (item.var, i))
        .collect();
    let mut found = vec![false; script.items.len()];
    let mut next = Vars(from.collect());
    while let Some(var) = next.0.pop() {
        if let Some(i) = by_var.get(&var)
            && !std::mem::replace(&mut found[*i], true)
        {
            next.expr(&script.items[*i].value);
        }
    }
    found
}

/// Whether an item asks for something that only a page has: a package, code of others, or a name of the browser that isn't in [`GLOBALS`].
fn asks_more(script: &Script, item: &Item) -> bool {
    struct Asks<'a> {
        script: &'a Script,
        more: bool,
    }
    impl Visit for Asks<'_> {
        fn expr(&mut self, e: &js::Expr) {
            self.more |= match e {
                js::Expr::Raw(_) | js::Expr::This => true,
                js::Expr::Global(name) => !GLOBALS.contains(&name.as_str()),
                js::Expr::Var(var) => self.script.imports.iter().any(|(of, _)| of == var),
                js::Expr::Member(of, name, _) => {
                    matches!(&**of, js::Expr::Global(of) if of.as_str() == "Math")
                        && name.text.as_str() == "random"
                }
                _ => false,
            };
            read::expr(self, e);
        }
    }
    let mut asks = Asks {
        script,
        more: false,
    };
    asks.expr(&item.value);
    asks.more
}

/// The types of the parts of a value.
fn parts(program: &Program, ty: TyId) -> Vec<TyId> {
    match program.types.get(ty) {
        Ty::Optional(of) | Ty::List(of) | Ty::Set(of) => vec![*of],
        Ty::Map(key, value) => vec![*key, *value],
        Ty::Tuple(parts) => parts.clone(),
        Ty::Struct(id, _) => {
            let fields = program.structs[*id].fields.iter();
            fields.map(|field| field.ty).collect()
        }
        Ty::Enum(id, _) => {
            let cases = program.enums[*id].cases.iter();
            cases
                .flat_map(|case| case.payload.iter().map(|(_, ty)| *ty))
                .collect()
        }
        Ty::Refined(id) => vec![program.refined[*id].base],
        _ => Vec::new(),
    }
}

/// Whether values of a type are only data, which a browser copies so that nobody can tell.
fn can_go(program: &Program, ty: TyId) -> bool {
    let mut seen = HashSet::from([ty]);
    let mut next = vec![ty];
    while let Some(ty) = next.pop() {
        let is_data = matches!(
            program.types.get(ty),
            Ty::Void
                | Ty::Bool
                | Ty::Char
                | Ty::Str
                | Ty::Color
                | Ty::Int(_)
                | Ty::Float32
                | Ty::Float
                | Ty::Dim(_)
                | Ty::Optional(_)
                | Ty::Tuple(_)
                | Ty::List(_)
                | Ty::Map(..)
                | Ty::Set(_)
                | Ty::Struct(..)
                | Ty::Enum(..)
                | Ty::Refined(_)
        );
        if !is_data {
            return false;
        }
        next.extend(parts(program, ty).into_iter().filter(|ty| seen.insert(*ty)));
    }
    true
}

/// Everything that a work can call.
struct Reach<'p> {
    program: &'p Program,
    waiting: Vec<FuncId>,
    funcs: HashSet<FuncId>,
    globals: HashSet<GlobalId>,
    is_free: bool,
    /// It can take a while. Without a loop, a call of itself or a function that goes through a whole value, a work is over before its values would have
    /// gone to a worker.
    is_long: bool,
}

impl Reach<'_> {
    fn function(&mut self, func: &Func) {
        match &func.body {
            FuncBody::Expr(_) => walk::walk_func(self, func),
            FuncBody::Kernel(kernel) => {
                self.is_long = true;
                self.waiting.push(self.program.kernels[*kernel].reference);
            }
            FuncBody::Intrinsic(name) => {
                self.is_free &= mosaic_ir::intrinsics::info(name.as_str()).pure
                    || name.as_str() == "print"
                    // Which kernel it is stands in the first argument, and that is looked at too.
                    || name.as_str() == "kernel.over"
                    || name.as_str() == pieces::DO
                    || name.as_str().starts_with(pieces::MAY);
                let is_small = |ty: TyId| {
                    matches!(
                        self.program.types.get(ty),
                        Ty::Bool
                            | Ty::Char
                            | Ty::Color
                            | Ty::Int(_)
                            | Ty::Float32
                            | Ty::Float
                            | Ty::Dim(_)
                    )
                };
                let params = func.locals.iter().take(func.params as usize);
                self.is_long |= !params.map(|local| local.ty).chain([func.ret]).all(is_small);
            }
            // Foreign code may do anything, and none may be there.
            FuncBody::Extern(..) | FuncBody::None => self.is_free = false,
        }
    }
}

impl Visitor for Reach<'_> {
    fn stmt(&mut self, s: &Stmt) {
        self.is_long |= matches!(s.kind, StmtKind::While(..) | StmtKind::For { .. });
        walk::walk_stmt(self, s);
    }

    fn expr(&mut self, e: &Expr) {
        use ExprKind as E;
        self.is_long |= matches!(e.kind, E::Json(..));
        self.is_free &= !matches!(
            e.kind,
            E::Cell(_)
                | E::Token(_)
                | E::CallTrait { .. }
                | E::CallService(..)
                | E::ServiceCell(..)
                | E::Emit(..)
                | E::Reload(_)
                | E::Background(..)
                | E::Known(_)
                | E::Await(_)
                | E::Spawn(_)
                | E::ViewBlock(_)
                | E::MakeView(_)
                | E::MakeService(..)
                | E::Render(_)
        );
        walk::walk_expr(self, e);
    }

    fn func_id(&mut self, id: &FuncId, _: Option<&Vec<TyId>>) {
        // Whatever comes again may be a function that calls itself.
        self.is_long |= self.funcs.contains(id);
        self.waiting.push(*id);
    }

    fn global_id(&mut self, id: &GlobalId) {
        if self.globals.insert(*id) {
            self.code(&self.program.globals[*id].value);
        }
    }
}

/// Puts the right number into the address of the script for workers, in both scripts. It says what is in that script, so a page never works with one of
/// another version: browsers and servers may still have an old one, or have a new one already.
pub(crate) fn finished(app: &mut String, worker: &mut String) {
    // FNV-1a, of which 48 bits are enough.
    let hash = worker
        .bytes()
        .fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
    let address = format!("{WORKER}?{:012x}", (hash ^ (hash >> 48)) & 0xffff_ffff_ffff);
    for text in [app, worker] {
        *text = text.replace(ADDRESS, &address);
    }
}

/// The address as a value of the script.
pub(crate) fn address() -> js::Expr {
    js::Expr::Str(Symbol::new(ADDRESS))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::Parts;

    /// Functions of those modules that do need the page.
    const OF_PAGE: [&str; 5] = [
        "atStop",
        "bytesFrom",
        "hushAtStop",
        "localeHere",
        "startPage",
    ];

    /// A name of the browser that is missing in [`GLOBALS`] keeps works in the page, and nobody is told.
    #[test]
    fn what_needs_no_page_can_leave_it() {
        let mut names: Vec<_> = runtime::names_of(EVERYWHERE).into_iter().collect();
        names.sort_by_key(|name| name.as_str().to_owned());
        let mut stay = Vec::new();
        for name in &names {
            let mut script = Script::default();
            let mut runtime = Runtime::with(Parts::all());
            let name: &'static str = name.as_str().to_owned().leak();
            let var = runtime.var(&mut script.vars, name);
            script.exports.push((var, Symbol::new(name)));
            runtime.link(&mut script);
            let used = reached(&script, std::iter::once(var));
            for (item, _) in script.items.iter().zip(used).filter(|(_, used)| *used) {
                let part = script.vars.name(item.var);
                if !(names.contains(&part) || ALSO.contains(&part.as_str()))
                    || asks_more(&script, item)
                {
                    stay.push(format!("{name}: {part}"));
                }
            }
        }
        stay.retain(|line| {
            !OF_PAGE
                .iter()
                .any(|name| line.starts_with(&format!("{name}: ")))
        });
        assert!(stay.is_empty(), "{}", stay.join("\n"));
    }
}
