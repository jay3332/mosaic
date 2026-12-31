//! Code: functions, statements, expressions and values, by sections 5 to 7 of the runtime's README.
//!
//! [`Gen`] turns a program into a script. Functions of the program become variables at the top when something uses them. While a body is being
//! generated, `out` has the statements up to the current point: an expression that needs statements puts them there and gives an expression for
//! its value. Who asks for several values uses [`Gen::values`], which keeps their order when a later one has statements.

mod again;
pub(crate) mod apart;
mod background;
mod bytes;
mod call;
mod calls;
mod card;
mod constants;
mod equal;
mod expr;
pub(crate) mod externs;
pub(crate) mod given;
mod in_step;
mod intrinsics;
mod json;
pub(crate) mod landmark;
pub(crate) mod levels;
mod locale;
mod make;
mod members;
pub(crate) mod needs;
mod ops;
mod pattern;
mod place;
mod shaders;
mod stmt;
mod tasks;
mod testing;
mod turned;
mod types;
pub(crate) mod view;

use std::collections::{HashMap, HashSet, VecDeque};

use mosaic_base::{BitSet, Idx, IndexVec, SourceMap, Span, Symbol};
use mosaic_ir::const_intrinsics::JsonNames;
use mosaic_ir::entries::TAKE;
use mosaic_ir::json::JsonForms;
use mosaic_ir::outside::FromOutside;
use mosaic_ir::proofs::{Proofs, Range};
use mosaic_ir::uses::{self, Calls, Uses};
use mosaic_ir::{
    BinaryOp, CellId, CellKind, Code, CompId, Const, Expr, ExprKind, Func, FuncBody, FuncId,
    GlobalId, Local, LocalId, OpaqueId, Program, Service, ServiceId, Ty, TyId,
};

use crate::js;
use crate::js::tree::{Binding, FuncKind, Let};
use crate::js::{Item, Script, Stmt, Var};
use crate::runtime::{self, Runtime};
use crate::site::launch::is_opened;
use crate::{Entry, Options};
pub use apart::cut;
use expr::Dest;
pub use expr::Want;
pub use members::{Cells, Outer};
use needs::{Asks, Needs, Places};
use types::Types;

/// What is found out about a program before anything is generated.
pub struct Facts<'p> {
    program: &'p Program,
    /// Only for release builds: finding them takes most of the time.
    proofs: Option<Proofs<'p>>,
    calls: Calls<'p>,
    /// Readable names of all contexts and then all services.
    scope_names: Vec<Symbol>,
    /// Some pictures are made from numbers, and so aren't just their addresses.
    has_pixels: bool,
    /// The types of handles that have an object around the foreign value.
    held: HashSet<OpaqueId>,
    /// Values are taken out of maps to be changed. See [`mosaic_ir::entries`].
    takes: bool,
    /// States that only keep views in step while somebody scrolls one of them.
    in_step: HashSet<(CompId, CellId)>,
}

impl<'p> Facts<'p> {
    /// Looks at a program, which must be the result of `mono`.
    pub fn of(program: &'p Program, options: &Options) -> Self {
        let contexts = program.contexts.iter().map(|context| context.name);
        let services = program.services.iter().map(|service| service.name);
        let mut scope_names: Vec<Symbol> = Vec::new();
        for name in contexts.chain(services) {
            let mut unique = Symbol::new(&format!("${name}"));
            let mut n = 2;
            while scope_names.contains(&unique) {
                unique = Symbol::new(&format!("${name}_{n}"));
                n += 1;
            }
            scope_names.push(unique);
        }
        Self {
            program,
            proofs: options.is_release().then(|| Proofs::of(program)),
            calls: Calls::of(program),
            scope_names,
            has_pixels: program.funcs.iter().any(
                |f| matches!(&f.body, FuncBody::Intrinsic(name) if ["image.pixels", "image.values"].contains(&name.as_str())),
            ),
            held: externs::held(program),
            takes: (program.funcs.iter())
                .any(|f| matches!(&f.body, FuncBody::Intrinsic(name) if name.as_str() == TAKE)),
            // While somebody works on a program, its states go on when it was changed, and tools show them.
            in_step: match options.is_release() {
                true => in_step::found(program),
                false => HashSet::new(),
            },
        }
    }

