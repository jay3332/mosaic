//! A small and slow evaluator for the parts of the IR that need no runtime. It shares nothing with the optimizer but the text form of
//! numbers, so that a mistake in one shows up as a difference.

use mosaic_base::{Idx, Span};
use mosaic_ir::{const_intrinsics::float_to_string, *};

/// A value.
#[derive(Clone, Debug)]
pub enum V {
    Void,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    Parts(Vec<V>),
    Variant(u32, Vec<V>),
    None,
    Some(Box<V>),
    List(Vec<V>),
    Func(FuncId, Vec<V>),
}

impl V {
    /// The same bits. Function values are only compared by what they do elsewhere.
    pub fn same(&self, other: &Self) -> bool {
        let all =
            |a: &[Self], b: &[Self]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.same(b));
        match (self, other) {
            (Self::Void, Self::Void)
            | (Self::None, Self::None)
            | (Self::Func(..), Self::Func(..)) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Float(a), Self::Float(b)) => {
                a.to_bits() == b.to_bits() || (a.is_nan() && b.is_nan())
            }
            (Self::Str(a), Self::Str(b)) => a == b,
            (Self::Parts(a), Self::Parts(b)) | (Self::List(a), Self::List(b)) => all(a, b),
            (Self::Variant(a, p), Self::Variant(b, q)) => a == b && all(p, q),
            (Self::Some(a), Self::Some(b)) => a.same(b),
            _ => false,
        }
    }

    fn equals(&self, other: &Self) -> bool {
        let all = |a: &[Self], b: &[Self]| {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.equals(b))
        };
        match (self, other) {
            (Self::Float(a), Self::Float(b)) => a == b,
            (Self::Parts(a), Self::Parts(b)) | (Self::List(a), Self::List(b)) => all(a, b),
            (Self::Variant(a, p), Self::Variant(b, q)) => a == b && all(p, q),
            (Self::Some(a), Self::Some(b)) => a.equals(b),
            _ => self.same(other),
        }
    }

    fn int(&self) -> i64 {
        match self {
            Self::Int(i) => *i,
            other => panic!("not an integer: {other:?}"),
        }
    }
    fn float(&self) -> f64 {
        match self {
            Self::Float(f) => *f,
            other => panic!("not a float: {other:?}"),
        }
    }
    fn truth(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            other => panic!("not a bool: {other:?}"),
        }
    }
    fn text(&self) -> &str {
        match self {
            Self::Str(s) => s,
            other => panic!("not text: {other:?}"),
        }
    }
    fn items(&self) -> &[Self] {
        match self {
            Self::List(items) => items,
            other => panic!("not a list: {other:?}"),
        }
    }
}

/// Why evaluation left an expression.
#[derive(Clone, Debug)]
pub enum Exit {
    /// The program stops, at this place.
    Trap(Span),
    /// It takes too long for a test.
    TooLong,
    Return(V),
    Break,
    Continue,
}

type Result<T = V> = std::result::Result<T, Exit>;

/// How a run ended.
#[derive(Clone, Debug)]
pub enum Outcome {
    Value(V),
    Trap(Span),
    TooLong,
}

/// What runs with locals of its own.
#[derive(Clone, Copy, Debug)]
pub enum Running<'p> {
    Func(FuncId),
    Code(Option<CompId>, &'p Code),
}

/// Is told what happens.
#[allow(unused_variables)]
pub trait Watcher<'p> {
    /// An expression gave this.
    fn value(&self, e: &Expr, value: &V) {}
    /// The operation of an expression stopped the program.
    fn stop(&self, e: &Expr) {}
    /// An index in a place was used, and is in the list or not.
    fn index(&self, e: &Expr, is_inside: bool) {}
    /// A `place += e` stores this, or stopped the program.
    fn update(&self, s: &Stmt, value: Option<&V>) {}

    /// A body begins, inside of the one that ran until now.
    fn enter(&self, body: Running<'p>) {}
    /// It ended, or the program was stopped in it.
    fn leave(&self, is_stopped: bool) {}
    /// An expression begins.
    fn begin(&self, e: &Expr) {}
    /// It ended, with this value unless it was left early.
    fn end(&self, e: &Expr, value: Option<&V>, locals: &[Option<V>], cells: &[Option<V>]) {}
    /// A statement begins.
    fn begin_stmt(&self, s: &Stmt) {}
    /// It ended.
    fn end_stmt(&self, s: &Stmt) {}
    /// Locals were set, to values from this expression.
    fn set(&self, names: &[LocalId], from: Option<&Expr>) {}
    /// A place is read as a part of `+=` or of a call that changes it.
    fn read_place(&self, place: &Place) {}
    /// A place got another value.
    fn changed(&self, place: &Place) {}
}

