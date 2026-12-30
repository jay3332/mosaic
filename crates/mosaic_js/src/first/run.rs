//! Runs a script, as far as the first screen needs it.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use mosaic_base::{Span, Symbol};

use super::dom::Dom;
use super::left_out::Hole;
use super::value::{Kind, Obj, Slot, Steps, V, forget};
use super::visitor::unknown_about;
use crate::js::tree::{Binary, Binding, Call, ForOf, FuncKind, Prop, StmtKind, Try, Unary};
use crate::js::{Expr, Func, Script, Stmt, Var, Vars};

/// Why something doesn't go on.
pub(super) enum Stop<'a> {
    /// The program throws this.
    Throws(V<'a>),
    /// It can't be known here: it depends on the visitor or on something that happens later, or this has never been needed.
    Asks(String),
    /// The same, in a script that can go on without it: see [`super::left_out`]. What it is, and where the calls are that led to it.
    Unknown(&'static str, Vec<Span>),
    /// A generator function waits, with what it gives to who runs it. What it does after that isn't part of the first screen.
    Waits(V<'a>),
}

const LATER: &str = "something that happens later";

pub(super) type Result<'a, T = V<'a>> = std::result::Result<T, Stop<'a>>;

/// What an assignment changes.
enum Place<'a> {
    Var(Var),
    Property(V<'a>, V<'a>),
    /// `[a, b]`, `{ a: b }`
    Parts(&'a Expr),
}

/// Where a list of statements goes on.
enum Flow<'a> {
    Next,
    Return(V<'a>),
    Break(Option<Var>),
    Continue(Option<Var>),
}

/// The variables of a function call or of a block.
pub(super) struct Scope<'a> {
    vars: RefCell<Vec<(Var, V<'a>)>>,
    this: Option<V<'a>>,
    up: Option<Rc<Self>>,
}

impl<'a> Scope<'a> {
    fn new(up: Option<Rc<Self>>) -> Rc<Self> {
        Rc::new(Self {
            vars: RefCell::default(),
            this: None,
            up,
        })
    }

    fn declare(&self, var: Var, value: V<'a>) {
        let mut vars = self.vars.borrow_mut();
        match vars.iter_mut().find(|(own, _)| *own == var) {
            Some((_, old)) => *old = value,
            None => vars.push((var, value)),
        }
    }

    fn around(&self) -> impl Iterator<Item = &Self> {
        std::iter::successors(Some(self), |scope| scope.up.as_deref())
    }

    pub fn get(&self, var: Var) -> Option<V<'a>> {
        self.around().find_map(|scope| {
            let vars = scope.vars.borrow();
            let found = vars.iter().find(|(own, _)| *own == var);
            found.map(|(_, value)| value.clone())
        })
    }

    /// The nearest variable that the generator has called this.
    pub fn named(&self, name: &str, all: &Vars) -> Option<V<'a>> {
        self.around().find_map(|scope| {
            let vars = scope.vars.borrow();
            let found = vars.iter().find(|(own, _)| all.name(*own).as_str() == name);
            found.map(|(_, value)| value.clone())
        })
    }

    fn set(&self, var: Var, value: V<'a>) -> bool {
        for scope in self.around() {
            let mut vars = scope.vars.borrow_mut();
            if let Some((_, old)) = vars.iter_mut().find(|(own, _)| *own == var) {
                *old = value;
                return true;
            }
        }
        false
    }

    /// Gives away what the variables have here and around it.
    pub fn forget(&self, to: &mut Vec<V<'a>>) {
        for scope in self.around() {
            to.extend(scope.vars.take().into_iter().map(|(_, value)| value));
            to.extend(scope.this.clone());
        }
    }
}

/// How many calls may be inside of each other, and how many expressions there may be in all.
const DEEPEST: u32 = 2000;
const LONGEST: u64 = 5_000_000;

/// How many of them are kept, for people.
const MOST_WAITS: usize = 50;

/// Something that calls back after the first screen, or that isn't known before somebody looks at it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Wait {
    /// What it is, as in "`setTimeout`".
    pub what: String,
    /// Where the calls are that led to it, the innermost first.
    pub at: Vec<Span>,
}