    /// Whether an operation certainly doesn't stop the program.
    fn is_safe(&self, e: &Expr) -> bool {
        match (&self.proofs, &e.kind) {
            (Some(proofs), _) => proofs.is_safe(e),
            (None, ExprKind::Binary(BinaryOp::Div | BinaryOp::Rem, _, by)) => {
                matches!(by.kind, ExprKind::Const(Const::Int(by)) if by != 0 && by != -1)
            }
            _ => false,
        }
    }

    /// Bounds of an integer, if something is known about it.
    fn range(&self, e: &Expr) -> Option<Range> {
        match (&self.proofs, &e.kind) {
            (Some(proofs), _) => proofs.range(e),
            (None, ExprKind::Const(Const::Int(value))) => Some(Range {
                least: *value,
                greatest: *value,
            }),
            _ => None,
        }
    }
}

/// Something that this version can't generate.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Missing {
    /// What it is.
    pub what: String,
    /// Where the program has it.
    pub at: Span,
}

/// What is [`Missing`] if a work was to run in a worker, and it turns out that it needs the page.
pub const NEEDS_PAGE: &str = "a work in a worker that needs the page";

/// Generates the code of a program.
pub struct Gen<'p> {
    program: &'p Program,
    facts: &'p Facts<'p>,
    /// What the call changes whose arguments are being written.
    in_call: Option<mosaic_ir::uses::Changes>,
    /// What was asked for.
    pub options: &'p Options,
    /// The sources of the program, for places that are shown to people.
    pub sources: Option<&'p SourceMap>,
    types: Types<'p>,
    /// The script so far. Functions and constants get there when they are finished, by [`Self::finish`].
    pub script: Script,
    /// What it uses of the runtime.
    pub runtime: Runtime,
    /// Where the program has asked for that.
    asks: Asks,
    /// Variables of functions, constants and generated helpers.
    funcs: HashMap<FuncId, Var>,
    globals: HashMap<GlobalId, constants::Place>,
    /// Long texts, which are variables too.
    texts: HashMap<Symbol, Var>,
    helpers: HashMap<(Helper, TyId), Var>,
    /// Types that stand in JSON in a way of their own.
    json_forms: JsonForms,
    /// How the JSON that is made or read now has its names.
    names: JsonNames,
    todo: VecDeque<Todo>,
    /// The next block waits at its end for the removal of the instance.
    parks: bool,
    /// Finished items, sorted later.
    items: Vec<(Order, Item)>,
    /// Packages that foreign functions come from.
    packages: HashMap<Symbol, Var>,
    tasks: tasks::Facts,
    members: members::Facts,
    /// What is read of services.
    services: calls::Calls,
    /// The implementation of each service where nothing else is provided.
    defaults: Defaults,
    /// The languages of the program, if something needs them.
    speech: Option<locale::Speech>,
    /// Functions that make services.
    makers: HashMap<CompId, Var>,
    /// Functions that make them with the default values of their properties.
    default_makers: HashMap<CompId, Var>,
    /// What is known about views.
    views: view::Views<'p>,
    /// What the program needs and nobody generates yet.
    pub missing: Vec<Missing>,
    /// Works that run in a worker, with the functions that do them. A work is known there by its place in this list.
    works: apart::Works,
    /// Works that have to stay in the page, which was found out when the script for workers was there.
    pub(crate) stays: HashSet<FuncId>,
    /// How many constants there are at the top.
    count: u32,
    /// Variables that get other values after they were declared.
    changing: BitSet,

    // Where we are
    out: Vec<Stmt>,
    body: Body<'p>,
    /// The place in the source that a stop gets.
    at: Span,
}

/// Where an item stands: functions first, because constants may call them when they are made.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Order {
    Helper(u32),
    Func(FuncId),
    Service(CompId),
    Constant(u32),
}

/// Functions that are made for a type.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Helper {
    /// `==`
    Equal,
    /// Whether going from one value to the other is no change.
    Same,
    /// Which one comes first.
    Compare,
    /// A text for a key.
    Key,
    /// A value as JSON.
    Write(JsonNames),
    /// A value from JSON.
    Read(JsonNames),
    /// The name of a key in JSON.
    WriteKey(JsonNames),
    /// A key from its name in JSON.
    ReadKey(JsonNames),
    /// A text for people, when a test fails.
    Show,
    /// An object for a foreign function.
    Give,
    /// A struct from a foreign object.
    Take,
    /// A list of the handles in a struct.
    Handles,
}

