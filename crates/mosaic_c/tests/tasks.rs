//! Async functions do the same in C as in the interpreter: what they print, in which order, how they stop, and what still happens when they are
//! cancelled at some moment. Programs are random, and everything that waits also holds values that are counted.

mod common;

use std::any::Any;
use std::fmt::Write;
use std::rc::Rc;

use common::{End, Ran, difference, keep_source, run_until, setting, ways};
use mosaic_base::{SourceMap, Span};
use mosaic_check::Project;
use mosaic_fuzz::rng::Rng;
use mosaic_interp::platform::Memory;
use mosaic_interp::{Options, Runtime};
use mosaic_ir::mono::{MonoOptions, mono_with};
use mosaic_ir::opt::{OptOptions, opt};
use mosaic_ir::{CompId, Const, Expr, ExprKind, FuncId, Optimize, Program};

/// Functions of one program, each of which can call those before it.
const FUNCS: usize = 12;
/// When they are cancelled, in half milliseconds, so that nothing else is due then.
const TIMES: [f64; 4] = [0.5, 1.5, 3.5, 6.5];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum T {
    Int,
    Text,
    Texts,
    Item,
    Maybe,
    Result,
    Nothing,
}

impl T {
    const VALUES: [Self; 5] = [Self::Int, Self::Text, Self::Texts, Self::Item, Self::Maybe];

    fn name(self) -> &'static str {
        match self {
            Self::Int => "int",
            Self::Text => "string",
            Self::Texts => "List<string>",
            Self::Item => "Item",
            Self::Maybe => "string?",
            Self::Result => "Result<Item, string>",
            Self::Nothing => "void",
        }
    }
}

struct Signature {
    params: Vec<T>,
    ret: T,
}

struct Local {
    name: String,
    ty: T,
    is_var: bool,
}

/// Writes async functions.
struct Make {
    rng: Rng,
    funcs: Vec<Signature>,
    locals: Vec<Local>,
    names: u32,
    ret: T,
    loops: u32,
    /// Inside of a lambda, which can't change what it captures.
    is_lambda: bool,
    /// How many values around this one wait.
    depth: u32,
}

impl Make {
    fn below(&mut self, n: usize) -> usize {
        self.rng.below(n)
    }
    fn name(&mut self, start: &str) -> String {
        self.names += 1;
        // The struct of a task has a field with this name.
        if start == "v" && self.locals.iter().all(|l| l.name != "result") {
            return "result".to_owned();
        }
        format!("{start}{}", self.names)
    }

    fn local(&mut self, ty: T) -> Option<String> {
        let all: Vec<&str> = self
            .locals
            .iter()
            .filter(|l| l.ty == ty)
            .map(|l| l.name.as_str())
            .collect();
        if all.is_empty() {
            None
        } else {
            Some(all[self.rng.below(all.len())].to_owned())
        }
    }

    /// A value whose parts can wait.
    fn value(&mut self, ty: T) -> String {
        if self.depth < 2 && self.below(12) == 0 {
            self.depth += 1;
            let value = self.argument(ty);
            self.depth -= 1;
            return value;
        }
        if self.below(3) > 0
            && let Some(name) = self.local(ty)
        {
            return name;
        }
        match (ty, self.below(4)) {
            (T::Int, 0) => match self.local(T::Texts) {
                Some(xs) => format!("{xs}.count"),
                None => "2".into(),
            },
            (T::Int, 1) => format!("({} + {})", self.value(T::Int), self.below(5)),
            (T::Int, 2) => match self.local(T::Item) {
                Some(item) => format!("{item}.n"),
                None => "3".into(),
            },
            (T::Int, _) => self.below(4).to_string(),
            (T::Text, 0) => format!("\"<${{{}}}>\"", self.value(T::Int)),
            (T::Text, 1) => match self.local(T::Item) {
                Some(item) => format!("{item}.name"),
                None => "\"é\"".into(),
            },
            (T::Text, 2) => format!("({} ?? \"-\")", self.value(T::Maybe)),
            (T::Text, _) => {
                ["\"a\"", "\"bc\"", "\"a longer text than others\""][self.below(3)].into()
            }
            (T::Texts, 0) => match self.local(T::Item) {
                Some(item) => format!("{item}.tags"),
                None => "[\"x\"]".into(),
            },
            (T::Texts, _) => format!("[{}, {}]", self.value(T::Text), self.value(T::Text)),
            (T::Item, _) => format!(
                "Item({}, {}, {})",
                self.value(T::Text),
                self.value(T::Int),
                self.value(T::Texts)
            ),
            (T::Maybe, 0) => {
                let (list, index) = (self.value(T::Texts), self.value(T::Int));
                format!("{list}.get({index})")
            }
            (T::Maybe, 1) => "maybe(false)".into(),
            (T::Maybe, _) => "maybe(true)".into(),
            (T::Result, 0) => format!(".error({})", self.value(T::Text)),
            (T::Result, _) => format!(".ok({})", self.value(T::Item)),
            (T::Nothing, _) => String::new(),
        }
    }