/// Runs functions, with one instance of one component.
pub struct Machine<'p> {
    program: &'p Program,
    watcher: Option<&'p dyn Watcher<'p>>,
    /// Whether the watcher knows already what stopped the program.
    is_blamed: bool,
    comp: Option<CompId>,
    pub cells: Vec<Option<V>>,
    /// What was printed.
    pub trace: Vec<String>,
    fuel: u32,
}

impl<'p> Machine<'p> {
    pub fn new(program: &'p Program, comp: Option<CompId>) -> Self {
        match comp {
            Some(comp) => {
                let new = Self::instance(program, None, comp, vec![], 200_000);
                new.expect("states that are constants")
            }
            None => Self {
                program,
                watcher: None,
                is_blamed: false,
                comp,
                cells: Vec::new(),
                trace: Vec::new(),
                fuel: 200_000,
            },
        }
    }

    /// The same, with someone watching from the start.
    pub fn watched(program: &'p Program, comp: CompId, watcher: &'p dyn Watcher<'p>) -> Self {
        let new = Self::instance(program, Some(watcher), comp, vec![], 200_000);
        new.expect("states that don't stop")
    }

    /// An instance of a component with these properties.
    fn instance(
        program: &'p Program,
        watcher: Option<&'p dyn Watcher<'p>>,
        comp: CompId,
        props: Vec<(CellId, V)>,
        fuel: u32,
    ) -> Result<Self> {
        let decl = &program.comps[comp];
        let mut machine = Self {
            program,
            watcher,
            is_blamed: false,
            comp: Some(comp),
            cells: vec![None; decl.cells.len()],
            trace: Vec::new(),
            fuel,
        };
        for (cell, value) in props {
            machine.cells[cell.index()] = Some(value);
        }
        for prop in &decl.props {
            if machine.cells[prop.cell.index()].is_none() {
                let default = prop.default.as_ref().expect("a value or a default");
                machine.cells[prop.cell.index()] = Some(machine.code(default)?);
            }
        }
        for (id, cell) in decl.cells.iter_enumerated() {
            if let CellKind::State(code) = &cell.kind {
                machine.cells[id.index()] = Some(machine.code(code)?);
            }
        }
        Ok(machine)
    }

    fn code(&mut self, code: &'p Code) -> Result {
        self.code_of(self.comp, code)
    }

    fn code_of(&mut self, comp: Option<CompId>, code: &'p Code) -> Result {
        if let Some(watcher) = self.watcher {
            watcher.enter(Running::Code(comp, code));
        }
        let value = self.expr(&code.expr, &mut vec![None; code.locals.len()]);
        if let Some(watcher) = self.watcher {
            watcher.leave(value.is_err());
        }
        value
    }

    /// Tries a pattern on a value of `from`, and sets its names.
    fn bind(&mut self, p: &Pattern, v: &V, locals: &mut Vec<Option<V>>, from: Option<&Expr>) -> bool {
        let is_match = matches(p, v, locals, &mut self.cells);
        if let Some(watcher) = self.watcher.filter(|_| is_match) {
            let mut names = Vec::new();
            each_name(p, &mut names);
            watcher.set(&names, from);
        }
        is_match
    }

    /// Shows the views as text. `hovered` is the answer to every condition about interaction.
    pub fn render(&mut self, hovered: bool) -> Outcome {
        self.fuel = 200_000;
        let mut out = String::new();
        match self.block_views(BlockId(0), hovered, &mut out) {
            Ok(()) => Outcome::Value(V::Str(out)),
            Err(Exit::Trap(span)) => Outcome::Trap(span),
            Err(Exit::TooLong) => Outcome::TooLong,
            Err(other) => panic!("left a view with {other:?}"),
        }
    }

    fn block_views(&mut self, block: BlockId, hovered: bool, out: &mut String) -> Result<()> {
        let program = self.program;
        let decl = &program.comps[self.comp.unwrap()].blocks[block];
        self.views(&decl.views, hovered, out)
    }