enum Todo {
    Func(FuncId),
    Helper(Helper, TyId),
    Service(CompId),
    Component(CompId),
}

/// What is known while a function or code is generated.
struct Body<'p> {
    uses: Option<Uses<'p>>,
    /// Locals of the function or code.
    decls: &'p [Local],
    locals: Vec<Slot>,
    /// Which of them are bytes that grow, and the variables of those that have been introduced.
    grows: Vec<bool>,
    growing: HashMap<LocalId, bytes::Growing>,
    /// How often each local is read.
    reads: Vec<u32>,
    /// How to leave it.
    result: Leave,
    /// The instance that it runs in: `o`.
    owner: Option<js::Expr>,
    /// Variables to declare at its start.
    first: Vec<Var>,
    /// Something is done later by a `defer`, so what `return` gives has to be a value of its own.
    defers: u32,
    /// In an expression that needs no statements, so nothing in it has to be asked for that.
    is_simple: bool,
    /// It runs at any time, and not only while views are made or updated. So what views have computed can be out of date.
    is_later: bool,
    /// Cells that code can see, by their numbers in the component.
    cells: members::Cells,
}

/// How a body gives its result.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leave {
    /// `return value`
    Value,
    /// `return self`, for functions that change their first parameter.
    Changed(LocalId),
    /// `return [value, self]`
    Both(LocalId),
    /// `break out`, after the result has got its value, because a `defer` can still change `self`.
    Break(Var, Option<Var>),
}

/// Where the value of a local is.
#[derive(Clone)]
struct Slot {
    /// A variable, or a part of one that never changes.
    value: js::Expr,
    /// It is the only one who has this value, so the last use can hand it on. Not for parameters and what is only looked at.
    owns: bool,
}

impl Slot {
    /// Of a local that hasn't been introduced yet.
    const NONE: Self = Self {
        value: js::Expr::Undefined,
        owns: false,
    };
}

impl Body<'_> {
    fn new() -> Self {
        Self {
            uses: None,
            decls: &[],
            locals: Vec::new(),
            grows: Vec::new(),
            growing: HashMap::new(),
            reads: Vec::new(),
            result: Leave::Value,
            owner: None,
            first: Vec::new(),
            defers: 0,
            is_simple: false,
            is_later: false,
            cells: members::Cells::default(),
        }
    }
}

impl<'p> Gen<'p> {
    /// Nothing is generated yet.
    pub fn new(facts: &'p Facts<'p>, options: &'p Options) -> Self {
        let program = facts.program;
        let defaults = defaults(program, options.entry == Entry::Tests);
        let mut members = members::Facts::of(program);
        if is_opened(program, options) {
            members.call(program, &members::PLACE);
            members.call(program, &[FromOutside::ArriveFiles]);
        }
        Self {
            program,
            facts,
            in_call: None,
            options,
            sources: None,
            types: Types::of(program),
            script: Script::default(),
            runtime: Runtime::default(),
            asks: Asks::default(),
            funcs: HashMap::new(),
            globals: HashMap::new(),
            texts: HashMap::new(),
            helpers: HashMap::new(),
            json_forms: JsonForms::of(program),
            names: JsonNames::Same,
            todo: VecDeque::new(),
            parks: false,
            items: Vec::new(),
            packages: HashMap::new(),
            tasks: tasks::Facts::of(program, &defaults),
            members,
            services: calls::Calls::of(program),
            speech: None,
            makers: HashMap::new(),
            default_makers: HashMap::new(),
            views: view::Views::default(),
            defaults,
            missing: Vec::new(),
            works: apart::Works::default(),
            stays: HashSet::new(),
            count: 0,
            changing: BitSet::new(),
            out: Vec::new(),
            body: Body::new(),
            at: Span::default(),
        }
    }