    /// A value as text.
    fn text(name: &str, ty: T) -> String {
        match ty {
            T::Int | T::Text => format!("${{{name}}}"),
            T::Texts => format!("${{{name}.join(\"+\")}}"),
            T::Item => format!("${{{name}.name}}/${{{name}.n}}/${{{name}.tags.join(\"+\")}}"),
            T::Maybe => format!("${{{name} ?? \"none\"}}"),
            T::Result => format!("${{told({name})}}"),
            T::Nothing => String::new(),
        }
    }

    /// `f3(1, "a")`, and what it gives.
    fn call(&mut self) -> (String, T) {
        if self.funcs.is_empty() || self.below(5) == 0 {
            let (time, name) = (self.below(4), self.argument(T::Text));
            return (format!("later({time}, {name})"), T::Text);
        }
        let func = self.below(self.funcs.len());
        self.call_of(func)
    }

    fn call_of(&mut self, func: usize) -> (String, T) {
        let (params, ret) = (self.funcs[func].params.clone(), self.funcs[func].ret);
        let args: Vec<String> = params.into_iter().map(|ty| self.argument(ty)).collect();
        (format!("f{func}({})", args.join(", ")), ret)
    }

    /// A value, which sometimes has to be waited for.
    fn argument(&mut self, ty: T) -> String {
        let all: Vec<usize> = (0..self.funcs.len())
            .filter(|f| self.funcs[*f].ret == ty)
            .collect();
        if self.below(6) > 0 || all.is_empty() {
            return self.value(ty);
        }
        let func = all[self.below(all.len())];
        let (call, _) = self.call_of(func);
        if self.below(3) > 0 {
            return format!("(await {call})");
        }
        let (a, b, value) = (self.value(T::Int), self.value(T::Int), self.value(ty));
        format!("(if {a} < {b} {{ await {call} }} else {{ {value} }})")
    }

    fn declare(&mut self, name: String, ty: T, is_var: bool) {
        if ty != T::Nothing {
            self.locals.push(Local { name, ty, is_var });
        }
    }

    fn print(&mut self, out: &mut String) {
        let (name, mut text) = (self.name("p"), String::new());
        for _ in 0..self.below(3) {
            let ty = T::VALUES[self.below(5)];
            if let Some(local) = self.local(ty) {
                _ = write!(text, " {}", Self::text(&local, ty));
            }
        }
        _ = writeln!(out, "print(\"{name}{text}\")");
    }

    fn block(&mut self, out: &mut String, size: usize) {
        let before = self.locals.len();
        for _ in 0..size {
            self.statement(out, size);
        }
        self.locals.truncate(before);
    }