    fn views(&mut self, views: &'p [View], hovered: bool, out: &mut String) -> Result<()> {
        for view in views {
            match view {
                View::Node(node) => {
                    let mut attrs = std::collections::BTreeMap::new();
                    self.style(&node.attrs, &node.rules, hovered, &mut attrs)?;
                    out.push_str(&format!("<{:?} {attrs:?}>", node.kind));
                    self.views(&node.children, hovered, out)?;
                    out.push_str("</>\n");
                }
                View::If {
                    cond,
                    then,
                    or_else,
                    ..
                } => {
                    if self.code(cond)?.truth() {
                        self.block_views(*then, hovered, out)?;
                    } else if let Some(or_else) = or_else {
                        self.block_views(*or_else, hovered, out)?;
                    }
                }
                View::Match { value, arms, .. } => {
                    let value = self.code(value)?;
                    for arm in arms {
                        if matches(&arm.pattern, &value, &mut vec![], &mut self.cells)
                            && match &arm.guard {
                                Some(guard) => self.code(guard)?.truth(),
                                None => true,
                            }
                        {
                            self.block_views(arm.body, hovered, out)?;
                            break;
                        }
                    }
                }
                View::For {
                    iter,
                    pattern,
                    body,
                    ..
                } => {
                    for item in self.code(iter)?.items().to_vec() {
                        assert!(matches(pattern, &item, &mut vec![], &mut self.cells));
                        self.block_views(*body, hovered, out)?;
                    }
                }
                View::Comp(usage) => {
                    let mut props = Vec::new();
                    for (cell, code) in &usage.props {
                        props.push((*cell, self.code(code)?));
                    }
                    let mut inner = Self::instance(self.program, self.watcher, usage.comp, props, self.fuel)?;
                    let mut attrs = std::collections::BTreeMap::new();
                    self.style(&usage.outer, &usage.outer_rules, hovered, &mut attrs)?;
                    out.push_str(&format!("({attrs:?}"));
                    inner.block_views(BlockId(0), hovered, out)?;
                    out.push_str(")\n");
                    self.fuel = inner.fuel;
                }
                other => panic!("can't show {other:?}"),
            }
        }
        Ok(())
    }

    fn style(
        &mut self,
        attrs: &'p [Attr],
        rules: &'p [Rule],
        hovered: bool,
        out: &mut std::collections::BTreeMap<String, String>,
    ) -> Result<()> {
        for attr in attrs {
            out.insert(
                format!("{:?}", attr.prop),
                format!("{:?}", self.code(&attr.value)?),
            );
        }
        for rule in rules {
            let holds = self.holds(&rule.cond, hovered)?;
            for attr in &rule.attrs {
                // Computed even while the rule doesn't apply.
                let value = format!("{:?}", self.code(&attr.value)?);
                if holds {
                    out.insert(format!("{:?}", attr.prop), value);
                }
            }
        }
        Ok(())
    }

    fn holds(&mut self, cond: &'p StyleCond, hovered: bool) -> Result<bool> {
        Ok(match cond {
            StyleCond::Interaction(_) => hovered,
            StyleCond::Code(code) => self.code(code)?.truth(),
            StyleCond::Not(cond) => !self.holds(cond, hovered)?,
            // Every part is looked at, since they are slots of their own.
            StyleCond::All(all) => {
                let all: Result<Vec<bool>> = all.iter().map(|c| self.holds(c, hovered)).collect();
                all?.into_iter().all(|b| b)
            }
            StyleCond::Any(any) => {
                let any: Result<Vec<bool>> = any.iter().map(|c| self.holds(c, hovered)).collect();
                any?.into_iter().any(|b| b)
            }
            other => panic!("can't check {other:?}"),
        })
    }

    /// Calls a function with a fresh allowance of time.
    pub fn run(&mut self, func: FuncId, args: Vec<V>) -> Outcome {
        self.fuel = 200_000;
        self.is_blamed = false;
        match self.call(func, Vec::new(), args, Span::default()) {
            Ok(value) => Outcome::Value(value),
            Err(Exit::Trap(span)) => Outcome::Trap(span),
            Err(Exit::TooLong) => Outcome::TooLong,
            Err(other) => panic!("left a function with {other:?}"),
        }
    }

    fn call(&mut self, id: FuncId, captures: Vec<V>, args: Vec<V>, at: Span) -> Result {
        Ok(self.call_with_self(id, captures, args, at)?.0)
    }

    /// Gives the last value of the first parameter too.
    fn call_with_self(
        &mut self,
        id: FuncId,
        captures: Vec<V>,
        args: Vec<V>,
        at: Span,
    ) -> Result<(V, Option<V>)> {
        let func = &self.program.funcs[id];
        match &func.body {
            FuncBody::Expr(body) => {
                let first = captures.len();
                let mut locals: Vec<Option<V>> =
                    captures.into_iter().chain(args).map(Some).collect();
                assert_eq!(
                    locals.len() as u32,
                    func.captures + func.params,
                    "{}",
                    func.name
                );
                locals.resize(func.locals.len(), None);
                if let Some(watcher) = self.watcher {
                    watcher.enter(Running::Func(id));
                }
                let result = self.expr(body, &mut locals);
                if let Some(watcher) = self.watcher {
                    watcher.leave(matches!(result, Err(Exit::Trap(_) | Exit::TooLong)));
                }
                let value = match result {
                    Err(Exit::Return(value)) => value,
                    other => other?,
                };
                let this = if func.inout_self {
                    locals[first].take()
                } else {
                    None
                };
                Ok((value, this))
            }
            FuncBody::Intrinsic(name) => self.intrinsic(name.as_str(), args, at),
            other => panic!("can't run {other:?}"),
        }
    }