    /// The whole script, with everything that is used, also of the runtime.
    ///
    /// # Errors
    /// When something can't be generated.
    pub fn script(self) -> Result<Script, Vec<Missing>> {
        let is_release = self.options.is_release();
        let mut script = self.linked()?;
        if is_release {
            crate::small::make_small(&mut script);
        }
        Ok(script)
    }

    /// The same, before it was made small.
    pub(crate) fn linked(self) -> Result<Script, Vec<Missing>> {
        let (program, stays) = (self.program, self.stays.clone());
        let (script, unfit) = self.linked_or_unfit()?;
        if unfit.is_empty() {
            return Ok(script);
        }
        // Whoever puts a program together without `generate` has to say so before.
        debug_assert!(unfit.iter().all(|id| !stays.contains(id)));
        let missing = unfit.iter().map(|id| Missing {
            what: NEEDS_PAGE.to_owned(),
            at: program.funcs[*id].span,
        });
        Err(missing.collect())
    }

    /// The same, and which works can't run in a worker, as it turns out. Then all has to be generated again with [`Self::stays`].
    pub(crate) fn linked_or_unfit(self) -> Result<(Script, Vec<FuncId>), Vec<Missing>> {
        let (mut script, runtime, works) = self.with_works()?;
        let mut unfit = Vec::new();
        if let Some((mut worker, runtime)) = works.script(&script, &runtime) {
            runtime.link(&mut worker);
            unfit = works.unfit(&worker);
            worker.imports.clear();
            script.worker = Some(Box::new(worker));
        }
        apart::uncut(&mut script, &runtime, &works);
        runtime.link(&mut script);
        Ok((script, unfit))
    }

    /// The code of the program, and what has to be linked with it.
    pub(crate) fn unlinked(self) -> Result<(Script, Runtime), Vec<Missing>> {
        let (mut script, runtime, works) = self.with_works()?;
        apart::uncut(&mut script, &runtime, &works);
        Ok((script, runtime))
    }

    fn with_works(mut self) -> Result<(Script, Runtime, apart::Works), Vec<Missing>> {
        self.finish();
        if !self.missing.is_empty() {
            return Err(self.missing);
        }
        self.runtime.cuts_all = self.options.workers == crate::Workers::Cut;
        self.runtime.id = match (&self.program.app, &self.options.entry) {
            (Some(app), _) => Some(app.id.clone()),
            // As the usual one of an app.
            (None, Entry::Parts(parts)) => Some(format!("app.{}", parts.package)),
            _ => None,
        };
        self.add_languages();
        // Other constants can be made of themes.
        self.script.items.splice(0..0, self.views.take_themes());
        if self.options.is_dev {
            self.runtime.parts.add(runtime::Part::DEV);
        }
        // A page can turn and scale whatever it likes.
        if turned::has_turned(self.program) || matches!(self.options.entry, Entry::Parts(_)) {
            self.runtime.parts.add(runtime::Part::TURNED);
        }
        Ok((self.script, self.runtime, self.works))
    }

    /// Who asks for some parts and functions of the runtime, by their names. `word` is what is written for them, if that is always the same.
    pub(crate) fn who_asks(&self, word: &str, is_it: impl Fn(&str) -> bool) -> Vec<needs::Need> {
        let places = Places::new(self.program, self.known_plan(), self.sources);
        places.askers(word, self.asks.sites(is_it))
    }

    /// Why the program has a script, as far as that can be seen without running it, and why it has to show its places itself instead of having a page for
    /// each.
    pub(crate) fn needs(&self) -> Needs {
        let places = Places::new(self.program, self.known_plan(), self.sources);
        let mut comps = self.program.comps.indices();
        let router = comps.find(|id| self.history_of(*id).is_some());
        let mut live = needs::live(&places, self.known_silent());
        if is_opened(self.program, self.options) {
            live.extend(needs::opened(self.program));
        }
        Needs {
            live: places.needs(live),
            stays: places.needs(needs::stays(&places, &self.asks, router)),
        }
    }

    /// Generates everything that is used and wasn't generated yet.
    pub fn finish(&mut self) {
        loop {
            self.finish_todo();
            if !self.finish_themes() {
                break;
            }
        }
        self.items.sort_by_key(|(order, _)| *order);
        let items = std::mem::take(&mut self.items);
        self.script
            .items
            .extend(items.into_iter().map(|(_, item)| item));
    }