    fn statement(&mut self, out: &mut String, size: usize) {
        match self.below(17) {
            0 | 1 => self.print(out),
            2 => _ = writeln!(out, "await clock.sleep({} * 1ms)", self.below(4)),
            3..=5 => {
                let (call, ty) = self.call();
                let name = self.name("v");
                match ty {
                    T::Nothing => _ = writeln!(out, "await {call}"),
                    // `try` leaves when it is an error.
                    T::Result if self.ret == T::Result && !self.is_lambda && self.below(2) == 0 => {
                        _ = writeln!(out, "let {name} = (await {call})?");
                        self.declare(name, T::Item, false);
                        return;
                    }
                    _ => _ = writeln!(out, "let {name} = await {call}"),
                }
                self.declare(name, ty, false);
            }
            6 => {
                let count = 2 + self.below(2);
                let calls: Vec<(String, T)> = (0..count)
                    .map(|_| self.call())
                    .filter(|c| c.1 != T::Nothing)
                    .collect();
                if calls.len() < 2 {
                    return self.print(out);
                }
                let names: Vec<String> = calls.iter().map(|_| self.name("w")).collect();
                let texts: Vec<&str> = calls.iter().map(|c| c.0.as_str()).collect();
                _ = writeln!(
                    out,
                    "let ({}) = await ({})",
                    names.join(", "),
                    texts.join(", ")
                );
                for (name, (_, ty)) in names.into_iter().zip(&calls) {
                    self.declare(name, *ty, false);
                }
            }
            7 | 8 => {
                let ty = T::VALUES[self.below(5)];
                let (name, value) = (self.name("x"), self.value(ty));
                _ = writeln!(out, "var {name}: {} = {value}", ty.name());
                self.declare(name, ty, true);
            }
            9 | 10 if !self.is_lambda => {
                let ty = T::VALUES[self.below(5)];
                let vars: Vec<String> = self
                    .locals
                    .iter()
                    .filter(|l| l.ty == ty && l.is_var)
                    .map(|l| l.name.clone())
                    .collect();
                let Some(name) = vars.first() else {
                    return self.print(out);
                };
                match ty {
                    T::Texts if self.below(2) == 0 => {
                        let value = self.value(T::Text);
                        _ = writeln!(out, "{name}.push({value})");
                    }
                    T::Item if self.below(2) == 0 => {
                        let value = self.value(T::Text);
                        _ = writeln!(out, "{name}.name = {value}");
                    }
                    _ => {
                        let value = self.value(ty);
                        let value = if value == *name {
                            "".into()
                        } else {
                            format!("{name} = {value}\n")
                        };
                        out.push_str(&value);
                    }
                }
            }
            11 if !self.is_lambda => {
                let mut print = String::new();
                self.print(&mut print);
                _ = writeln!(out, "defer {{ {} }}", print.trim_end());
            }
            12 | 13 if size > 1 => {
                let (a, b) = (self.value(T::Int), self.value(T::Int));
                match self.below(4) {
                    0 if self.local(T::Maybe).is_some() => {
                        let (name, of) = (self.name("s"), self.value(T::Maybe));
                        _ = writeln!(out, "if let {name} = {of} {{");
                        let before = self.locals.len();
                        self.declare(name, T::Text, false);
                        self.block(out, size / 2);
                        self.locals.truncate(before);
                    }
                    1 if self.local(T::Result).is_some() => {
                        let (name, error, of) = (
                            self.name("i"),
                            self.name("e"),
                            self.local(T::Result).unwrap_or_default(),
                        );
                        _ = write!(out, "match {of} {{\ncase ok({name}) => {{\n");
                        let before = self.locals.len();
                        self.declare(name, T::Item, false);
                        self.block(out, size / 2);
                        self.locals.truncate(before);
                        _ = write!(out, "}}\ncase error({error}) => {{\n");
                        self.declare(error, T::Text, false);
                        self.block(out, size / 2);
                        self.locals.truncate(before);
                        out.push_str("}\n}\n");
                        return;
                    }
                    _ => {
                        _ = writeln!(out, "if {a} < {b} {{");
                        self.block(out, size / 2);
                    }
                }
                match self.below(3) {
                    0 if self.loops > 0 => {
                        _ = writeln!(
                            out,
                            "{}",
                            if self.below(2) == 0 {
                                "break"
                            } else {
                                "continue"
                            }
                        )
                    }
                    1 if !self.is_lambda => {
                        let value = self.value(self.ret);
                        _ = writeln!(out, "return {value}");
                    }
                    _ => {
                        out.push_str("} else {\n");
                        self.block(out, size / 2);
                    }
                }
                out.push_str("}\n");
            }
            14 | 15 if size > 1 && self.loops < 2 => {
                let before = self.locals.len();
                if self.below(2) == 0 {
                    let (name, of) = (self.name("s"), self.value(T::Texts));
                    _ = writeln!(out, "for {name} in {of} {{");
                    self.declare(name, T::Text, false);
                } else {
                    let (name, count) = (self.name("i"), 1 + self.below(3));
                    _ = writeln!(out, "for {name} in 0..<{count} {{");
                    self.declare(name, T::Int, false);
                }
                self.loops += 1;
                self.block(out, size / 2);
                self.loops -= 1;
                self.locals.truncate(before);
                out.push_str("}\n");
            }
            16 if !self.is_lambda => {
                let (name, item, of, at_once) = (
                    self.name("m"),
                    self.name("s"),
                    self.value(T::Texts),
                    self.below(4),
                );
                _ = writeln!(out, "let {name} = await {of}.map_async(async {item} => {{");
                let (before, loops) = (self.locals.len(), std::mem::take(&mut self.loops));
                self.declare(item, T::Text, false);
                self.is_lambda = true;
                self.block(out, size / 2);
                let value = self.value(T::Text);
                self.is_lambda = false;
                self.loops = loops;
                self.locals.truncate(before);
                _ = write!(out, "return {value}\n}}, at_once: {at_once})\n");
                self.declare(name, T::Texts, false);
            }
            _ => match self.below(12) {
                0 => {
                    let (list, index) = (self.value(T::Texts), self.below(4));
                    let name = self.name("o");
                    _ = writeln!(out, "let {name} = {list}[{index}]");
                    self.declare(name, T::Text, false);
                }
                _ => self.print(out),
            },
        }
    }
}