    fn intrinsic(&mut self, name: &str, mut args: Vec<V>, at: Span) -> Result<(V, Option<V>)> {
        let index = |list: &V, i: &V| {
            usize::try_from(i.int())
                .ok()
                .filter(|i| *i < list.items().len())
        };
        let value = match name {
            "print" => {
                self.trace.push(args[0].text().to_string());
                V::Void
            }
            "list.count" => V::Int(args[0].items().len() as i64),
            "list.at" => match index(&args[0], &args[1]) {
                Some(i) => args[0].items()[i].clone(),
                None => return Err(Exit::Trap(at)),
            },
            "list.get" => match index(&args[0], &args[1]) {
                Some(i) => V::Some(Box::new(args[0].items()[i].clone())),
                None => V::None,
            },
            "list.push" => {
                let item = args.remove(1);
                if let V::List(items) = &mut args[0] {
                    items.push(item);
                }
                return Ok((V::Void, Some(args.remove(0))));
            }
            "list.remove" => {
                let Some(i) = index(&args[0], &args[1]) else {
                    return Err(Exit::Trap(at));
                };
                let mut list = args.remove(0);
                let V::List(items) = &mut list else {
                    unreachable!()
                };
                let removed = items.remove(i);
                return Ok((removed, Some(list)));
            }
            "string.count" => V::Int(args[0].text().chars().count() as i64),
            "string.slice" => {
                let chars: Vec<char> = args[0].text().chars().collect();
                let clamp = |v: &V| v.int().clamp(0, chars.len() as i64) as usize;
                let (from, to) = (clamp(&args[1]), clamp(&args[2]));
                V::Str(chars.get(from..to).unwrap_or(&[]).iter().collect())
            }
            "list.slice" => {
                let items = args[0].items();
                let clamp = |v: &V| v.int().clamp(0, items.len() as i64) as usize;
                let (from, to) = (clamp(&args[1]), clamp(&args[2]));
                V::List(items.get(from..to).unwrap_or(&[]).to_vec())
            }
            "list.concat" => {
                let (a, b) = (args[0].items(), args[1].items());
                V::List(a.iter().chain(b).cloned().collect())
            }
            "list.insert" => {
                let (item, at_index) = (args[1].clone(), args[2].int());
                let mut list = args.remove(0);
                if let V::List(items) = &mut list {
                    if !(0..=items.len() as i64).contains(&at_index) {
                        return Err(Exit::Trap(at));
                    }
                    items.insert(at_index as usize, item);
                }
                return Ok((V::Void, Some(list)));
            }
            "string.index_of" => {
                let chars: Vec<char> = args[0].text().chars().collect();
                let part: Vec<char> = args[1].text().chars().collect();
                let mut at = args[2].int().max(0) as usize..=chars.len();
                let found = at.find(|at| chars.get(*at..at + part.len()) == Some(&part));
                found.map_or(V::None, |i| V::Some(Box::new(V::Int(i as i64))))
            }
            "uint8.from" => match args[0].int() {
                i @ 0..=255 => V::Some(Box::new(V::Int(i))),
                _ => V::None,
            },
            "uint8.clamped" => V::Int(args[0].int().clamp(0, 255)),
            "wrapping_mul" => {
                V::Int(i64::from((args[0].int() as i32).wrapping_mul(args[1].int() as i32)))
            }
            "saturating_add" => {
                V::Int((args[0].int() + args[1].int()).clamp(i32::MIN.into(), i32::MAX.into()))
            }
            "float.floor" => {
                let floor = args[0].float().floor();
                if !(-2_147_483_648.0..=2_147_483_647.0).contains(&floor) {
                    return Err(Exit::Trap(at));
                }
                V::Int(floor as i64)
            }
            other => panic!("no intrinsic {other}"),
        };
        Ok((value, None))
    }

    fn all(&mut self, es: &[Expr], locals: &mut Vec<Option<V>>) -> Result<Vec<V>> {
        es.iter().map(|e| self.expr(e, locals)).collect()
    }