    fn finish_todo(&mut self) {
        while let Some(next) = self.todo.pop_front() {
            match next {
                Todo::Func(id) => {
                    let func = &self.program.funcs[id];
                    let value = self.whole_function(id);
                    let item = Item {
                        var: self.funcs[&id],
                        value: value.into(),
                        at: func.span,
                        pure: true,
                    };
                    self.items.push((Order::Func(id), item));
                }
                Todo::Helper(helper, ty) => {
                    let var = self.helpers[&(helper, ty)];
                    let value = self.helper_body(helper, ty);
                    let item = Item {
                        var,
                        value: value.into(),
                        at: Span::default(),
                        pure: true,
                    };
                    self.items.push((Order::Helper(var.0), item));
                }
                Todo::Component(comp) => self.finish_component(comp),
                Todo::Service(comp) => {
                    let value = self.service(comp);
                    let item = Item {
                        var: self.makers[&comp],
                        value: value.into(),
                        at: self.program.comps[comp].span,
                        pure: true,
                    };
                    self.items.push((Order::Service(comp), item));
                }
            }
        }
    }

    // Variables

    fn var(&mut self, name: &str) -> Var {
        self.script.vars.add(Symbol::new(name))
    }

    /// A variable that gets other values later.
    fn changing_var(&mut self, name: &str) -> Var {
        let var = self.var(name);
        self.changing.insert(var.0 as usize);
        var
    }

    /// Something of the runtime.
    pub fn of_runtime(&mut self, name: &'static str) -> js::Expr {
        self.asks.note(name, self.site());
        self.runtime.var(&mut self.script.vars, name).into()
    }

    /// Calls something of the runtime.
    pub fn call(&mut self, name: &'static str, args: Vec<js::Expr>, at: Span) -> js::Expr {
        let callee = self.of_runtime(name);
        js::Expr::call(callee, args, at)
    }

    /// Declares a constant with a value, and gives it.
    fn save(&mut self, name: &str, value: js::Expr) -> js::Expr {
        let var = self.var(name);
        self.out.push(Stmt::constant(var, value));
        var.into()
    }

    /// The same value as an expression that can stand in several places and always gives the same.
    fn stable(&mut self, name: &str, value: js::Expr) -> js::Expr {
        if self.can_repeat(&value) {
            value
        } else {
            self.save(name, value)
        }
    }

    /// Whether an expression can stand in several places and always gives the same. A function is written once: its variables belong to it.
    fn can_repeat(&self, e: &js::Expr) -> bool {
        self.is_stable(e) && !matches!(e, js::Expr::Func(_))
    }

    /// Whether an expression gives the same whenever it is evaluated, and does nothing else.
    fn is_stable(&self, e: &js::Expr) -> bool {
        match e {
            js::Expr::Undefined
            | js::Expr::Null
            | js::Expr::Bool(_)
            | js::Expr::Num(_)
            | js::Expr::Big(_)
            | js::Expr::Str(_)
            | js::Expr::Func(_) => true,
            js::Expr::Var(var) => !self.changing.contains(var.0 as usize),
            // Parts of enums and optionals never change.
            js::Expr::Member(of, name, false) => name.is_fixed() && self.is_stable(of),
            _ => false,
        }
    }

    /// What `f` generates, as statements of their own.
    fn apart<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> (Vec<Stmt>, T) {
        let outer = std::mem::take(&mut self.out);
        let result = f(self);
        (std::mem::replace(&mut self.out, outer), result)
    }

    /// Runs `f` with the place of an expression.
    fn placed<T>(&mut self, e: &Expr, f: impl FnOnce(&mut Self) -> T) -> T {
        let outer = self.at;
        if e.span != Span::default() {
            self.at = e.span;
        }
        let result = f(self);
        self.at = outer;
        result
    }

    // Functions

    /// The variable of a function: of the instance, or at the top of the script.
    pub fn func_var(&mut self, id: FuncId) -> Var {
        if let Some(var) = self.member_func(id) {
            return var;
        }
        if let Some(var) = self.funcs.get(&id) {
            return *var;
        }
        let name = short_name(self.program.funcs[id].name.as_str());
        let var = self.var(name);
        self.funcs.insert(id, var);
        self.todo.push_back(Todo::Func(id));
        var
    }