/// A program with functions `case0` and so on.
fn source(seed: u64) -> String {
    let mut make = Make {
        rng: Rng::new(seed),
        funcs: Vec::new(),
        locals: Vec::new(),
        names: 0,
        ret: T::Nothing,
        loops: 0,
        is_lambda: false,
        depth: 0,
    };
    let mut out = String::from(
        "struct Item { name: string, n: int, tags: List<string> }\n\
         async func later(n: int, name: string) -> string needs { clock } {\ndefer { print(\"end $name\") }\nawait clock.sleep(n * 1ms)\nreturn \"$name$n\"\n}\n\
         func maybe(is_there: bool) -> string? = if is_there { \"there\" } else { none }\n\
         func told(r: Result<Item, string>) -> string = match r { case ok(i) => \"ok ${i.name}/${i.n}\", case error(e) => \"error $e\" }\n",
    );
    for i in 0..FUNCS {
        let params: Vec<T> = (0..make.below(4))
            .map(|_| T::VALUES[make.below(5)])
            .collect();
        make.ret = [
            T::Int,
            T::Text,
            T::Texts,
            T::Item,
            T::Maybe,
            T::Result,
            T::Nothing,
        ][make.below(7)];
        make.locals = params
            .iter()
            .enumerate()
            .map(|(p, ty)| Local {
                name: format!("a{p}"),
                ty: *ty,
                is_var: false,
            })
            .collect();
        let names: Vec<String> = params
            .iter()
            .enumerate()
            .map(|(p, ty)| format!("a{p}: {}", ty.name()))
            .collect();
        let ret = if make.ret == T::Nothing {
            String::new()
        } else {
            format!(" -> {}", make.ret.name())
        };
        _ = writeln!(
            out,
            "async func f{i}({}){ret} needs {{ clock }} {{",
            names.join(", ")
        );
        let mut body = String::new();
        for _ in 0..6 {
            make.statement(&mut body, 5);
        }
        let value = make.value(make.ret);
        _ = write!(out, "{body}return {value}\n}}\n");
        make.locals.clear();
        let args: Vec<String> = params.iter().map(|ty| make.value(*ty)).collect();
        let call = format!("await f{i}({})", args.join(", "));
        let (first, last) = if make.ret == T::Nothing {
            (call, String::new())
        } else {
            (
                format!("let r = {call}"),
                format!("print(\"{}\")\n", Make::text("r", make.ret)),
            )
        };
        _ = write!(
            out,
            "async func case{i}() needs {{ clock }} {{\n{first}\n{last}print(\"done\")\n}}\n"
        );
        // The interpreter cancels what belongs to a component when it is removed.
        _ = write!(
            out,
            "export component Run{i} {{\nconsume clock\nstate is_seen = false\nif is_seen {{ \"never\" }}\nmount {{ await case{i}() }}\n}}\n"
        );
        for (t, time) in TIMES.iter().enumerate() {
            _ = write!(
                out,
                "export component Stage{i}_{t} {{\nconsume clock\nstate on = true\nif on {{ Run{i}() }}\nmount {{\nawait clock.sleep({time}ms)\nprint(\"cancelled\")\non = false\n}}\n}}\n"
            );
        }
        make.funcs.push(Signature {
            params,
            ret: make.ret,
        });
    }
    out
}