    fn spend(&mut self) -> Result<()> {
        self.fuel = self.fuel.checked_sub(1).ok_or(Exit::TooLong)?;
        Ok(())
    }

    fn range(&self, ty: TyId) -> Option<(i64, i64)> {
        match self.program.types.get(ty) {
            Ty::Int(IntTy::U64) => panic!("uint64 isn't tested"),
            Ty::Int(ty) => {
                let (least, greatest) = ty.range();
                Some((least as i64, greatest as i64))
            }
            Ty::Refined(id) => self.range(self.program.refined[*id].base),
            _ => None,
        }
    }

    fn binary(&self, op: BinaryOp, ty: TyId, a: &V, b: &V, at: Span) -> Result {
        use BinaryOp::*;
        let order = match (a, b) {
            (V::Int(a), V::Int(b)) => a.partial_cmp(b),
            (V::Float(a), V::Float(b)) => a.partial_cmp(b),
            (V::Str(a), V::Str(b)) => a.partial_cmp(b),
            _ => None,
        };
        match op {
            Eq => return Ok(V::Bool(a.equals(b))),
            Ne => return Ok(V::Bool(!a.equals(b))),
            Lt => return Ok(V::Bool(order.is_some_and(|o| o.is_lt()))),
            Le => return Ok(V::Bool(order.is_some_and(|o| o.is_le()))),
            Gt => return Ok(V::Bool(order.is_some_and(|o| o.is_gt()))),
            Ge => return Ok(V::Bool(order.is_some_and(|o| o.is_ge()))),
            _ => {}
        }
        if let (V::Float(a), V::Float(b)) = (a, b) {
            return Ok(V::Float(match op {
                Add => a + b,
                Sub => a - b,
                Mul => a * b,
                Div => a / b,
                Rem => a % b,
                _ => panic!("{op:?} on floats"),
            }));
        }
        let (a, b) = (i128::from(a.int()), i128::from(b.int()));
        let (least, greatest) = self.range(ty).expect("an integer type");
        let (least, greatest) = (i128::from(least), i128::from(greatest));
        let bits = 128 - (greatest - least).leading_zeros();
        let value = match op {
            Add => a + b,
            Sub => a - b,
            Mul => a * b,
            Div if b != 0 => a / b,
            Rem if b != 0 => a % b,
            BitAnd => a & b,
            BitOr => a | b,
            BitXor => a ^ b,
            Shr if (0..bits.into()).contains(&b) => a >> b,
            Shl if (0..bits.into()).contains(&b) => {
                // Bits that leave the type are gone.
                let value = (a << b) & ((1 << bits) - 1);
                if value > greatest { value - (1 << bits) } else { value }
            }
            _ => return Err(Exit::Trap(at)),
        };
        if (least..=greatest).contains(&value) {
            Ok(V::Int(value as i64))
        } else {
            Err(Exit::Trap(at))
        }
    }

    pub fn expr(&mut self, e: &Expr, locals: &mut Vec<Option<V>>) -> Result {
        self.spend()?;
        if let Some(watcher) = self.watcher {
            watcher.begin(e);
        }
        let result = self.evaluate(e, locals);
        if let Some(watcher) = self.watcher {
            watcher.end(e, result.as_ref().ok(), locals, &self.cells);
            match &result {
                Ok(value) => watcher.value(e, value),
                Err(Exit::Trap(_)) if !std::mem::replace(&mut self.is_blamed, true) => {
                    watcher.stop(e);
                }
                Err(_) => {}
            }
        }
        result
    }

