//! Values of tokens, as far as they can be known without running the program: enough to show their colors.

use std::collections::HashMap;
use std::rc::Rc;

use mosaic_base::{FileId, Span, Symbol};
use mosaic_check::Project;
use mosaic_ir::const_intrinsics::color;
use mosaic_syntax::ast::{
    Arg, ArgKind, BinaryOp, Block, ConditionPart, Expr, ExprKind, Func, FuncBody, If, ItemKind,
    NumberValue, PatternKind, Stmt, StmtKind, Theme, ThemeEntry, UnaryOp, Unit,
};

/// Calls inside of calls, and tokens that are made from others, end somewhere.
const DEEPEST: usize = 40;

/// A theme with all that it extends.
pub struct Look<'a> {
    tokens: HashMap<(Symbol, Symbol), &'a Expr>,
    /// Groups with their tokens, as they are declared.
    names: Vec<(Symbol, Symbol)>,
    funcs: HashMap<Symbol, &'a Func>,
}

#[derive(Clone, PartialEq, Debug)]
enum Value {
    Number(f64),
    Bool(bool),
    Color(u32),
    Numbers(Rc<[f64]>),
    Colors(Rc<[u32]>),
}

/// How a statement ends.
enum After {
    Next,
    Return(Value),
}

type Names = HashMap<Symbol, Value>;

impl<'a> Look<'a> {
    /// The theme that an app in the project uses, which is `Plain` if it names none. Without an app it is `Base`, which most apps extend.
    pub fn of(project: &'a Project) -> Self {
        Self::with(project, None)
    }

    /// The same for the theme with this name, whichever the app uses.
    pub fn with(project: &'a Project, theme: Option<Symbol>) -> Self {
        let mut themes: HashMap<Symbol, (&'a Theme, FileId)> = HashMap::new();
        let (plain, base) = (Symbol::new("Plain"), Symbol::new("Base"));
        let mut used = None;
        for file in project.files() {
            for item in &project.parsed(file).module.items {
                match &item.kind {
                    ItemKind::Theme(theme) => {
                        themes.entry(theme.name.name).or_insert((theme, file));
                    }
                    ItemKind::App(app) => {
                        let theme = app.settings.iter().find(|(name, _)| name.name == "theme");
                        used = Some(match theme.map(|(_, value)| &value.kind) {
                            None => plain,
                            Some(ExprKind::Name(name)) => *name,
                            Some(_) => base,
                        });
                    }
                    _ => {}
                }
            }
        }
        let mut chain = Vec::new();
        let mut next = Some(theme.or(used).unwrap_or(base));
        while let Some(&(theme, file)) = next.and_then(|name| themes.get(&name)) {
            // A theme that extends itself is a mistake that others tell.
            if chain.len() > themes.len() {
                break;
            }
            chain.push((theme, file));
            next = match &theme.base {
                Some(path) => path.parts.last().map(|name| name.name),
                None => (theme.name.name != plain).then_some(plain),
            };
        }
        let mut look = Self {
            tokens: HashMap::new(),
            names: Vec::new(),
            funcs: HashMap::new(),
        };
        for (theme, file) in chain.into_iter().rev() {
            // Functions of a theme can call those beside it. `call` itself knows those without a body, and the `rgb` of the library.
            for item in &project.parsed(file).module.items {
                if let ItemKind::Func(func) = &item.kind
                    && func.body.is_some()
                    && !(func.name.name == "rgb" && project.is_std(file))
                {
                    look.funcs.entry(func.name.name).or_insert(func);
                }
            }
            for entry in &theme.entries {
                match entry {
                    ThemeEntry::Func(func) => {
                        look.funcs.insert(func.name.name, func);
                    }
                    ThemeEntry::Group(group, entries) => {
                        for entry in entries {
                            if let ThemeEntry::Token(token) = entry {
                                let key = (group.name, token.name.name);
                                if look.tokens.insert(key, &token.value).is_none() {
                                    look.names.push(key);
                                }
                            }
                        }
                    }
                    ThemeEntry::Token(_) | ThemeEntry::Use(..) => {}
                }
            }
        }
        look
    }

    /// All tokens with their groups, as they are declared, those of the library first.
    pub fn tokens(&self) -> impl Iterator<Item = (Symbol, Symbol)> + '_ {
        self.names.iter().copied()
    }