fn checked(source: &str) -> Program {
    let mut project = Project::new();
    let app = project.add_package("app", "");
    project.add_file(app, "main.mos", source);
    let checked = mosaic_check::check(&project);
    let errors: Vec<String> = checked
        .diagnostics
        .iter()
        .filter(|d| d.is_error())
        .map(|d| {
            format!(
                "{}: {} {:?}",
                d.code,
                d.message,
                d.labels.first().map(|l| source.lines().nth(
                    source[..l.span.start as usize]
                        .lines()
                        .count()
                        .saturating_sub(1)
                ))
            )
        })
        .collect();
    assert!(checked.is_ok(), "{}:\n{errors:#?}", keep_source(source));
    let mut program = mono_with(
        checked.program,
        &MonoOptions {
            keep_all: true,
            ..MonoOptions::default()
        },
    )
    .expect("no endless types");
    // Components are shown here without an app that chooses a theme.
    let dark = program
        .tokens
        .iter_mut()
        .find(|token| token.name.as_str() == "look.dark")
        .expect("a token");
    dark.derived = Some(Expr::new(
        ExprKind::Const(Const::Bool(false)),
        dark.ty,
        Span::default(),
    ));
    program
}

/// What a component does until nothing is due.
fn shown(program: &Rc<Program>, comp: CompId) -> Option<Ran> {
    let mut runtime = Runtime::new(
        Rc::clone(program),
        Box::new(Memory::default()),
        Options {
            step_limit: Some(3_000_000),
            ..Options::default()
        },
    );
    runtime.start(Some(comp), 0.0);
    runtime.frame(0, 0.0);
    let mut rounds = 0;
    while let (Some(due), None) = (runtime.wake_at(), runtime.stopped()) {
        runtime.wake(due);
        rounds += 1;
        assert!(rounds < 100_000, "it never ends");
    }
    let stop = runtime
        .stopped()
        .map(|trap| (trap.code().name().to_owned(), trap.message().to_owned()));
    let world: &mut dyn Any = runtime.platform();
    let mut printed = world
        .downcast_mut::<Memory>()
        .map(|world| std::mem::take(&mut world.printed))
        .unwrap_or_default();
    // After the end there was nothing to cancel.
    let done = printed.iter().position(|line| line == "done");
    if let Some(at) = printed.iter().position(|line| line == "cancelled")
        && done.is_some_and(|done| done < at)
    {
        printed.remove(at);
    }
    let end = match stop {
        Some((code, _)) if code == "program.interrupted" => return None,
        Some((code, message)) if code == "program.unsupported" => {
            panic!("the interpreter can't do it: {message}")
        }
        Some((code, message)) => End::Stop {
            code,
            line: 0,
            message,
        },
        None if done.is_none() => End::Value(String::new()),
        None => End::Value("_".into()),
    };
    Some(Ran { printed, end }.comparable())
}