    /// The function that does something for a type.
    fn helper(&mut self, helper: Helper, ty: TyId) -> Var {
        self.helper_exact(helper, self.types.base(ty))
    }

    /// The same, where a refinement type isn't the same as the one below it.
    fn helper_exact(&mut self, helper: Helper, ty: TyId) -> Var {
        if let Some(var) = self.helpers.get(&(helper, ty)) {
            return *var;
        }
        let verb = match helper {
            Helper::Equal => "equal",
            Helper::Same => "same",
            Helper::Compare => "compare",
            Helper::Key => "keyOf",
            Helper::Write(_) => "write",
            Helper::Read(_) => "read",
            Helper::WriteKey(_) => "nameOf",
            Helper::ReadKey(_) => "readKey",
            Helper::Show => "show",
            Helper::Give => "give",
            Helper::Take => "take",
            Helper::Handles => "handles",
        };
        let name = format!("{verb}{}", self.type_name(ty));
        let var = self.var(&name);
        self.helpers.insert((helper, ty), var);
        self.todo.push_back(Todo::Helper(helper, ty));
        var
    }

    fn helper_body(&mut self, helper: Helper, ty: TyId) -> js::Func {
        match helper {
            Helper::Equal => self.equality(ty, equal::Relation::Equal),
            Helper::Same => self.equality(ty, equal::Relation::Same),
            Helper::Compare => self.comparison(ty),
            Helper::Key => self.key_function(ty),
            Helper::Write(names) => self.with_names(names, |g| g.json_writer(ty)),
            Helper::Read(names) => self.with_names(names, |g| g.json_reader(ty)),
            Helper::WriteKey(names) => self.with_names(names, |g| g.json_key_writer(ty)),
            Helper::ReadKey(names) => self.with_names(names, |g| g.json_key_reader(ty)),
            Helper::Show => self.show_function(ty),
            Helper::Give => self.struct_giver(ty),
            Helper::Take => self.struct_taker(ty),
            Helper::Handles => self.struct_handles(ty),
        }
    }

    /// A readable name for a type.
    fn type_name(&self, ty: TyId) -> String {
        let clean = |name: &str| {
            let mut out = String::new();
            let mut starts = true;
            for c in name.chars() {
                if c.is_alphanumeric() {
                    if starts {
                        out.extend(c.to_uppercase());
                    } else {
                        out.push(c);
                    }
                    starts = false;
                } else {
                    starts = true;
                }
            }
            out
        };
        match self.program.types.get(ty) {
            Ty::Struct(id, _) => clean(self.program.structs[*id].name.as_str()),
            Ty::Enum(id, _) => clean(self.program.enums[*id].name.as_str()),
            Ty::Optional(inner) => format!("Optional{}", self.type_name(*inner)),
            Ty::List(inner) => format!("{}List", self.type_name(*inner)),
            Ty::Set(inner) => format!("{}Set", self.type_name(*inner)),
            Ty::Map(_, value) => format!("{}Map", self.type_name(*value)),
            Ty::Tuple(parts) => {
                let names: Vec<_> = parts.iter().map(|part| self.type_name(*part)).collect();
                names.join("And")
            }
            Ty::Int(ty) => clean(ty.name()),
            Ty::Dim(dim) => clean(dim.name()),
            Ty::Refined(id) => clean(self.program.refined[*id].name.as_str()),
            ty => clean(&format!("{ty:?}")),
        }
    }

    /// A function that stands alone: without captures.
    fn whole_function(&mut self, id: FuncId) -> js::Func {
        let func = &self.program.funcs[id];
        match &func.body {
            FuncBody::Expr(_) => self.function(id, &[], None),
            FuncBody::Extern(..) => self.foreign_function(id),
            _ => self.wrapper(id),
        }
    }