    /// Where the value of a token is.
    pub fn value_span(&self, group: Symbol, name: Symbol) -> Option<Span> {
        self.tokens.get(&(group, name)).map(|value| value.span)
    }

    /// The color of a token such as `color.accent`.
    pub fn color(&self, group: Symbol, name: Symbol) -> Option<u32> {
        let value = self.tokens.get(&(group, name))?;
        match self.value(value, &Names::new(), 0)? {
            Value::Color(color) => Some(color),
            _ => None,
        }
    }

    fn value(&self, e: &Expr, names: &Names, depth: usize) -> Option<Value> {
        if depth > DEEPEST {
            return None;
        }
        let of = |e: &Expr| self.value(e, names, depth + 1);
        Some(match &e.kind {
            ExprKind::Number(number) => {
                let value = match number.value {
                    NumberValue::Int(n) => n as f64,
                    NumberValue::Float(n) => n,
                };
                Value::Number(match number.unit {
                    Some(Unit::Percent) => value / 100.0,
                    _ => value,
                })
            }
            ExprKind::Bool(value) => Value::Bool(*value),
            ExprKind::Color(color) => Value::Color(*color),
            // The type isn't known here, but only colors are asked for.
            ExprKind::Implied(name) => constant(name.name)?,
            ExprKind::Paren(e) => of(e)?,
            ExprKind::Name(name) => names.get(name)?.clone(),
            ExprKind::List(items) => {
                let items: Vec<Value> = items.iter().map(of).collect::<Option<_>>()?;
                let number = |item: &Value| match item {
                    Value::Number(n) => Some(*n),
                    _ => None,
                };
                let color = |item: &Value| match item {
                    Value::Color(color) => Some(*color),
                    _ => None,
                };
                match items.iter().map(number).collect() {
                    Some(numbers) => Value::Numbers(numbers),
                    None => Value::Colors(items.iter().map(color).collect::<Option<_>>()?),
                }
            }
            ExprKind::Index(list, at) => match (of(list)?, of(at)?) {
                (Value::Numbers(list), Value::Number(at)) => Value::Number(*list.get(at as usize)?),
                _ => return None,
            },
            ExprKind::Member { object, name, .. } => match &object.kind {
                ExprKind::Name(group) if !names.contains_key(group) => {
                    if group.as_str() == "Color" {
                        return constant(name.name);
                    }
                    let value = self.tokens.get(&(*group, name.name))?;
                    self.value(value, &Names::new(), depth + 1)?
                }
                _ => match (of(object)?, name.name.as_str()) {
                    (Value::Color(color), "lightness") => Value::Number(color::lightness(color)),
                    (Value::Color(color), "chroma") => Value::Number(color::chroma(color)),
                    (Value::Color(color), "hue") => Value::Number(color::hue(color)),
                    _ => return None,
                },
            },
            ExprKind::Unary(op, e) => match (op, of(e)?) {
                (UnaryOp::Not, Value::Bool(b)) => Value::Bool(!b),
                (UnaryOp::Neg, Value::Number(n)) => Value::Number(-n),
                _ => return None,
            },
            ExprKind::Binary(op, a, b) => binary(*op, of(a)?, of(b)?)?,
            ExprKind::If(it) => {
                let branch = match self.branch(it, names, depth + 1)? {
                    true => &it.then,
                    false => it.or_else.as_ref()?,
                };
                self.block(branch, names, depth + 1)?
            }
            ExprKind::Block(block) => self.block(block, names, depth + 1)?,
            ExprKind::Call(call) => {
                let args = call.args.as_deref().unwrap_or_default();
                match &call.callee.kind {
                    ExprKind::Name(name) => self.call(*name, args, names, depth + 1)?,
                    ExprKind::Member { object, name, .. } => match of(object)? {
                        Value::Color(on) => {
                            self.method(on, name.name.as_str(), args, names, depth + 1)?
                        }
                        Value::Number(on) => {
                            self.of_number(on, name.name.as_str(), args, names, depth + 1)?
                        }
                        Value::Colors(on) => {
                            self.of_colors(&on, name.name.as_str(), args, names, depth + 1)?
                        }
                        _ => return None,
                    },
                    _ => return None,
                }
            }
            _ => return None,
        })
    }