#[test]
fn random_tasks() {
    let count = setting("MOSAIC_PROGRAMS", 6);
    let start = setting("MOSAIC_SEED", 1) as u64;
    let (mut done, mut cancelled, mut stopped) = (0, 0, 0);
    for seed in start..start + count as u64 {
        let text = source(seed);
        let program = Rc::new(checked(&text));
        let shown = |name: String| {
            let comp = program
                .comps
                .iter_enumerated()
                .find(|(_, c)| c.name.as_str() == name)
                .expect("a component")
                .0;
            shown(&program, comp)
        };
        let mut right: Vec<Vec<Option<Ran>>> =
            vec![(0..FUNCS).map(|i| shown(format!("Run{i}"))).collect()];
        right.extend(
            (0..TIMES.len()).map(|t| (0..FUNCS).map(|i| shown(format!("Stage{i}_{t}"))).collect()),
        );
        let times = [&[f64::INFINITY], TIMES.as_slice()].concat();
        let program = Rc::unwrap_or_clone(program);
        // Every second one as it is, because that has more of what `opt` takes away.
        let program = if seed % 2 == 0 {
            program
        } else {
            opt(
                program,
                &OptOptions {
                    keep_unused: true,
                    ..OptOptions::release(Optimize::Speed)
                },
            )
        };
        let funcs: Vec<FuncId> = (0..FUNCS)
            .map(|i| {
                program
                    .funcs
                    .iter_enumerated()
                    .find(|(_, f)| f.name.as_str() == format!("case{i}"))
                    .expect("a function")
                    .0
            })
            .collect();
        for way in ways(2) {
            let ran = run_until(&program, &SourceMap::default(), &funcs, &way, &times)
                .unwrap_or_else(|e| {
                    panic!("{}: seed {seed}: {e}\n{}", way.name, keep_source(&text))
                });
            for ((ran, right), time) in ran.into_iter().zip(&right).zip(&times) {
                for (i, (ran, right)) in ran.into_iter().zip(right).enumerate() {
                    let Some(right) = right else { continue };
                    let ran = ran.comparable();
                    assert!(
                        ran == *right,
                        "{}: seed {seed}, case {i}, cancelled at {time}: {}\n{}",
                        way.name,
                        keep_source(&text),
                        difference(&ran, right)
                    );
                    done += 1;
                    cancelled += usize::from(right.printed.iter().any(|line| line == "cancelled"));
                    stopped += usize::from(matches!(right.end, End::Stop { .. }));
                }
            }
        }
    }
    println!("{done} runs, {cancelled} cancelled, {stopped} stopped");
    assert!(
        cancelled * 20 > done,
        "only {cancelled} of {done} were cancelled"
    );
}

/// Works in the background on real threads: `threads.mos`. `MOSAIC_WAYS` and `MOSAIC_ROUNDS` are for longer runs.
#[test]
#[cfg(unix)]
fn works_on_threads() {
    let mut all = ways(4);
    if std::env::var_os("MOSAIC_WAYS").is_none() {
        // Finds what two threads do at once with the same memory.
        all.push(common::RACES);
    }
    works_are_right(checked(include_str!("threads.mos")), &all);
}

/// The same when several threads do each loop that can be cut. `map` and the like can only be when the optimizer has put them in place.
#[test]
#[cfg(unix)]
fn works_in_pieces() {
    let program = opt(
        checked(include_str!("threads.mos")),
        &OptOptions {
            keep_unused: true,
            ..OptOptions::release(Optimize::Speed)
        },
    );
    let (_, output) = common::generate(
        &program,
        &SourceMap::default(),
        &all_cases(&program),
        &common::PIECES[0],
    );
    let text: String = output.files.iter().map(|file| file.text.as_str()).collect();
    let count = text.matches("mos_may_split(").count();
    assert!(count >= 14, "only {count} loops are cut");
    works_are_right(program, &common::PIECES);
}

#[cfg(unix)]
fn all_cases(program: &Program) -> Vec<FuncId> {
    let find = |name: String| {
        let mut all = program.funcs.iter_enumerated();
        all.find(|(_, f)| f.name.as_str() == name).map(|(id, _)| id)
    };
    (0..).map_while(|i| find(format!("case{i}"))).collect()
}