    /// A function around one that has no body of its own, for where it is a value.
    fn wrapper(&mut self, id: FuncId) -> js::Func {
        let func = &self.program.funcs[id];
        let first = func.captures as usize;
        let params: Vec<Var> = (func.locals.raw[first..first + func.params as usize].iter())
            .map(|local| self.var(local.name.as_str()))
            .collect();
        let args = params.iter().map(|var| (*var).into()).collect();
        let (mut stmts, value) = self.apart(|g| g.call_with(id, args, func.ret, Span::default()));
        let returned = js::tree::StmtKind::Return(Some(value));
        stmts.push(Stmt::new(returned));
        js::Func::arrow(params, stmts)
    }

    /// A function of the program with the values that it captured. `owner` is the instance, if it isn't a parameter.
    fn function(&mut self, id: FuncId, captures: &[Slot], owner: Option<js::Expr>) -> js::Func {
        let func: &'p Func = &self.program.funcs[id];
        let FuncBody::Expr(body) = &func.body else {
            unreachable!("only functions with a body are generated");
        };
        let mut params = Vec::new();
        let owner = owner.or_else(|| {
            self.tasks.needs_owner(id).then(|| {
                let o = self.var("o");
                params.push(o);
                o.into()
            })
        });
        let mut slots = captures.to_vec();
        slots.resize(func.locals.len(), Slot::NONE);
        let first = func.captures as usize;
        let uses = Uses::of(&self.facts.calls, uses::Body::Func(id));
        let has_result = !matches!(self.types.get(func.ret), Ty::Void | Ty::Never);
        let this = LocalId::new(first);
        let result = match (func.inout_self, has_result) {
            (false, _) => Leave::Value,
            (true, false) => Leave::Changed(this),
            (true, true) => Leave::Both(this),
        };
        // A parameter that changes needs a value of its own first.
        let mut copies = Vec::new();
        let locals = slots.iter_mut().enumerate();
        for (i, slot) in locals.skip(first).take(func.params as usize) {
            let local = LocalId::new(i);
            let decl = &func.locals[local];
            let name = decl.name.as_str();
            let is_self = func.inout_self && local == this;
            let changes = uses.local(local).is_changed || is_self;
            let var = if changes {
                self.changing_var(name)
            } else {
                self.var(name)
            };
            params.push(var);
            if changes && !is_self && self.types.owns(decl.ty) {
                copies.push(var);
            }
            *slot = Slot {
                value: var.into(),
                owns: changes,
            };
        }
        let cells = self.body.cells.clone();
        let new = Body {
            uses: Some(uses),
            decls: &func.locals.raw,
            locals: slots,
            grows: bytes::growing(&self.types, self.program, &func.locals.raw, body),
            reads: count_reads(func.locals.len(), body),
            result,
            owner,
            cells,
            is_later: true,
            ..Body::new()
        };
        let outer = std::mem::replace(&mut self.body, new);
        let (mut stmts, ()) = self.apart(|g| {
            for var in copies {
                let shared = g.call("share", vec![var.into()], Span::default());
                g.out.push(Stmt::expr(js::Expr::assign(var.into(), shared)));
            }
            if func.inout_self && members::has_defer(body) {
                g.labeled(body, has_result);
            } else if has_result {
                g.into(body, Dest::Return);
            } else {
                g.into(body, Dest::Discard);
                if let Leave::Changed(this) = result {
                    let this = g.body.locals[this.index()].value.clone();
                    let leave = js::tree::StmtKind::Return(Some(this));
                    g.out.push(Stmt::new(leave));
                }
            }
        });
        let body = std::mem::replace(&mut self.body, outer);
        declare(&mut stmts, &body.first);
        js::Func {
            kind: if func.is_async {
                FuncKind::Generator
            } else {
                FuncKind::Arrow
            },
            ..js::Func::arrow(params, stmts)
        }
    }

    /// The value of a code that belongs to the component whose cells are known, or to none. Statements that it needs go to the current ones.
    pub fn code(&mut self, comp: Option<CompId>, code: &'p Code, want: Want) -> js::Expr {
        self.with_code(comp, code, |g| g.value(&code.expr, want))
    }