    fn block(&self, block: &Block, names: &Names, depth: usize) -> Option<Value> {
        let mut names = names.clone();
        let (last, before) = block.stmts.split_last()?;
        if let After::Return(value) = self.run(before, &mut names, depth)? {
            return Some(value);
        }
        if let StmtKind::Expr(value) = &last.kind {
            return self.value(value, &names, depth);
        }
        match self.run(std::slice::from_ref(last), &mut names, depth)? {
            After::Return(value) => Some(value),
            After::Next => None,
        }
    }

    /// Runs the forms of statements that functions of themes have.
    fn run(&self, stmts: &[Stmt], names: &mut Names, depth: usize) -> Option<After> {
        if depth > DEEPEST {
            return None;
        }
        for stmt in stmts {
            let after = match &stmt.kind {
                StmtKind::Let { pattern, value, .. } => {
                    let PatternKind::Name(name) = pattern.kind else {
                        return None;
                    };
                    let value = self.value(value, names, depth)?;
                    names.insert(name, value);
                    After::Next
                }
                StmtKind::Assign { target, op, value } => {
                    let ExprKind::Name(name) = target.kind else {
                        return None;
                    };
                    let mut value = self.value(value, names, depth)?;
                    if let Some(op) = op {
                        value = binary(*op, names.get(&name)?.clone(), value)?;
                    }
                    *names.get_mut(&name)? = value;
                    After::Next
                }
                StmtKind::Return(Some(value)) => After::Return(self.value(value, names, depth)?),
                StmtKind::Expr(e) => {
                    let ExprKind::If(it) = &e.kind else {
                        return None;
                    };
                    match (self.branch(it, names, depth)?, &it.or_else) {
                        (true, _) => self.run(&it.then.stmts, names, depth + 1)?,
                        (false, Some(block)) => self.run(&block.stmts, names, depth + 1)?,
                        (false, None) => After::Next,
                    }
                }
                StmtKind::For {
                    pattern,
                    iter,
                    body,
                    ..
                } => {
                    let PatternKind::Name(name) = pattern.kind else {
                        return None;
                    };
                    let mut after = After::Next;
                    for item in self.items(iter, names, depth)? {
                        names.insert(name, Value::Number(item));
                        after = self.run(&body.stmts, names, depth + 1)?;
                        if matches!(after, After::Return(_)) {
                            break;
                        }
                    }
                    after
                }
                _ => return None,
            };
            if matches!(after, After::Return(_)) {
                return Some(after);
            }
        }
        Some(After::Next)
    }

    /// Whether the condition of an `if` holds.
    fn branch(&self, it: &If, names: &Names, depth: usize) -> Option<bool> {
        let [ConditionPart::Expr(cond)] = it.cond.parts.as_slice() else {
            return None;
        };
        match self.value(cond, names, depth)? {
            Value::Bool(is_true) => Some(is_true),
            _ => None,
        }
    }

    /// What a `for` goes through: the numbers of a short range or of a list.
    fn items(&self, iter: &Expr, names: &Names, depth: usize) -> Option<Vec<f64>> {
        let ExprKind::Range {
            exclusive,
            start,
            end,
        } = &iter.kind
        else {
            return match self.value(iter, names, depth)? {
                Value::Numbers(numbers) => Some(numbers.to_vec()),
                _ => None,
            };
        };
        let bound = |e: &Expr| match self.value(e, names, depth)? {
            Value::Number(n) => Some(n as i64),
            _ => None,
        };
        let (start, end) = (bound(start)?, bound(end)? + i64::from(!exclusive));
        let is_short = end.checked_sub(start)? <= 1000;
        is_short.then(|| (start..end).map(|i| i as f64).collect())
    }