#[cfg(unix)]
fn works_are_right(program: Program, ways: &[common::Way]) {
    let program = Rc::new(program);
    let find = |name: String| {
        let mut all = program.comps.iter_enumerated();
        all.find(|(_, c)| c.name.as_str() == name).map(|(id, _)| id)
    };
    let right: Vec<Ran> = (0..)
        .map_while(|i| find(format!("Run{i}")))
        .map(|comp| shown(&program, comp).expect("it ends"))
        .collect();
    let funcs = all_cases(&program);
    assert_eq!(funcs.len(), right.len());
    for way in ways {
        let (_, output) = common::generate(&program, &SourceMap::default(), &funcs, way);
        assert!(output.threads, "nothing runs on a thread");
        let in_place: Vec<&str> = (output.files.iter())
            .flat_map(|file| file.text.lines())
            .filter(|line| line.contains("mos_background("))
            .collect();
        assert!(in_place.is_empty(), "{in_place:#?}");
        for _ in 0..setting("MOSAIC_ROUNDS", 3) {
            let ran = common::run(&program, &SourceMap::default(), &funcs, way)
                .unwrap_or_else(|e| panic!("{}: {e}", way.name));
            for (i, (ran, right)) in ran.into_iter().zip(&right).enumerate() {
                let ran = ran.comparable();
                assert!(
                    ran == *right,
                    "{}: case{i}: {}",
                    way.name,
                    difference(&ran, right)
                );
            }

            // Cancelled as soon as they wait for the first time: what still runs is thrown away when it arrives.
            let left = run_until(&program, &SourceMap::default(), &funcs, way, &[0.0])
                .unwrap_or_else(|e| panic!("{}: {e}", way.name));
            for (i, (ran, right)) in left.into_iter().flatten().zip(&right).enumerate() {
                let (last, before) = ran.printed.split_last().expect("it says so");
                assert!(
                    last == "cancelled" && right.printed.starts_with(before),
                    "{}: case{i}, cancelled: {ran:?}",
                    way.name
                );
                assert!(
                    matches!(ran.end, End::Value(_)),
                    "{}: case{i}, cancelled: {ran:?}",
                    way.name
                );
            }
        }
    }
}

/// Works that are cancelled while they run: `leave.mos`. Nothing that they had made may stay, and the first ones only end because they are left.
/// `MOSAIC_ROUNDS` says how often each is cancelled.
#[test]
#[cfg(unix)]
fn leaves_works() {
    let program = checked(include_str!("leave.mos"));
    let all_funcs = all_cases(&program);
    assert_eq!(all_funcs.len(), 11);
    let rounds = setting("MOSAIC_ROUNDS", 300) as f64;
    let mut all = ways(4);
    all.push(common::PIECES[0].clone());
    if std::env::var_os("MOSAIC_WAYS").is_none() {
        all.push(common::RACES);
        all.push(common::PIECES[1].clone());
    }
    for way in all {
        // Pieces need what the optimizer does.
        let program = if way.command.contains("MOS_CUT_ALL") {
            opt(
                program.clone(),
                &OptOptions {
                    keep_unused: true,
                    ..OptOptions::release(Optimize::Speed)
                },
            )
        } else {
            program.clone()
        };
        // The half says that nothing may arrive: the program would wait forever, or stop.
        for (cases, times) in [
            (0..3, -rounds - 0.5),
            (3..8, -rounds),
            (8..11, -rounds - 0.5),
        ] {
            let ran = run_until(
                &program,
                &SourceMap::default(),
                &all_funcs[cases.clone()],
                &way,
                &[times],
            )
            .unwrap_or_else(|e| panic!("{}: {e}", way.name));
            for (i, ran) in ran.into_iter().flatten().enumerate() {
                println!("{}: case{}: {:?}", way.name, cases.start + i, ran.printed);
                assert!(
                    matches!(ran.end, End::Value(_)),
                    "{}: case{}: {ran:?}",
                    way.name,
                    cases.start + i
                );
            }
        }
    }
}