/// A browser that has loaded the script.
pub(super) struct Browser<'a> {
    pub script: &'a Script,
    /// The items by variable, and their values if they were needed.
    items: HashMap<Var, &'a Expr>,
    known: RefCell<HashMap<Var, V<'a>>>,
    pub dom: RefCell<Dom>,
    /// The object of each node that somebody has seen.
    pub nodes: RefCell<HashMap<super::dom::Id, V<'a>>>,
    pub globals: RefCell<HashMap<Symbol, V<'a>>>,
    pub body: super::dom::Id,
    pub root: super::dom::Id,
    /// The path that the page is for.
    pub place: String,
    /// The copies of templates in the order in which they were made: their first and last nodes.
    pub made: RefCell<Vec<(super::dom::Id, super::dom::Id)>>,
    /// What was asked for that calls back later.
    pub waits: RefCell<Vec<Wait>>,
    /// The router wants to hear of other places.
    pub moves: Cell<bool>,
    /// The address that the script has given to the page last.
    pub went: RefCell<Option<String>>,
    /// Where the program has the calls that are running, the innermost last.
    at: RefCell<Vec<Span>>,
    /// What the script has set as the title of the page.
    pub title: RefCell<Option<String>>,
    /// JavaScript that has to be true for the page to be right.
    pub assumed: RefCell<Vec<String>>,
    /// What that is about, for people.
    pub about: RefCell<Vec<Wait>>,
    /// The script can fill in what isn't known here.
    pub leaves_out: bool,
    /// Where that is.
    pub holes: RefCell<Vec<Hole>>,
    /// Something wasn't known, whether it can be seen or not.
    pub was_unsure: Cell<bool>,
    /// Elements whose contents need a layout.
    pub later: RefCell<Vec<Hole>>,
    depth: Cell<u32>,
    steps: Cell<u64>,
}

impl Drop for Browser<'_> {
    /// There is one for each route and one more to look at its page, and each of them has a list of all routes.
    fn drop(&mut self) {
        let mut all: Vec<V> = self.known.take().into_values().collect();
        all.extend(self.nodes.take().into_values());
        all.extend(self.globals.take().into_values());
        forget(all);
    }
}

pub(super) fn asks<'a, T>(what: impl Into<String>) -> Result<'a, T> {
    Err(Stop::Asks(what.into()))
}

pub(super) fn error<'a>(kind: &'static str, what: &str) -> V<'a> {
    let error = V::object(Kind::Error(kind));
    if let V::Obj(o) = &error {
        let message = Slot::Value(V::str(what));
        o.props.borrow_mut().set(Symbol::new("message"), message);
    }
    error
}

/// What an exception says.
pub(super) fn message(error: &V<'_>) -> String {
    let V::Obj(o) = error else {
        return "without a message".to_owned();
    };
    match o.props.borrow().get(Symbol::new("message")) {
        Some(Slot::Value(V::Str(text))) => text.to_string(),
        _ => "without a message".to_owned(),
    }
}

/// `v !== (v = …)`, by which views find out whether something has changed. Where `v` has nothing yet, everything has.
fn is_news(test: &Expr, scope: &Scope<'_>) -> bool {
    match test {
        Expr::Binary(Binary::Ne, sides) => matches!(&**sides,
            (Expr::Var(old), Expr::Assign(None, new)) if new.0 == Expr::Var(*old)
                && matches!(scope.get(*old), Some(V::Undefined))),
        Expr::Binary(Binary::BitOr, sides) => is_news(&sides.0, scope) && is_news(&sides.1, scope),
        _ => false,
    }
}

pub(super) fn type_error<'a, T>(what: &str) -> Result<'a, T> {
    Err(Stop::Throws(error("TypeError", what)))
}

impl<'a> Browser<'a> {
    pub fn new(script: &'a Script, place: &str) -> Self {
        let mut dom = Dom::default();
        let root = dom.element("html", true);
        let body = dom.element("body", true);
        dom.insert(root, body, None);
        let of_runtime = script.items[..script.of_runtime].iter();
        let mut names = of_runtime.map(|item| script.vars.name(item.var));
        Self {
            script,
            leaves_out: names.any(|name| name.as_str() == "isGap"),
            holes: RefCell::default(),
            was_unsure: Cell::new(false),
            later: RefCell::default(),
            items: (script.items.iter())
                .map(|item| (item.var, &item.value))
                .collect(),
            known: RefCell::default(),
            dom: RefCell::new(dom),
            nodes: RefCell::default(),
            globals: RefCell::default(),
            body,
            root,
            place: place.to_owned(),
            made: RefCell::default(),
            waits: RefCell::default(),
            moves: Cell::new(false),
            went: RefCell::default(),
            at: RefCell::default(),
            title: RefCell::default(),
            assumed: RefCell::default(),
            about: RefCell::default(),
            depth: Cell::new(0),
            steps: Cell::new(0),
        }
    }