    fn evaluate(&mut self, e: &Expr, locals: &mut Vec<Option<V>>) -> Result {
        Ok(match &e.kind {
            ExprKind::Const(c) => constant(c),
            ExprKind::Local(id) => locals[id.index()].clone().expect("a local that is set"),
            ExprKind::Cell(id) => match &self.cells[id.index()] {
                Some(value) => value.clone(),
                None => {
                    let comp = &self.program.comps[self.comp.unwrap()];
                    let (CellKind::Computed(code) | CellKind::Let(code)) = &comp.cells[*id].kind
                    else {
                        panic!("cell {} has no value", comp.cells[*id].name)
                    };
                    self.code(code)?
                }
            },
            ExprKind::Global(id) => self.code_of(None, &self.program.globals[*id].value)?,
            ExprKind::Unary(op, a) => match (op, self.expr(a, locals)?) {
                (UnaryOp::Not, V::Bool(b)) => V::Bool(!b),
                (UnaryOp::Neg, V::Float(f)) => V::Float(-f),
                (UnaryOp::Neg, V::Int(i)) => {
                    let (least, greatest) = self.range(e.ty).unwrap();
                    if !(least..=greatest).contains(&-i) {
                        return Err(Exit::Trap(e.span));
                    }
                    V::Int(-i)
                }
                (op, v) => panic!("{op:?} {v:?}"),
            },
            ExprKind::Binary(op, a, b) => {
                let left = self.expr(a, locals)?;
                let right = self.expr(b, locals)?;
                self.binary(*op, a.ty, &left, &right, e.span)?
            }
            ExprKind::And(a, b) => {
                V::Bool(self.expr(a, locals)?.truth() && self.expr(b, locals)?.truth())
            }
            ExprKind::Or(a, b) => {
                V::Bool(self.expr(a, locals)?.truth() || self.expr(b, locals)?.truth())
            }
            ExprKind::Convert(c, a) => {
                let value = self.expr(a, locals)?;
                match (c, value) {
                    (Conversion::IntToInt | Conversion::Refine | Conversion::Retag, v) => v,
                    (Conversion::IntToFloat, V::Int(i)) => V::Float(i as f64),
                    (Conversion::Wrap, v) => V::Some(Box::new(v)),
                    (Conversion::ToString, V::Int(i)) => V::Str(i.to_string()),
                    (Conversion::ToString, V::Bool(b)) => V::Str(b.to_string()),
                    (Conversion::ToString, V::Float(f)) => V::Str(float_to_string(f)),
                    (Conversion::ToString, V::Str(s)) => V::Str(s),
                    (c, v) => panic!("{c:?} {v:?}"),
                }
            }
            ExprKind::Struct(parts) | ExprKind::Tuple(parts) => V::Parts(self.all(parts, locals)?),
            ExprKind::Field(a, i) => match self.expr(a, locals)? {
                V::Parts(parts) => parts[*i as usize].clone(),
                other => panic!("no fields in {other:?}"),
            },
            ExprKind::Variant(case, parts) => V::Variant(*case, self.all(parts, locals)?),
            ExprKind::None => V::None,
            ExprKind::Some(a) => V::Some(Box::new(self.expr(a, locals)?)),
            ExprKind::List(items) => V::List(self.all(items, locals)?),
            ExprKind::Concat(parts) => {
                let parts = self.all(parts, locals)?;
                V::Str(parts.iter().map(V::text).collect())
            }
            ExprKind::Call(f, _, args) => {
                let args = self.all(args, locals)?;
                self.call(*f, Vec::new(), args, e.span)?
            }
            ExprKind::CallMut(f, _, place, args) => {
                let path = self.path(place, locals)?;
                let args = self.all(args, locals)?;
                if let Some(watcher) = self.watcher {
                    watcher.read_place(place);
                }
                let this = self.target(place, &path, locals, e.span)?.clone();
                let all = std::iter::once(this).chain(args).collect();
                let (value, this) = self.call_with_self(*f, Vec::new(), all, e.span)?;
                *self.target(place, &path, locals, e.span)? = this.expect("a changed value");
                if let Some(watcher) = self.watcher {
                    watcher.changed(place);
                }
                value
            }
            ExprKind::CallValue(callee, args) => {
                let callee = self.expr(callee, locals)?;
                let args = self.all(args, locals)?;
                let V::Func(f, captures) = callee else {
                    panic!("not a function value")
                };
                self.call(f, captures, args, e.span)?
            }
            ExprKind::Closure(f, captures) => V::Func(*f, self.all(captures, locals)?),
            ExprKind::Block(stmts, value) => {
                let mut waiting = Vec::new();
                let result = self.block(stmts, value.as_deref(), locals, &mut waiting);
                if !matches!(result, Err(Exit::Trap(_) | Exit::TooLong)) {
                    for e in waiting.into_iter().rev() {
                        self.expr(e, locals)?;
                    }
                }
                result?
            }
            ExprKind::If(cond, then, or_else) => {
                if self.expr(cond, locals)?.truth() {
                    self.expr(then, locals)?
                } else if let Some(or_else) = or_else {
                    self.expr(or_else, locals)?
                } else {
                    V::Void
                }
            }
            ExprKind::Match(value, arms) => {
                let from = &**value;
                let value = self.expr(value, locals)?;
                for arm in arms {
                    if self.bind(&arm.pattern, &value, locals, Some(from))
                        && match &arm.guard {
                            Some(guard) => self.expr(guard, locals)?.truth(),
                            None => true,
                        }
                    {
                        return self.expr(&arm.body, locals);
                    }
                }
                panic!("no arm matches {value:?}")
            }
            ExprKind::CheckRefined(id, value) => {
                let value = self.expr(value, locals)?;
                let condition = self.program.refined[*id].condition;
                let holds = self.call(condition, Vec::new(), vec![value.clone()], e.span)?;
                if holds.truth() {
                    V::Some(Box::new(value))
                } else {
                    V::None
                }
            }
            ExprKind::Is(value, pattern) => {
                let from = &**value;
                let value = self.expr(value, locals)?;
                V::Bool(self.bind(pattern, &value, locals, Some(from)))
            }
            ExprKind::Try { value, wrap: None } => match self.expr(value, locals)? {
                V::Some(value) => *value,
                V::None => return Err(Exit::Return(V::None)),
                // `.ok` is the first case of a `Result`.
                V::Variant(0, mut parts) => parts.remove(0),
                error @ V::Variant(..) => return Err(Exit::Return(error)),
                other => panic!("{other:?}?"),
            },
            ExprKind::Panic(message) => {
                self.expr(message, locals)?;
                return Err(Exit::Trap(e.span));
            }
            other => panic!("can't evaluate {other:?}"),
        })
    }