    fn call(&self, name: Symbol, args: &[Arg], names: &Names, depth: usize) -> Option<Value> {
        let number = |params: &[&str], i: usize| match self.arg(args, params, i, names, depth)? {
            Value::Number(n) => Some(n),
            _ => None,
        };
        if let Some(func) = self.funcs.get(&name) {
            let params: Vec<&str> = func.params.iter().map(|p| p.name.name.as_str()).collect();
            let mut inside = Names::new();
            for (i, param) in func.params.iter().enumerate() {
                let value = self.arg(args, &params, i, names, depth).or_else(|| {
                    let default = param.default.as_ref()?;
                    self.value(default, &Names::new(), depth)
                })?;
                inside.insert(param.name.name, value);
            }
            return match func.body.as_ref()? {
                FuncBody::Expr(e) => self.value(e, &inside, depth),
                FuncBody::Block(block) => self.block(block, &inside, depth),
            };
        }
        match name.as_str() {
            "oklch" => {
                let params = ["lightness", "chroma", "hue", "alpha"];
                let [l, c, h] = [0, 1, 2].map(|i| number(&params, i));
                let alpha = number(&params, 3).unwrap_or(1.0);
                Some(Value::Color(color::oklch(l?, c?, h?, alpha)))
            }
            "rgb" => {
                let params = ["red", "green", "blue", "alpha"];
                let [r, g, b] = [0, 1, 2].map(|i| number(&params, i));
                let alpha = number(&params, 3).unwrap_or(1.0) * 255.0;
                let [r, g, b, a] = [r?, g?, b?, alpha].map(|n| n.round() as i32);
                Some(Value::Color(color::color_from_channels(r, g, b, a)))
            }
            // Conversions change nothing here.
            "float" => number(&["value"], 0).map(Value::Number),
            _ => None,
        }
    }

    /// A function of a number.
    fn of_number(
        &self,
        on: f64,
        name: &str,
        args: &[Arg],
        names: &Names,
        depth: usize,
    ) -> Option<Value> {
        let number = |params: &[&str], i: usize| match self.arg(args, params, i, names, depth)? {
            Value::Number(n) => Some(n),
            _ => None,
        };
        Some(Value::Number(match name {
            "abs" => on.abs(),
            "rounded" => on.round(),
            "clamp" => {
                let params = ["low", "high"];
                on.min(number(&params, 1)?).max(number(&params, 0)?)
            }
            _ => return None,
        }))
    }

    /// A function of a list of colors.
    fn of_colors(
        &self,
        on: &[u32],
        name: &str,
        args: &[Arg],
        names: &Names,
        depth: usize,
    ) -> Option<Value> {
        let found = match name {
            "concat" => {
                let Value::Colors(other) = self.arg(args, &["other"], 0, names, depth)? else {
                    return None;
                };
                [on, &*other].concat()
            }
            "map" => {
                let [arg] = args else { return None };
                let ArgKind::Value { value, .. } = &arg.kind else {
                    return None;
                };
                let ExprKind::Lambda(change) = &value.kind else {
                    return None;
                };
                let [param] = change.params.as_slice() else {
                    return None;
                };
                let mut inside = names.clone();
                let of = |color: &u32| {
                    inside.insert(param.name.name, Value::Color(*color));
                    match self.value(&change.body, &inside, depth)? {
                        Value::Color(color) => Some(color),
                        _ => None,
                    }
                };
                on.iter().map(of).collect::<Option<_>>()?
            }
            _ => return None,
        };
        Some(Value::Colors(found.into()))
    }

