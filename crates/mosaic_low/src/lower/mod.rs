//! From the IR to the low form.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use mosaic_base::{Idx, IndexVec, Span, Symbol};
use mosaic_c::{Cx, Param};
use mosaic_ir::uses::{Body, Uses};
use mosaic_ir::{
    CellId, CellKind, Code, CompId, EnumId, FuncBody, FuncId, GlobalId, LocalId, StructId, TyId,
};

use crate::form::{
    Arg, Callee, Data, DataId, FnId, Func, LayoutId, Module, Name, Num, Op, Pass, Sign, Stmt,
    StmtKind,
};
use crate::layout::Types;
use crate::stack::with_stack;

mod assign;
mod binary;
mod branch;
mod call;
mod constant;
mod expr;
mod fun;
mod intrinsic;
mod json;
mod looping;
mod made;
mod pattern;

use fun::Fun;

/// A function that isn't in the module, because the low form doesn't have something yet that it needs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Missing {
    /// The function.
    pub func: FuncId,
    /// What isn't there yet.
    pub what: String,
    /// Where that is, as the core's `mos_at`. It can be in a function that this one calls.
    pub at: u32,
}

/// Why a function can't be lowered.
#[derive(Clone, Debug)]
struct Stop {
    what: String,
    at: u32,
}
type Res<T> = Result<T, Stop>;

/// The functions `wanted`, and all that they call. Those that can't be lowered yet are missing, and so are those that call one of them. None
/// of them is in the module.
pub fn lower(cx: &Cx, wanted: &[FuncId]) -> (Module, Vec<Missing>) {
    with_stack(|| {
        let mut low = Low {
            cx,
            types: Types::new(cx),
            data: IndexVec::new(),
            funcs: IndexVec::new(),
            of: HashMap::new(),
            made: HashMap::new(),
            texts: HashMap::new(),
            files: HashMap::new(),
            c_texts: HashMap::new(),
            kinds: HashMap::new(),
            map_kinds: HashMap::new(),
            jsons: HashMap::new(),
            languages: None,
            language_calls: BTreeSet::new(),
            values: HashMap::new(),
            closures: HashMap::new(),
            closure_layouts: HashMap::new(),
            globals: HashMap::new(),
            missing_types: HashMap::new(),
            names: HashSet::new(),
            queue: Vec::new(),
        };
        for func in wanted {
            low.func(*func);
        }
        while let Some((id, job)) = low.queue.pop() {
            low.work(id, job);
        }
        low.fill_languages();
        low.finish(wanted)
    })
}

/// A function that is made here.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Made {
    /// Adds an owner to everything in the value at an address.
    Keep(TyId),
    /// Ends the owners in the value at an address.
    Drop(TyId),
    /// The same for several in a row, as a `mos_type` wants it.
    KeepAll(TyId),
    DropAll(TyId),
    /// The same for the entries of a map or set, without gaps.
    KeepEntries(TyId),
    DropEntries(TyId),
    /// Ends a box that has no owner any more.
    FreeBox(TyId),
    /// Ends what a function value has captured.
    DropCaptures(FuncId),
    /// Whether two values are equal: numbers as they are, others by address.
    Equal(TyId),
    /// Whether two values are the same key, which a NaN is, too.
    Same(TyId),
    SameAt(TyId),
    /// Whether two values at addresses are equal.
    EqualAt(TyId),
    /// -1, 0, 1, or 2 when one is a NaN.
    Order(TyId),
    /// The hash of a value, and of one at an address.
    Hash(TyId),
    HashAt(TyId),
    /// A function as a value without captures.
    Value(FuncId, TyId),
    /// Computes a constant when it is read first.
    Global(GlobalId),
    /// The condition of a refinement type for a value at an address.
    Condition(FuncId, TyId),
    /// Writes the default of a field to an address.
    Default(StructId, u32),
    /// The same for a part of a case.
    PartDefault(EnumId, u32, u32),
    /// The same for a computed value of a service.
    Computed(CompId, CellId),
}

enum Job {
    Func(FuncId),
    Made(Made),
}