    /// The value of a function or constant of the script.
    pub fn item(&self, var: Var) -> Result<'a> {
        if let Some(value) = self.known.borrow().get(&var) {
            return Ok(value.clone());
        }
        let name = self.script.vars.name(var);
        let is_known = matches!(
            name.as_str(),
            "lookAround" | "lookOut" | "hearLaunches" | "makeRuler" | "textSize"
        );
        if is_known && self.runtime(name.as_str()) == Some(var) {
            return Ok(V::object(Kind::Global(name)));
        }
        let Some(value) = self.items.get(&var) else {
            return if self.script.imports.iter().any(|(own, _)| *own == var) {
                asks("a package")
            } else {
                type_error(&format!("{name} is not there yet"))
            };
        };
        let value = self.expr(value, &Scope::new(None))?;
        self.known.borrow_mut().insert(var, value.clone());
        Ok(value)
    }

    /// How a function or constant of the script is written.
    pub fn item_of(&self, var: Var) -> Option<&'a Expr> {
        self.items.get(&var).copied()
    }

    /// Whether it belongs to the runtime.
    pub fn is_of_runtime(&self, var: Var) -> bool {
        let mut items = self.script.items[..self.script.of_runtime].iter();
        items.any(|item| item.var == var)
    }

    /// What the runtime has under this name, if the script needs it.
    pub fn runtime(&self, name: &str) -> Option<Var> {
        let items = &self.script.items[..self.script.of_runtime];
        let found = (items.iter()).find(|item| self.script.vars.name(item.var).as_str() == name);
        found.map(|item| item.var)
    }

    /// Its value.
    pub fn named(&self, name: &str) -> Result<'a> {
        match self.runtime(name) {
            Some(var) => self.item(var),
            None => asks(format!("`{name}`")),
        }
    }

    /// Runs the constants that do something, in their order.
    pub fn load(&self) -> Result<'a, ()> {
        for item in self.script.items.iter().filter(|item| !item.pure) {
            self.item(item.var)?;
        }
        Ok(())
    }

    /// Runs one of the statements that start the script.
    pub fn start(&self, stmt: &'a Stmt) -> Result<'a, ()> {
        self.stmt(stmt, &Scope::new(None)).map(|_| ())
    }

    pub fn value(&self, e: &'a Expr) -> Result<'a> {
        self.expr(e, &Scope::new(None))
    }

    /// Notes that something is asked for that calls back later.
    pub fn waits_for(&self, what: &str) {
        self.waits_because(what, self.here(what).at);
    }

    /// The same for something that was asked for at another place.
    pub fn waits_because(&self, what: &str, at: Vec<Span>) {
        let wait = Wait {
            what: what.to_owned(),
            at,
        };
        let mut waits = self.waits.borrow_mut();
        if waits.len() < MOST_WAITS && !waits.contains(&wait) {
            waits.push(wait);
        }
    }

    /// The same with the place where the program is.
    pub fn here(&self, what: &str) -> Wait {
        Wait {
            what: what.to_owned(),
            at: self.at.borrow().iter().rev().copied().collect(),
        }
    }

    // Calls

    pub fn call(&self, f: &V<'a>, args: Vec<V<'a>>) -> Result<'a> {
        self.call_on(f, V::Undefined, args)
    }

    pub fn call_on(&self, f: &V<'a>, this: V<'a>, args: Vec<V<'a>>) -> Result<'a> {
        match f.kind() {
            Some(Kind::Func(func, scope)) => self.run(func, scope, this, args),
            Some(Kind::Method(of, name)) => self.method(of, *name, args),
            Some(Kind::Global(name)) => self.global_call(*name, args),
            _ => type_error(&format!("a {} is not a function", f.type_name())),
        }
    }

    fn run(
        &self,
        func: &'a Func,
        scope: &Rc<Scope<'a>>,
        this: V<'a>,
        args: Vec<V<'a>>,
    ) -> Result<'a> {
        if func.kind == FuncKind::Generator {
            let scope = scope.clone();
            let steps = Steps {
                func,
                scope,
                this,
                args,
            };
            return Ok(V::object(Kind::Steps(Cell::new(Some(Box::new(steps))))));
        }
        if func.is_async {
            self.waits_for("something that takes time");
            return Ok(V::object(Kind::Promise));
        }
        self.enter(func, scope, this, args)
    }

    /// `steps.next()`, `steps.return()` and `yield* steps`: runs what a generator function does before it waits.
    pub fn go_on(&self, steps: &Cell<Option<Box<Steps<'a>>>>) -> Result<'a> {
        let Some(steps) = steps.take() else {
            return asks(LATER);
        };
        self.enter(steps.func, &steps.scope, steps.this, steps.args)
    }

    fn enter(
        &self,
        func: &'a Func,
        scope: &Rc<Scope<'a>>,
        this: V<'a>,
        args: Vec<V<'a>>,
    ) -> Result<'a> {
        if self.depth.get() > DEEPEST {
            return asks("too many calls inside of each other");
        }
        let scope = Rc::new(Scope {
            vars: RefCell::default(),
            this: (func.kind == FuncKind::Function).then_some(this),
            up: Some(scope.clone()),
        });
        let mut args = args.into_iter();
        for (param, default) in &func.params {
            let value = args.next().unwrap_or(V::Undefined);
            self.bind_or(param, default.as_ref(), value, &scope)?;
        }
        if let Some(rest) = func.rest {
            scope.declare(rest, V::list(args.collect()));
        }
        self.depth.set(self.depth.get() + 1);
        let flow = self.stmts(&func.body, &scope);
        self.depth.set(self.depth.get() - 1);
        Ok(match flow? {
            Flow::Return(value) => value,
            _ => V::Undefined,
        })
    }

    // Declarations

    fn bind_or(
        &self,
        to: &'a Binding,
        default: Option<&'a Expr>,
        value: V<'a>,
        scope: &Rc<Scope<'a>>,
    ) -> Result<'a, ()> {
        let value = match (default, value) {
            (Some(default), V::Undefined) => self.settled(default, scope)?,
            (_, value) => value,
        };
        self.bind(to, value, scope)
    }

    fn bind(&self, to: &'a Binding, value: V<'a>, scope: &Rc<Scope<'a>>) -> Result<'a, ()> {
        match to {
            Binding::Var(var) => scope.declare(*var, value),
            Binding::Array(parts, rest) => {
                let mut items = self.items(&value)?.into_iter();
                for part in parts {
                    let item = items.next().unwrap_or(V::Undefined);
                    if let Some((to, default)) = part {
                        self.bind_or(to, default.as_ref(), item, scope)?;
                    }
                }
                if let Some(rest) = rest {
                    scope.declare(*rest, V::list(items.collect()));
                }
            }
            Binding::Object(parts) => {
                for (name, to, default) in parts {
                    let value = self.get(&value, name.text)?;
                    self.bind_or(to, default.as_ref(), value, scope)?;
                }
            }
        }
        Ok(())
    }

    // Statements

    fn block(&self, stmts: &'a [Stmt], scope: &Rc<Scope<'a>>) -> Result<'a, Flow<'a>> {
        // Only declarations need a scope of their own.
        if (stmts.iter()).any(|stmt| matches!(stmt.kind, StmtKind::Let(..))) {
            self.stmts(stmts, &Scope::new(Some(scope.clone())))
        } else {
            self.stmts(stmts, scope)
        }
    }

    fn stmts(&self, stmts: &'a [Stmt], scope: &Rc<Scope<'a>>) -> Result<'a, Flow<'a>> {
        for stmt in stmts {
            match self.stmt(stmt, scope)? {
                Flow::Next => {}
                other => return Ok(other),
            }
        }
        Ok(Flow::Next)
    }

    fn stmt(&self, stmt: &'a Stmt, scope: &Rc<Scope<'a>>) -> Result<'a, Flow<'a>> {
        match &stmt.kind {
            StmtKind::Expr(e) => {
                self.expr(e, scope)?;
            }
            StmtKind::Let(_, parts) => {
                for (to, value) in parts {
                    let value = match value {
                        Some(value) => self.settled(value, scope)?,
                        None => V::Undefined,
                    };
                    self.bind(to, value, scope)?;
                }
            }
            StmtKind::Return(value) => {
                let value = value.as_ref().map(|e| self.settled(e, scope));
                return Ok(Flow::Return(value.transpose()?.unwrap_or(V::Undefined)));
            }
            StmtKind::Throw(e) => return Err(Stop::Throws(self.expr(e, scope)?)),
            StmtKind::If(test, then, or_else) => {
                let is_new = self.leaves_out && is_news(test, scope);
                let value = self.expr(test, scope)?;
                if is_new && unknown_about(&value).is_some() {
                    return self.block(then, scope);
                }
                let is_true = self.is_true(&value)?;
                return self.block(if is_true { then } else { or_else }, scope);
            }
            StmtKind::Block(stmts) => return self.block(stmts, scope),
            StmtKind::Label(label, inner) => return self.labeled(Some(*label), inner, scope),
            StmtKind::Break(label) => return Ok(Flow::Break(*label)),
            StmtKind::Continue(label) => return Ok(Flow::Continue(*label)),
            StmtKind::Try(of) => return self.try_all(of, scope),
            _ => return self.labeled(None, stmt, scope),
        }
        Ok(Flow::Next)
    }

    /// A loop, or something else that has a label.
    fn labeled(
        &self,
        label: Option<Var>,
        stmt: &'a Stmt,
        scope: &Rc<Scope<'a>>,
    ) -> Result<'a, Flow<'a>> {
        // Whether the loop ends, and what happens then.
        let ends = |flow: Flow<'a>| match flow {
            Flow::Next | Flow::Continue(None) => None,
            Flow::Continue(to) if to == label => None,
            Flow::Break(None) => Some(Flow::Next),
            Flow::Break(to) if to == label => Some(Flow::Next),
            other => Some(other),
        };
        match &stmt.kind {
            StmtKind::While(test, body) => {
                while self.is_true(&self.expr(test, scope)?)? {
                    if let Some(flow) = ends(self.block(body, scope)?) {
                        return Ok(flow);
                    }
                }
            }
            StmtKind::DoWhile(body, test) => loop {
                if let Some(flow) = ends(self.block(body, scope)?) {
                    return Ok(flow);
                }
                if !self.is_true(&self.expr(test, scope)?)? {
                    break;
                }
            },
            StmtKind::For(of) => {
                let mut round = Scope::new(Some(scope.clone()));
                if let Some(first) = &of.first {
                    self.stmt(first, &round)?;
                }
                loop {
                    if let Some(test) = &of.test
                        && !self.is_true(&self.expr(test, &round)?)?
                    {
                        break;
                    }
                    if let Some(flow) = ends(self.block(&of.body, &round)?) {
                        return Ok(flow);
                    }
                    // Functions keep the variables of the round in which they were made.
                    let vars = round.vars.borrow().clone();
                    round = Rc::new(Scope {
                        vars: RefCell::new(vars),
                        this: None,
                        up: Some(scope.clone()),
                    });
                    if let Some(next) = &of.next {
                        self.expr(next, &round)?;
                    }
                }
            }
            StmtKind::ForOf(of) => {
                if of.waits {
                    return asks(LATER);
                }
                return self.for_of(of, scope, ends);
            }
            _ => {
                return Ok(match self.stmt(stmt, scope)? {
                    Flow::Break(to) if to.is_some() && to == label => Flow::Next,
                    other => other,
                });
            }
        }
        Ok(Flow::Next)
    }

    fn for_of(
        &self,
        of: &'a ForOf,
        scope: &Rc<Scope<'a>>,
        ends: impl Fn(Flow<'a>) -> Option<Flow<'a>>,
    ) -> Result<'a, Flow<'a>> {
        let items = self.expr(&of.items, scope)?;
        let once = |item: V<'a>| {
            let round = Scope::new(Some(scope.clone()));
            self.bind(&of.item, item, &round)?;
            Ok(ends(self.block(&of.body, &round)?))
        };
        if let (false, Some(Kind::List(list))) = (of.keys, items.kind()) {
            // What is added while it runs is visited too.
            let mut i = 0;
            loop {
                let Some(item) = list.borrow().get(i).cloned() else {
                    return Ok(Flow::Next);
                };
                if let Some(flow) = once(item)? {
                    return Ok(flow);
                }
                i += 1;
            }
        }
        let items = if of.keys {
            let names = self.keys(&items)?;
            names
                .into_iter()
                .map(|name| V::str(name.as_str()))
                .collect()
        } else {
            self.items(&items)?
        };
        for item in items {
            if let Some(flow) = once(item)? {
                return Ok(flow);
            }
        }
        Ok(Flow::Next)
    }

    fn try_all(&self, of: &'a Try, scope: &Rc<Scope<'a>>) -> Result<'a, Flow<'a>> {
        let mut result = self.block(&of.body, scope);
        // What isn't known here isn't an exception of the program.
        if let (Err(Stop::Throws(error)), Some((name, body))) = (&result, &of.catch) {
            let own = Scope::new(Some(scope.clone()));
            if let Some(name) = name {
                self.bind(name, error.clone(), &own)?;
            }
            result = self.block(body, &own);
        }
        if let Some(last) = &of.finally
            && !matches!(result, Err(Stop::Asks(_) | Stop::Waits(_)))
        {
            match self.block(last, scope)? {
                Flow::Next => {}
                other => return Ok(other),
            }
        }
        result
    }

    // Expressions

    fn exprs(&self, list: &'a [Expr], scope: &Rc<Scope<'a>>) -> Result<'a, Vec<V<'a>>> {
        let mut out = Vec::with_capacity(list.len());
        for e in list {
            match e {
                Expr::Spread(of) => {
                    let items = self.expr(of, scope)?;
                    out.extend(self.items(&items)?);
                }
                Expr::Hole => out.push(V::Undefined),
                _ => out.push(self.settled(e, scope)?),
            }
        }
        Ok(out)
    }

    /// Counts the steps, so that no program can keep the compiler busy for long.
    fn work(&self, steps: usize) -> Result<'a, ()> {
        self.steps.set(self.steps.get() + steps as u64);
        if self.steps.get() > LONGEST {
            return asks("too much work");
        }
        Ok(())
    }

    /// Going through something with so many items or bytes, or copying it, is work too, and takes memory.
    pub fn go_through(&self, count: usize) -> Result<'a, ()> {
        self.work(count / 4)
    }

    pub fn expr(&self, e: &'a Expr, scope: &Rc<Scope<'a>>) -> Result<'a> {
        self.work(1)?;
        Ok(match e {
            Expr::Undefined => V::Undefined,
            Expr::Null => V::Null,
            Expr::Bool(b) => V::Bool(*b),
            Expr::Num(x) => V::Num(*x),
            Expr::Str(text) => V::str(text.as_str()),
            Expr::Regex(text) => V::object(Kind::Regex(*text)),
            Expr::Template(parts) => {
                let (texts, values) = &**parts;
                let mut out = texts[0].as_str().to_owned();
                for (value, text) in values.iter().zip(&texts[1..]) {
                    out.push_str(&self.text(&self.expr(value, scope)?)?);
                    out.push_str(text.as_str());
                }
                self.go_through(out.len())?;
                V::str(out)
            }
            Expr::Var(var) => match scope.get(*var) {
                Some(value) => value,
                None => self.item(*var)?,
            },
            Expr::Global(name) => self.global(*name)?,
            Expr::This => {
                let this = scope.around().find_map(|scope| scope.this.clone());
                this.unwrap_or(V::Undefined)
            }
            Expr::Array(items) => V::list(self.exprs(items, scope)?),
            Expr::Object(props) => self.object(props, scope)?,
            Expr::Func(func) => V::object(Kind::Func(func, scope.clone())),
            Expr::Unary(op, of) => self.unary(*op, of, scope)?,
            Expr::Update { up, prefix, of } => {
                let place = self.place(of, scope)?;
                let old = self.read(&place, scope)?;
                let by = if *up { Binary::Add } else { Binary::Sub };
                let one = if matches!(old, V::Big(_)) {
                    V::Big(1)
                } else {
                    V::Num(1.0)
                };
                let new = self.binary(by, &old, &one)?;
                self.write(&place, new.clone(), scope)?;
                if *prefix { new } else { old }
            }
            Expr::Binary(op, sides) => {
                let left = self.expr(&sides.0, scope)?;
                let is_done = match op {
                    Binary::And => !self.is_true(&left)?,
                    Binary::Or => self.is_true(&left)?,
                    Binary::Else => {
                        self.all_known(std::slice::from_ref(&left))?;
                        !left.is_nothing()
                    }
                    _ => {
                        let right = self.expr(&sides.1, scope)?;
                        return self.binary(*op, &left, &right);
                    }
                };
                if is_done {
                    left
                } else {
                    self.expr(&sides.1, scope)?
                }
            }
            Expr::Assign(op, sides) => self.assign(*op, &sides.0, &sides.1, scope)?,
            Expr::Cond(parts) => {
                let is_true = self.is_true(&self.expr(&parts.0, scope)?)?;
                self.expr(if is_true { &parts.1 } else { &parts.2 }, scope)?
            }
            Expr::Call(call) => self.call_expr(call, scope)?.unwrap_or(V::Undefined),
            Expr::New(call) => {
                let name = match &call.callee {
                    Expr::Global(name) => *name,
                    // `Intl.Segmenter`
                    Expr::Member(of, part, _) if let Expr::Global(of) = **of => {
                        Symbol::new(&format!("{of}.{}", part.text))
                    }
                    _ => return asks("a class"),
                };
                let args = self.exprs(&call.args, scope)?;
                self.make(name, args)?
            }
            Expr::Member(..) | Expr::Index(..) => self
                .chained(e, scope)?
                .map_or(V::Undefined, |(_, value)| value),
            Expr::Seq(list) => {
                let mut last = V::Undefined;
                for e in list {
                    last = self.expr(e, scope)?;
                }
                last
            }
            Expr::Big(digits) => match digits.as_str().parse() {
                Ok(n) => V::Big(n),
                Err(_) => return asks("a BigInt in another base"),
            },
            Expr::Raw(_) => return asks("JavaScript of the program"),
            Expr::Yield(value) => {
                self.waits_for("something that takes time");
                let value = match value {
                    Some(value) => self.expr(value, scope)?,
                    None => V::Undefined,
                };
                return Err(Stop::Waits(value));
            }
            Expr::YieldAll(steps) => match self.expr(steps, scope)?.kind() {
                Some(Kind::Steps(steps)) => self.go_on(steps)?,
                _ => return asks("`yield*` with a list"),
            },
            Expr::Await(_) => return asks(LATER),
            Expr::Hole | Expr::Spread(_) => unreachable!("lists and calls look at these"),
        })
    }

    fn object(&self, props: &'a [Prop], scope: &Rc<Scope<'a>>) -> Result<'a> {
        let made = V::object(Kind::Plain);
        let V::Obj(object) = &made else {
            unreachable!("it was just made");
        };
        let set = |name, slot| object.props.borrow_mut().set(name, slot);
        for prop in props {
            match prop {
                Prop::Named(name, value) if name.text.as_str() == "__proto__" => {
                    if let V::Obj(proto) = self.expr(value, scope)? {
                        object.props.borrow_mut().proto = Some(proto);
                    }
                }
                Prop::Named(name, value) => {
                    set(name.text, Slot::Value(self.settled(value, scope)?));
                }
                Prop::Text(name, value) => set(*name, Slot::Value(self.settled(value, scope)?)),
                Prop::Computed(name, value) => {
                    let name = self.key(&self.expr(name, scope)?)?;
                    set(name, Slot::Value(self.settled(value, scope)?));
                }
                Prop::Spread(of) => {
                    let of = self.expr(of, scope)?;
                    if !matches!(of, V::Obj(_)) {
                        continue;
                    }
                    for name in self.keys(&of)? {
                        set(name, Slot::Value(self.get(&of, name)?));
                    }
                }
                Prop::Getter(name, func) => {
                    let func = V::object(Kind::Func(func, scope.clone()));
                    set(name.text, Slot::Getter(func));
                }
            }
        }
        Ok(made)
    }

    /// The object of a member and its value. Nothing if the chain ends at a `?.` before.
    fn chained(&self, e: &'a Expr, scope: &Rc<Scope<'a>>) -> Result<'a, Option<(V<'a>, V<'a>)>> {
        let (of, optional) = match e {
            Expr::Member(of, _, optional) => (&**of, *optional),
            Expr::Index(sides, optional) => (&sides.0, *optional),
            _ => unreachable!("those are the members"),
        };
        let Some(of) = self.link(of, scope)? else {
            return Ok(None);
        };
        if optional && of.is_nothing() {
            return Ok(None);
        }
        let value = match e {
            Expr::Member(_, name, _) => self.get(&of, name.text)?,
            Expr::Index(sides, _) => {
                let key = self.expr(&sides.1, scope)?;
                self.get_at(&of, &key)?
            }
            _ => unreachable!("those are the members"),
        };
        Ok(Some((of, value)))
    }

    /// A part of a chain with `?.`. Nothing if it has ended.
    fn link(&self, e: &'a Expr, scope: &Rc<Scope<'a>>) -> Result<'a, Option<V<'a>>> {
        match e {
            Expr::Member(..) | Expr::Index(..) => {
                Ok(self.chained(e, scope)?.map(|(_, value)| value))
            }
            Expr::Call(call) => self.call_expr(call, scope),
            _ => self.expr(e, scope).map(Some),
        }
    }

    fn call_expr(&self, call: &'a Call, scope: &Rc<Scope<'a>>) -> Result<'a, Option<V<'a>>> {
        if call.at == Span::default() {
            return self.call_here(call, scope);
        }
        self.at.borrow_mut().push(call.at);
        let result = self.call_here(call, scope);
        // What can't be known here ends the run, and then this is the place.
        if !matches!(result, Err(Stop::Asks(_))) {
            self.at.borrow_mut().pop();
        }
        result
    }

    fn call_here(&self, call: &'a Call, scope: &Rc<Scope<'a>>) -> Result<'a, Option<V<'a>>> {
        // A method that is here is called without making a value of it.
        if let Expr::Member(of, name, optional) = &call.callee
            && !call.optional
        {
            let Some(of) = self.link(of, scope)? else {
                return Ok(None);
            };
            if *optional && of.is_nothing() {
                return Ok(None);
            }
            if let Some(own) = self.own(&of, name.text)? {
                let args = self.exprs(&call.args, scope)?;
                return self.call_on(&own, of, args).map(Some);
            }
            let args = self.exprs(&call.args, scope)?;
            return self.method(&of, name.text, args).map(Some);
        }
        let (of, f) = match &call.callee {
            e @ (Expr::Member(..) | Expr::Index(..)) => match self.chained(e, scope)? {
                Some(found) => found,
                None => return Ok(None),
            },
            e => match self.link(e, scope)? {
                Some(f) => (V::Undefined, f),
                None => return Ok(None),
            },
        };
        if call.optional && f.is_nothing() {
            return Ok(None);
        }
        let args = self.exprs(&call.args, scope)?;
        if let (true, Expr::Var(var)) = (self.leaves_out, &call.callee) {
            return self.call_or_leave(*var, &f, args).map(Some);
        }
        self.call_on(&f, of, args).map(Some)
    }

    fn unary(&self, op: Unary, of: &'a Expr, scope: &Rc<Scope<'a>>) -> Result<'a> {
        if op == Unary::Delete {
            let (of, name) = match of {
                Expr::Member(of, name, _) => (self.expr(of, scope)?, name.text),
                Expr::Index(sides, _) => {
                    let of = self.expr(&sides.0, scope)?;
                    (of, self.key(&self.expr(&sides.1, scope)?)?)
                }
                _ => return asks("`delete`"),
            };
            self.remove(&of, name)?;
            return Ok(V::Bool(true));
        }
        let v = self.expr(of, scope)?;
        self.unary_of(op, &v)
    }

    fn assign(
        &self,
        op: Option<Binary>,
        to: &'a Expr,
        value: &'a Expr,
        scope: &Rc<Scope<'a>>,
    ) -> Result<'a> {
        let place = self.place(to, scope)?;
        let new = match op {
            None => self.settled(value, scope)?,
            Some(op) => {
                let old = self.read(&place, scope)?;
                match op {
                    Binary::And if !self.is_true(&old)? => return Ok(old),
                    Binary::Or if self.is_true(&old)? => return Ok(old),
                    Binary::Else if !old.is_nothing() => return Ok(old),
                    Binary::And | Binary::Or | Binary::Else => self.settled(value, scope)?,
                    _ => {
                        let value = self.settled(value, scope)?;
                        self.binary(op, &old, &value)?
                    }
                }
            }
        };
        self.write(&place, new.clone(), scope)?;
        Ok(new)
    }

    /// Finds what an assignment changes. The parts of a place are looked at once, and before the new value.
    fn place(&self, to: &'a Expr, scope: &Rc<Scope<'a>>) -> Result<'a, Place<'a>> {
        Ok(match to {
            Expr::Var(var) => Place::Var(*var),
            Expr::Member(of, name, _) => {
                Place::Property(self.expr(of, scope)?, V::str(name.text.as_str()))
            }
            Expr::Index(sides, _) => {
                Place::Property(self.expr(&sides.0, scope)?, self.expr(&sides.1, scope)?)
            }
            _ => Place::Parts(to),
        })
    }

    fn read(&self, place: &Place<'a>, scope: &Rc<Scope<'a>>) -> Result<'a> {
        match place {
            Place::Var(var) => scope.get(*var).map_or_else(|| self.item(*var), Ok),
            Place::Property(of, key) => self.get_at(of, key),
            Place::Parts(_) => asks("an assignment to something else"),
        }
    }

    fn write(&self, place: &Place<'a>, value: V<'a>, scope: &Rc<Scope<'a>>) -> Result<'a, ()> {
        match place {
            Place::Var(var) => {
                if !scope.set(*var, value.clone()) {
                    self.known.borrow_mut().insert(*var, value);
                }
            }
            Place::Property(of, key) => self.set_at(of, key, value)?,
            Place::Parts(Expr::Array(places)) => {
                let mut items = self.items(&value)?.into_iter();
                for to in places {
                    let item = items.next().unwrap_or(V::Undefined);
                    if !matches!(to, Expr::Hole) {
                        self.write(&self.place(to, scope)?, item, scope)?;
                    }
                }
            }
            Place::Parts(Expr::Object(parts)) => {
                for part in parts {
                    let Prop::Named(name, to) = part else {
                        return asks("an assignment to parts of an object");
                    };
                    let item = self.get(&value, name.text)?;
                    self.write(&self.place(to, scope)?, item, scope)?;
                }
            }
            Place::Parts(_) => return asks("an assignment to something else"),
        }
        Ok(())
    }

    // Properties of our own objects

    /// A property that was set, here or in what it inherits from.
    pub fn own(&self, of: &V<'a>, name: Symbol) -> Result<'a, Option<V<'a>>> {
        let V::Obj(object) = of else {
            return Ok(None);
        };
        let mut at: Rc<Obj<'a>> = object.clone();
        loop {
            let found = at.props.borrow().get(name).cloned();
            match found {
                Some(Slot::Value(value)) => return Ok(Some(value)),
                Some(Slot::Getter(f)) => return self.call_on(&f, of.clone(), Vec::new()).map(Some),
                None => {}
            }
            let up = at.props.borrow().proto.clone();
            match up {
                Some(up) => at = up,
                None => return Ok(None),
            }
        }
    }
}