    fn method(
        &self,
        on: u32,
        name: &str,
        args: &[Arg],
        names: &Names,
        depth: usize,
    ) -> Option<Value> {
        let number = |params: &[&str], i: usize| match self.arg(args, params, i, names, depth)? {
            Value::Number(n) => Some(n),
            _ => None,
        };
        let faded = |color: u32, opacity: f64| {
            let alpha = (f64::from(color & 0xff) * opacity)
                .round()
                .clamp(0.0, 255.0);
            color & 0xffff_ff00 | alpha as u32
        };
        let lighter = |amount: f64| {
            let lightness = (color::lightness(on) + amount).clamp(0.0, 1.0);
            let opaque = color::oklch(lightness, color::chroma(on), color::hue(on), 1.0);
            faded(opaque, f64::from(on & 0xff) / 255.0)
        };
        if name == "contrast" {
            let Value::Color(other) = self.arg(args, &["other"], 0, names, depth)? else {
                return None;
            };
            return Some(Value::Number(color::contrast(on, other)));
        }
        let found = match name {
            "lighter" => lighter(number(&["amount"], 0)?),
            "darker" => lighter(-number(&["amount"], 0)?),
            "faded" => faded(on, number(&["opacity"], 0)?),
            "readable_on" => {
                let params = ["behind", "least"];
                let Value::Colors(behind) = self.arg(args, &params, 0, names, depth)? else {
                    return None;
                };
                let least = number(&params, 1).unwrap_or(4.5);
                let worst = |front: u32| {
                    let contrasts = behind.iter().map(|back| color::contrast(*back, front));
                    contrasts.fold(21.0, f64::min)
                };
                let steps = (1..100).map(|step| f64::from(step) / 100.0);
                let mut near = std::iter::once(on)
                    .chain(steps.flat_map(|step| [lighter(-step), lighter(step)]));
                near.find(|color| worst(*color) >= least)
                    .unwrap_or_else(|| match worst(0x0000_00ff) > worst(0xffff_ffff) {
                        true => 0x0000_00ff,
                        false => 0xffff_ffff,
                    })
            }
            "readable" => {
                let candidates = [0xffff_ffff, 0x0b0c_0eff];
                let mut good = candidates.into_iter();
                let good = good.find(|text| color::contrast(on, *text) >= 4.5);
                good.unwrap_or(0x0000_00ff)
            }
            "mix" | "covered" => {
                let params = if name == "mix" {
                    &["other", "amount"][..]
                } else {
                    &["top"]
                };
                let Value::Color(other) = self.arg(args, params, 0, names, depth)? else {
                    return None;
                };
                match name {
                    "mix" => color::mix(on, other, number(params, 1).unwrap_or(0.5)),
                    _ => color::covered(on, other),
                }
            }
            _ => return None,
        };
        Some(Value::Color(found))
    }

    /// The value of a parameter of a call.
    fn arg(
        &self,
        args: &[Arg],
        params: &[&str],
        at: usize,
        names: &Names,
        depth: usize,
    ) -> Option<Value> {
        let found = args
            .iter()
            .enumerate()
            .find_map(|(i, arg)| match &arg.kind {
                ArgKind::Value {
                    name: Some(name),
                    value,
                    ..
                } if name.name == params[at] => Some(value),
                ArgKind::Value {
                    name: None, value, ..
                } if i == at => Some(value),
                _ => None,
            });
        self.value(found?, names, depth)
    }
}

/// The colors that the type itself has.
fn constant(name: Symbol) -> Option<Value> {
    Some(Value::Color(match name.as_str() {
        "white" => 0xffff_ffff,
        "black" => 0x0000_00ff,
        "clear" => 0,
        _ => return None,
    }))
}