/// A constant of the program.
#[derive(Clone, Copy)]
enum Global {
    /// Its bytes are known.
    Data(DataId),
    /// It is computed. The offset of the `bool` that says whether it was.
    Computed(DataId, u32),
}

struct Entry {
    name: Symbol,
    sign: Sign,
    is_public: bool,
    state: Result<Option<Func>, Stop>,
}

/// The module while it is made.
struct Low<'p> {
    cx: &'p Cx<'p>,
    types: Types<'p>,
    data: IndexVec<DataId, Data>,
    funcs: IndexVec<FnId, Entry>,
    of: HashMap<FuncId, FnId>,
    made: HashMap<Made, FnId>,
    texts: HashMap<Symbol, DataId>,
    /// Lists of bytes that come from files.
    files: HashMap<Arc<[u8]>, DataId>,
    c_texts: HashMap<Symbol, DataId>,
    /// The `mos_type` of items.
    kinds: HashMap<TyId, DataId>,
    /// The `mosc_map_kind` of maps and sets.
    map_kinds: HashMap<TyId, DataId>,
    /// The `mosc_json` of types.
    jsons: HashMap<TyId, DataId>,
    /// The tables with languages, and the functions of the library that read them.
    languages: Option<DataId>,
    language_calls: BTreeSet<&'static str>,
    /// Function values without captures, by the function that is called.
    values: HashMap<FnId, DataId>,
    /// The `mos_fn_kind` of functions with captures.
    closures: HashMap<FuncId, DataId>,
    /// What is in a function value with captures.
    closure_layouts: HashMap<FuncId, LayoutId>,
    globals: HashMap<GlobalId, Global>,
    missing_types: HashMap<TyId, Option<&'static str>>,
    names: HashSet<Symbol>,
    queue: Vec<(FnId, Job)>,
}

impl<'p> Low<'p> {
    /// The place in the source, as `mos_at`.
    fn at(&self, span: Span) -> u32 {
        self.cx
            .line(span)
            .map_or(0, |(file, line)| file << 20 | line)
    }

    /// A name that nothing else has.
    fn name(&mut self, wanted: &str) -> Symbol {
        let mut name = Symbol::new(wanted);
        let mut number = 2;
        while !self.names.insert(name) {
            name = Symbol::new(&format!("{wanted}.{number}"));
            number += 1;
        }
        name
    }