    fn block<'e>(
        &mut self,
        stmts: &'e [Stmt],
        value: Option<&Expr>,
        locals: &mut Vec<Option<V>>,
        waiting: &mut Vec<&'e Expr>,
    ) -> Result {
        for s in stmts {
            match &s.kind {
                StmtKind::Defer(e) => waiting.push(e),
                _ => self.stmt(s, locals)?,
            }
        }
        value.map_or(Ok(V::Void), |value| self.expr(value, locals))
    }

    fn stmt(&mut self, s: &Stmt, locals: &mut Vec<Option<V>>) -> Result<()> {
        self.spend()?;
        if let Some(watcher) = self.watcher {
            watcher.begin_stmt(s);
        }
        let result = self.run_stmt(s, locals);
        if let Some(watcher) = self.watcher {
            watcher.end_stmt(s);
        }
        result
    }

    fn run_stmt(&mut self, s: &Stmt, locals: &mut Vec<Option<V>>) -> Result<()> {
        match &s.kind {
            StmtKind::Let(id, e) => {
                locals[id.index()] = Some(self.expr(e, locals)?);
                if let Some(watcher) = self.watcher {
                    watcher.set(&[*id], Some(e));
                }
            }
            StmtKind::LetPattern(p, e, or_else) => {
                let value = self.expr(e, locals)?;
                if !self.bind(p, &value, locals, Some(e)) {
                    self.expr(or_else.as_ref().expect("an else"), locals)?;
                    panic!("`else` must leave");
                }
            }
            StmtKind::Assign(place, e) => {
                let path = self.path(place, locals)?;
                let value = self.expr(e, locals)?;
                *self.target(place, &path, locals, s.span)? = value;
                if let Some(watcher) = self.watcher {
                    watcher.changed(place);
                }
            }
            StmtKind::AssignOp(op, place, e) => {
                let path = self.path(place, locals)?;
                if let Some(watcher) = self.watcher {
                    watcher.read_place(place);
                }
                let old = self.target(place, &path, locals, s.span)?.clone();
                let right = self.expr(e, locals)?;
                let new = self.binary(*op, place.ty, &old, &right, s.span);
                if let Some(watcher) = self.watcher {
                    watcher.update(s, new.as_ref().ok());
                    self.is_blamed |= new.is_err();
                }
                let new = new?;
                *self.target(place, &path, locals, s.span)? = new;
                if let Some(watcher) = self.watcher {
                    watcher.changed(place);
                }
            }
            StmtKind::Expr(e) => {
                self.expr(e, locals)?;
            }
            StmtKind::Return(e) => {
                let value = match e {
                    Some(e) => self.expr(e, locals)?,
                    None => V::Void,
                };
                return Err(Exit::Return(value));
            }
            StmtKind::Break => return Err(Exit::Break),
            StmtKind::Continue => return Err(Exit::Continue),
            StmtKind::While(cond, body) => {
                while self.expr(cond, locals)?.truth() {
                    if self.round(body, locals)? {
                        break;
                    }
                }
            }
            StmtKind::For {
                pattern,
                iter,
                body,
            } => {
                let from = match iter {
                    Iter::Value(e) => Some(e),
                    Iter::Range { .. } => None,
                };
                let items: Vec<V> = match iter {
                    Iter::Value(e) => match self.expr(e, locals)? {
                        V::List(items) => items,
                        other => panic!("can't go through {other:?}"),
                    },
                    Iter::Range {
                        start,
                        end,
                        exclusive,
                    } => {
                        let start = self.expr(start, locals)?.int();
                        let end = self.expr(end, locals)?.int() + i64::from(!exclusive);
                        if end - start > 1000 {
                            return Err(Exit::TooLong);
                        }
                        (start..end).map(V::Int).collect()
                    }
                };
                for item in items {
                    assert!(self.bind(pattern, &item, locals, from));
                    if self.round(body, locals)? {
                        break;
                    }
                }
            }
            StmtKind::Defer(_) | StmtKind::Expect(_) => panic!("can't run {s:?} here"),
        }
        Ok(())
    }

    /// Runs the body of a loop. True after `break`.
    fn round(&mut self, body: &Expr, locals: &mut Vec<Option<V>>) -> Result<bool> {
        match self.expr(body, locals) {
            Ok(_) | Err(Exit::Continue) => Ok(false),
            Err(Exit::Break) => Ok(true),
            Err(other) => Err(other),
        }
    }

    fn path(&mut self, place: &Place, locals: &mut Vec<Option<V>>) -> Result<Vec<V>> {
        let mut path = Vec::new();
        for step in &place.path {
            path.push(match step {
                PlaceStep::Field(i) => V::Int(i64::from(*i)),
                PlaceStep::Index(e) => self.expr(e, locals)?,
                PlaceStep::Key(_) => panic!("maps aren't tested"),
            });
        }
        Ok(path)
    }

    fn target<'l>(
        &'l mut self,
        place: &Place,
        path: &[V],
        locals: &'l mut [Option<V>],
        at: Span,
    ) -> Result<&'l mut V> {
        let mut value = match place.root {
            PlaceRoot::Local(id) => locals[id.index()].as_mut().expect("a local that is set"),
            PlaceRoot::Cell(id) => self.cells[id.index()].as_mut().expect("a state cell"),
        };
        for (step, kind) in path.iter().zip(&place.path) {
            let i = usize::try_from(step.int()).unwrap_or(usize::MAX);
            if let (PlaceStep::Index(e), V::List(items), Some(watcher)) =
                (kind, &*value, self.watcher)
            {
                watcher.index(e, i < items.len());
                self.is_blamed |= i >= items.len();
            }
            value = match value {
                V::Parts(items) | V::List(items) => items.get_mut(i).ok_or(Exit::Trap(at))?,
                other => panic!("no path into {other:?}"),
            };
        }
        Ok(value)
    }
}