fn binary(op: BinaryOp, a: Value, b: Value) -> Option<Value> {
    Some(match (op, a, b) {
        (BinaryOp::Eq, a, b) => Value::Bool(a == b),
        (BinaryOp::Ne, a, b) => Value::Bool(a != b),
        (BinaryOp::And, Value::Bool(a), Value::Bool(b)) => Value::Bool(a && b),
        (BinaryOp::Or, Value::Bool(a), Value::Bool(b)) => Value::Bool(a || b),
        (op, Value::Number(a), Value::Number(b)) => match op {
            BinaryOp::Add => Value::Number(a + b),
            BinaryOp::Sub => Value::Number(a - b),
            BinaryOp::Mul => Value::Number(a * b),
            BinaryOp::Div => Value::Number(a / b),
            BinaryOp::Rem => Value::Number(a % b),
            BinaryOp::Lt => Value::Bool(a < b),
            BinaryOp::Gt => Value::Bool(a > b),
            BinaryOp::Le => Value::Bool(a <= b),
            BinaryOp::Ge => Value::Bool(a >= b),
            _ => return None,
        },
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use mosaic_ir::const_intrinsics::color::color_hex;
    use mosaic_ir::{Const, ExprKind};

    use super::*;

    #[test]
    fn every_color_of_the_library_is_known() {
        let project = Project::new();
        let look = Look::of(&project);
        let colors: Vec<_> = look.tokens().filter(|(g, _)| *g == "color").collect();
        assert!(colors.len() > 30);
        for (group, name) in colors {
            assert!(look.color(group, name).is_some(), "color.{name}");
        }
    }

    /// What is worked out here from the text is what the checker computes.
    #[test]
    fn colors_are_those_of_the_checker() {
        for theme in [
            "import std.ui.{Base}",
            "theme T: Base { look { dark = true, vividness = 0.1 } }\nimport std.ui.{Base}",
            "theme T: Base { color { accent = #0a5f7a } }\nimport std.ui.{Base}",
            "theme T: Base { look { dark = true } color { accent = #8a8a8a } }\nimport std.ui.{Base}",
        ] {
            let name = if theme.starts_with("theme") {
                "T"
            } else {
                "Base"
            };
            let project = Project::single("a.mos", format!("{theme}\napp A {{ theme = {name} }}"));
            let program = mosaic_check::check(&project).program;
            let mut themes = program.themes.iter_enumerated();
            let (id, _) = themes.find(|(_, theme)| theme.name == name).unwrap();
            let look = Look::of(&project);
            let mut count = 0;
            for entry in mosaic_check::token_values(&program, &[id]) {
                let value = entry.values[0].value.as_ref().map(|value| &value.kind);
                let Some(ExprKind::Const(Const::Color(right))) = value else {
                    continue;
                };
                let (group, name) = entry.name.as_str().split_once('.').unwrap();
                let found = look.color(Symbol::new(group), Symbol::new(name));
                let found = found.map(color_hex);
                assert_eq!(
                    found,
                    Some(color_hex(*right)),
                    "{} in `{theme}`",
                    entry.name
                );
                count += 1;
            }
            assert!(count > 30, "{count}");
        }
    }

    #[test]
    fn themes_extend_each_other() {
        let text = "theme Night: Red { look { dark = true } color { other: Color = shade() } }\n\
                    theme Red: Base { look { hue = 25.0 } color { danger = rgb(1, 2, 3).faded(50%), own: Color = #abc } func shade() -> Color = grey(3) }\n\
                    func grey(part: int) -> Color = rgb(part, part, part)\n\
                    app A { theme = Night }\nimport std.style.{rgb}\nimport std.ui.{Base}";
        let project = Project::single("a.mos", text);
        let look = Look::of(&project);
        let of = |name: &str| {
            look.color(Symbol::new("color"), Symbol::new(name))
                .map(color_hex)
        };
        assert_eq!(of("danger").as_deref(), Some("#01020380"));
        assert_eq!(of("own").as_deref(), Some("#aabbcc"));
        assert_eq!(of("other").as_deref(), Some("#030303"));
        let surface = look
            .color(Symbol::new("color"), Symbol::new("surface"))
            .unwrap();
        assert!(color::lightness(surface) < 0.2);
    }
}