    fn missing_in(&mut self, ty: TyId) -> Option<&'static str> {
        let types = &self.types;
        *self
            .missing_types
            .entry(ty)
            .or_insert_with(|| types.missing(ty))
    }

    /// What a kernel stands for. Its versions for special instructions come later.
    fn target(&self, func: FuncId) -> FuncId {
        match self.cx.program.funcs[func].body {
            FuncBody::Kernel(kernel) => self.cx.program.kernels[kernel].reference,
            _ => func,
        }
    }

    /// How a function of the program takes its parameters. Function values are lent all of theirs.
    fn params(&self, func: FuncId) -> Vec<Param> {
        let f = &self.cx.program.funcs[func];
        if f.captures > 0 {
            vec![Param::Lent; f.params as usize]
        } else {
            // C gives a part of a list as two numbers. Here it is a list, which the function only looks at.
            let whole = |how: &Param| match how {
                Param::Part => Param::Lent,
                how => *how,
            };
            self.cx.params(func).iter().map(whole).collect()
        }
    }

    /// The type of the result, if there is one.
    fn result(&self, ret: TyId) -> Option<TyId> {
        (!self.cx.is_unit(ret) && !self.cx.is_never(ret)).then_some(ret)
    }

    fn sign(&self, params: &[(TyId, Param)], is_value: bool, ret: TyId) -> Sign {
        let address = Pass {
            num: Num::Ptr,
            signed: false,
            owner: false,
        };
        let ret = self.result(ret);
        let is_large = ret.is_some_and(|ret| self.types.num(ret).is_none());
        let mut all = vec![address; usize::from(is_large) + usize::from(is_value)];
        all.extend(params.iter().map(|(ty, how)| match how {
            Param::Changed => address,
            _ => self.types.pass(*ty, *how == Param::Given),
        }));
        Sign {
            params: all,
            result: ret
                .filter(|_| !is_large)
                .map(|ret| self.types.pass(ret, true)),
        }
    }

    /// How a function value of a type is called.
    fn value_sign(&self, params: &[TyId], ret: TyId) -> Sign {
        let params: Vec<_> = params.iter().map(|ty| (*ty, Param::Lent)).collect();
        self.sign(&params, true, ret)
    }

    fn add(&mut self, name: &str, sign: Sign, is_public: bool, job: Job) -> FnId {
        let name = self.name(name);
        let id = self.funcs.push(Entry {
            name,
            sign,
            is_public,
            state: Ok(None),
        });
        self.queue.push((id, job));
        id
    }

    /// A function of the program.
    fn func(&mut self, func: FuncId) -> FnId {
        let func = self.target(func);
        if let Some(id) = self.of.get(&func) {
            return *id;
        }
        let f = &self.cx.program.funcs[func];
        let params: Vec<_> = (self.params(func).into_iter().enumerate())
            .map(|(p, how)| (f.locals[LocalId(f.captures + p as u32)].ty, how))
            .collect();
        let sign = self.sign(&params, f.captures > 0, f.ret);
        let is_public = self.cx.options.exports.contains(&func);
        let name = self.cx.funcs[func].clone();
        let id = self.add(&name, sign, is_public, Job::Func(func));
        self.of.insert(func, id);
        id
    }

    /// A function that is made here.
    fn make(&mut self, mut made: Made) -> FnId {
        // One for all types that look the same.
        match &mut made {
            Made::Keep(ty)
            | Made::Drop(ty)
            | Made::KeepAll(ty)
            | Made::DropAll(ty)
            | Made::KeepEntries(ty)
            | Made::DropEntries(ty)
            | Made::FreeBox(ty)
            | Made::Equal(ty)
            | Made::Same(ty)
            | Made::SameAt(ty)
            | Made::EqualAt(ty)
            | Made::Order(ty)
            | Made::Hash(ty)
            | Made::HashAt(ty) => *ty = self.cx.layouts.first(*ty),
            _ => {}
        }
        if let Some(id) = self.made.get(&made) {
            return *id;
        }
        let (name, sign) = self.describe(made);
        let id = self.add(&name, sign, false, Job::Made(made));
        self.made.insert(made, id);
        id
    }

    fn work(&mut self, id: FnId, job: Job) {
        let cx = self.cx;
        let result = match job {
            Job::Func(func) => {
                let uses = Uses::of(&cx.calls, Body::Func(func));
                self.rounds(id, Some(uses), |f| f.function(func))
            }
            Job::Made(made @ Made::Value(func, _)) if self.is_wrapped(func) => {
                let code = &cx.wrappers[&func];
                let uses = Uses::of(&cx.calls, Body::Code(None, code));
                self.rounds(id, Some(uses), |f| f.make(made))
            }
            Job::Made(made @ Made::Global(global)) => {
                let code = &cx.program.globals[global].value;
                let uses = Uses::of(&cx.calls, Body::Code(None, code));
                self.rounds(id, Some(uses), |f| f.make(made))
            }
            Job::Made(made @ (Made::Default(..) | Made::PartDefault(..))) => {
                let code = self.default_of(made);
                let uses = Uses::of(&cx.calls, Body::Code(None, code));
                self.rounds(id, Some(uses), |f| f.make(made))
            }
            Job::Made(made @ Made::Computed(comp, _)) => {
                let code = self.default_of(made);
                let uses = Uses::of(&cx.calls, Body::Code(Some(comp), code));
                self.rounds(id, Some(uses), |f| f.make(made))
            }
            Job::Made(made) => self.rounds(id, None, |f| f.make(made)),
        };
        self.funcs[id].state = result.map(Some);
    }

    /// The code of [`Made::Default`], [`Made::PartDefault`] or [`Made::Computed`].
    fn default_of(&self, made: Made) -> &'p Code {
        let program = self.cx.program;
        let code = match made {
            Made::Default(of, field) => program.structs[of].fields[field as usize].default.as_ref(),
            Made::PartDefault(of, case, part) => {
                program.enums[of].cases[case as usize].default_of(part as usize)
            }
            Made::Computed(comp, cell) => match &program.comps[comp].cells[cell].kind {
                CellKind::Computed(code) => Some(code),
                _ => None,
            },
            _ => None,
        };
        code.expect("something with code")
    }

    /// Whether calls of this function are something else than calls, so that a value of it needs code of its own.
    fn is_wrapped(&self, func: FuncId) -> bool {
        self.cx.wrappers.contains_key(&func)
            && !matches!(
                self.cx.program.funcs[func].body,
                FuncBody::Expr(_) | FuncBody::Kernel(_)
            )
    }

    /// Lowers a function, and once more for each local that turns out to be needed after a round of a loop that gave it away.
    fn rounds(
        &mut self,
        id: FnId,
        uses: Option<Uses<'p>>,
        go: impl Fn(&mut Fun<'_, 'p>) -> Res<()>,
    ) -> Res<Func> {
        let mut stays = HashSet::new();
        loop {
            let (name, sign) = (self.funcs[id].name, self.funcs[id].sign.clone());
            let is_public = self.funcs[id].is_public;
            let mut fun = Fun::new(self, uses.as_ref(), &stays);
            go(&mut fun)?;
            let (vars, body, learned) = fun.end();
            if learned.is_empty() {
                return Ok(Func {
                    name,
                    sign,
                    vars,
                    is_public,
                    body,
                });
            }
            stays.extend(learned);
        }
    }

    /// Takes out what is missing, and gives everything its final number.
    fn finish(self, wanted: &[FuncId]) -> (Module, Vec<Missing>) {
        let mut states: Vec<Result<Func, Stop>> = Vec::new();
        for entry in self.funcs.raw {
            states.push(entry.state.map(|f| f.expect("every function was lowered")));
        }
        // Who names what.
        let mut users: HashMap<Name, Vec<Name>> = HashMap::new();
        for (id, data) in self.data.iter_enumerated() {
            for (_, name) in &data.addresses {
                users.entry(*name).or_default().push(Name::Data(id));
            }
        }
        for (i, state) in states.iter_mut().enumerate() {
            if let Ok(func) = state {
                names(&mut func.body, &mut |name| {
                    (users.entry(*name).or_default()).push(Name::Func(FnId::new(i)));
                });
            }
        }
        // What names something that is missing is missing as well, for the same reason.
        let mut lost_data = HashSet::new();
        let mut waiting: Vec<(Name, Stop)> = (states.iter().enumerate())
            .filter_map(|(i, state)| {
                Some((Name::Func(FnId::new(i)), state.as_ref().err()?.clone()))
            })
            .collect();
        while let Some((name, stop)) = waiting.pop() {
            for user in users.remove(&name).unwrap_or_default() {
                let is_new = match user {
                    Name::Func(id) => {
                        let state = &mut states[id.index()];
                        let was_there = state.is_ok();
                        if was_there {
                            *state = Err(stop.clone());
                        }
                        was_there
                    }
                    Name::Data(id) => lost_data.insert(id),
                    Name::Core(_) => false,
                };
                if is_new {
                    waiting.push((user, stop.clone()));
                }
            }
        }
        let missing = (wanted.iter())
            .filter_map(|func| {
                let id = self.of.get(func).or_else(|| {
                    let FuncBody::Kernel(kernel) = self.cx.program.funcs[*func].body else {
                        return None;
                    };
                    self.of.get(&self.cx.program.kernels[kernel].reference)
                })?;
                let stop = states[id.index()].as_ref().err()?;
                Some(Missing {
                    func: *func,
                    what: stop.what.clone(),
                    at: stop.at,
                })
            })
            .collect();
        let mut renamed: Vec<Option<FnId>> = Vec::new();
        let mut funcs = IndexVec::new();
        for state in states {
            renamed.push(state.ok().map(|func| funcs.push(func)));
        }
        let mut data_ids: Vec<Option<DataId>> = Vec::new();
        let mut data = IndexVec::new();
        for (i, piece) in self.data.raw.into_iter().enumerate() {
            let is_there = !lost_data.contains(&DataId::new(i));
            data_ids.push(is_there.then(|| data.push(piece)));
        }
        let rename = &mut |name: &mut Name| match name {
            Name::Func(id) => *id = renamed[id.index()].expect("a function that is there"),
            Name::Data(id) => *id = data_ids[id.index()].expect("data that is there"),
            Name::Core(_) => {}
        };
        for piece in data.iter_mut() {
            (piece.addresses.iter_mut()).for_each(|(_, name)| rename(name));
        }
        for func in funcs.iter_mut() {
            names(&mut func.body, rename);
        }
        let of = (self.of.into_iter())
            .filter_map(|(func, id)| Some((func, renamed[id.index()]?)))
            .collect();
        let module = Module {
            target: self.cx.options.target,
            layouts: self.types.layouts,
            data,
            funcs,
            of,
        };
        (module, missing)
    }
}