    /// Runs `f` with the locals of a code.
    fn with_code<T>(
        &mut self,
        comp: Option<CompId>,
        code: &'p Code,
        f: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let new = Body {
            uses: Some(Uses::of(&self.facts.calls, uses::Body::Code(comp, code))),
            decls: &code.locals.raw,
            locals: vec![Slot::NONE; code.locals.len()],
            grows: bytes::growing(&self.types, self.program, &code.locals.raw, &code.expr),
            reads: count_reads(code.locals.len(), &code.expr),
            owner: self.body.owner.clone(),
            cells: self.body.cells.clone(),
            is_later: self.body.is_later,
            first: std::mem::take(&mut self.body.first),
            ..Body::new()
        };
        let mut outer = std::mem::replace(&mut self.body, new);
        let result = f(self);
        outer.first = std::mem::take(&mut self.body.first);
        self.body = outer;
        result
    }

    // Facts

    /// What evaluating an expression may change.
    fn changes(&self, e: &Expr) -> uses::Changes {
        match &self.body.uses {
            Some(uses) => uses.changes(e),
            None => uses::Changes::everything(),
        }
    }

    fn is_changed(&self, local: LocalId) -> bool {
        self.body.decls[local.index()].mutable
            && (self.body.uses.as_ref()).is_none_or(|uses| uses.local(local).is_changed)
    }

    fn local_name(&self, local: LocalId) -> &'static str {
        self.body.decls[local.index()].name.as_str()
    }

    /// Whether reading a cell of the current instance runs code of the program.
    fn is_computed(&self, cell: CellId) -> bool {
        self.body
            .cells
            .comp()
            .is_some_and(|comp| match self.program.comps[comp].cells[cell].kind {
                CellKind::Computed(_) => true,
                CellKind::Let(_) => self.body.cells.is_lazy(cell),
                _ => false,
            })
    }

    /// Whether the cell stands for one of a service.
    fn is_of_service(&self, cell: CellId) -> bool {
        let comp = self.body.cells.comp();
        comp.is_some_and(|comp| {
            let cell = &self.program.comps[comp].cells[cell];
            matches!(cell.kind, CellKind::Service(..))
        })
    }

    /// The cell's variable.
    fn cell_value(&self, cell: CellId) -> js::Expr {
        self.body.cells.read_at(cell, self.body.is_later)
    }
}

type Defaults = IndexVec<ServiceId, Option<CompId>>;

/// What a service is where nobody provides one. Tests have others for some of the library.
fn defaults(program: &Program, is_test: bool) -> Defaults {
    let stand_in = |id: ServiceId, service: &Service| {
        let name = match service.name.as_str() {
            _ if !service.is_library => return None,
            "clock" => "TestClock",
            "random" => "TestRandom",
            _ => return None,
        };
        let mut comps = program.comps.iter_enumerated();
        let found = comps.find(|(_, comp)| {
            comp.name == name && comp.implements.as_ref().is_some_and(|of| of.service == id)
        });
        found.map(|(id, _)| id)
    };
    let services = program.services.iter_enumerated();
    let defaults = services.map(|(id, service)| {
        let other = if is_test { stand_in(id, service) } else { None };
        other.or(service.default)
    });
    defaults.collect()
}

/// Puts the declaration of variables in front of statements.
fn declare(stmts: &mut Vec<Stmt>, vars: &[Var]) {
    if !vars.is_empty() {
        let parts = vars.iter().map(|var| (Binding::Var(*var), None)).collect();
        stmts.insert(0, Stmt::new(js::tree::StmtKind::Let(Let::Let, parts)));
    }
}

/// The last part of a name such as `List<int>.fold<Pair<int, string>>`, without its type arguments.
fn short_name(name: &str) -> &str {
    let end = if name.ends_with('>') {
        let mut open = 0;
        let start = name.rfind(|c| {
            open += match c {
                '>' => 1,
                '<' => -1,
                _ => 0,
            };
            open == 0
        });
        start.unwrap_or(name.len())
    } else {
        name.len()
    };
    let start = name[..end].rfind(['.', ' ']).map_or(0, |i| i + 1);
    match &name[start..end] {
        "" => name,
        last => last,
    }
}

/// How often each local is read.
fn count_reads(count: usize, body: &Expr) -> Vec<u32> {
    let mut reads = vec![0; count];
    mosaic_ir::visit::each_expr(body, &mut |e| {
        if let mosaic_ir::ExprKind::Local(id) = e.kind {
            reads[id.index()] += 1;
        }
    });
    reads
}