fn constant(c: &Const) -> V {
    match c {
        Const::Bool(b) => V::Bool(*b),
        Const::Int(i) => V::Int(*i as i64),
        Const::Float(f) => V::Float(*f),
        Const::Str(s) => V::Str(s.to_string()),
        Const::Void => V::Void,
        other => panic!("{other:?} isn't tested"),
    }
}

fn each_name(p: &Pattern, out: &mut Vec<LocalId>) {
    match p {
        Pattern::Bind(PatternVar::Local(id)) => out.push(*id),
        Pattern::Some(p) => each_name(p, out),
        Pattern::Variant(_, ps) | Pattern::Tuple(ps) => ps.iter().for_each(|p| each_name(p, out)),
        // All of them have the same names.
        Pattern::Or(ps) => ps.iter().take(1).for_each(|p| each_name(p, out)),
        _ => {}
    }
}

fn matches(p: &Pattern, v: &V, locals: &mut Vec<Option<V>>, cells: &mut Vec<Option<V>>) -> bool {
    match (p, v) {
        (Pattern::Any, _) => true,
        (Pattern::Bind(PatternVar::Local(id)), v) => {
            locals[id.index()] = Some(v.clone());
            true
        }
        (Pattern::Bind(PatternVar::Cell(id)), v) => {
            cells[id.index()] = Some(v.clone());
            true
        }
        (Pattern::Const(c), v) => v.equals(&constant(c)),
        (Pattern::Range(a, b, exclusive), V::Int(i)) => {
            let (a, b) = (constant(a).int(), constant(b).int());
            a <= *i && (*i < b || (*i == b && !exclusive))
        }
        (Pattern::Variant(case, ps), V::Variant(actual, vs)) => {
            case == actual && ps.iter().zip(vs).all(|(p, v)| matches(p, v, locals, cells))
        }
        (Pattern::None, V::None) => true,
        (Pattern::None, V::Some(_)) | (Pattern::Some(_), V::None) => false,
        (Pattern::Some(p), V::Some(v)) => matches(p, v, locals, cells),
        (Pattern::Tuple(ps), V::Parts(vs)) => {
            ps.iter().zip(vs).all(|(p, v)| matches(p, v, locals, cells))
        }
        (Pattern::Or(ps), v) => ps.iter().any(|p| matches(p, v, locals, cells)),
        _ => panic!("{p:?} against {v:?}"),
    }
}