/// Goes through everything in statements that has an address.
fn names(stmts: &mut [Stmt], see: &mut impl FnMut(&mut Name)) {
    fn arg(a: &mut Arg, see: &mut impl FnMut(&mut Name)) {
        if let Arg::Of(name) = a {
            see(name);
        }
    }
    fn place(p: &mut crate::form::Place, see: &mut impl FnMut(&mut Name)) {
        arg(&mut p.base, see);
        if let Some((index, _)) = &mut p.index {
            arg(index, see);
        }
    }
    fn call(c: &mut crate::form::Call, see: &mut impl FnMut(&mut Name)) {
        match &mut c.to {
            Callee::Func(id) => {
                let mut name = Name::Func(*id);
                see(&mut name);
                if let Name::Func(new) = name {
                    *id = new;
                }
            }
            Callee::Value(a, _) => arg(a, see),
            Callee::Core(_) => {}
        }
        c.args.iter_mut().for_each(|a| arg(a, see));
    }
    for stmt in stmts {
        match &mut stmt.kind {
            StmtKind::Set(_, op) => match op {
                Op::Is(a) | Op::Unary(_, _, a) | Op::Convert(_, _, _, a) => arg(a, see),
                Op::Address(p) | Op::Load(_, p) => place(p, see),
                Op::Binary(_, _, a, b) | Op::Checked(_, _, a, b) | Op::Compare(_, _, a, b) => {
                    arg(a, see);
                    arg(b, see);
                }
                Op::Choose(a, b, c) => [a, b, c].into_iter().for_each(|a| arg(a, see)),
                Op::Keep { block, .. } => arg(block, see),
                Op::Call(c) => call(c, see),
                Op::Frame => {}
            },
            StmtKind::Store(_, p, a) => {
                place(p, see);
                arg(a, see);
            }
            StmtKind::Copy { to, from, .. } => {
                place(to, see);
                place(from, see);
            }
            StmtKind::Call(c) | StmtKind::Release { free: c, .. } => call(c, see),
            StmtKind::Stop { when, how } => {
                when.iter_mut().for_each(|a| arg(a, see));
                call(how, see);
            }
            StmtKind::If(a, b, c) => {
                arg(a, see);
                names(b, see);
                names(c, see);
            }
            StmtKind::Switch(a, _, cases, other) => {
                arg(a, see);
                cases.iter_mut().for_each(|(_, body)| names(body, see));
                names(other, see);
            }
            StmtKind::Loop { body, next } => {
                names(body, see);
                names(next, see);
            }
            StmtKind::Block(body) => names(body, see),
            StmtKind::Return(a) => a.iter_mut().for_each(|a| arg(a, see)),
            StmtKind::Full(_) | StmtKind::Empty(_) | StmtKind::Leave(_) | StmtKind::Continue(_) => {
            }
        }
    }
}
