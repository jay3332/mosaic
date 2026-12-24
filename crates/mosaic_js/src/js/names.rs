//! Names of variables and properties: the shortest for the most used, or readable ones.
//!
//! *Short names of variables.* Each variable gets a slot, and slots get names by how often what is in them is used. Two variables can share a slot when
//! nothing can tell them apart: a variable of a function may have the slot of everything outside that the function doesn't mention. So most names have
//! one letter, and functions look alike, which compresses well.

use std::collections::{HashMap, HashSet};

use mosaic_base::Symbol;

use super::Script;
use super::tree::{Binding, Expr, Func, Name, Prop, Stmt, StmtKind, Var, Vars};
use super::walk::{Visit, declared, read};

/// Property names that elements have, so that ours can't be the same: `x`, `y`, `r`, `d` and `z` of SVG shapes.
const ELEMENT_NAMES: [&str; 5] = ["x", "y", "z", "r", "d"];

/// Words that can't be names of variables.
const KEYWORDS: &[&str] = &[
    "arguments",
    "as",
    "async",
    "await",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "eval",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "get",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "let",
    "new",
    "null",
    "of",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "set",
    "static",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "undefined",
    "var",
    "void",
    "while",
    "with",
    "yield",
    "NaN",
    "Infinity",
];

/// The names in a text.
#[derive(Debug, Default)]
pub struct Names {
    vars: Vec<Box<str>>,
    /// Only for short ones.
    properties: HashMap<Symbol, Box<str>>,
}

impl Names {
    /// The name of a variable.
    pub fn var(&self, var: Var) -> &str {
        &self.vars[var.0 as usize]
    }

    /// The name of a property.
    pub fn property(&self, name: Name) -> &str {
        if name.ours
            && let Some(short) = self.properties.get(&name.text)
        {
            return short;
        }
        name.text.as_str()
    }

    /// Short names, for properties only if they are wanted there too.
    pub fn short(script: &Script, for_properties: bool) -> Self {
        let mut found = Found::new(&script.vars, for_properties);
        found.script(script);
        let slots = found.slots(script);

        // Slots by how often they are used.
        let count = slots.iter().filter(|slot| **slot != NONE).max();
        let mut uses = vec![0_u32; count.map_or(0, |last| *last as usize + 1)];
        for (slot, count) in slots.iter().zip(&found.uses) {
            if *slot != NONE {
                uses[*slot as usize] += count;
            }
        }
        let mut order: Vec<usize> = (0..uses.len()).collect();
        order.sort_by_key(|slot| (std::cmp::Reverse(uses[*slot]), *slot));
        let mut names = Short::default();
        let mut by_slot = vec![String::new(); uses.len()];
        for slot in order {
            by_slot[slot] = names
                .by_ref()
                .find(|name| !KEYWORDS.contains(&&**name) && !found.globals.contains(name))
                .expect("there is always one more");
        }

        // Properties by the same rule. Equal counts are in the order of the alphabet, so that nothing depends on the order of a table.
        let mut counts: Vec<(Symbol, u32)> = found.properties.into_iter().collect();
        counts.sort_by_key(|(name, count)| (std::cmp::Reverse(*count), name.as_str()));
        let mut names = Short::default().filter(|name| !ELEMENT_NAMES.contains(&&**name));
        let properties = counts.into_iter().map(|(name, _)| {
            let short = names.next().expect("there is always one more");
            (name, short.into_boxed_str())
        });
        Self {
            properties: properties.collect(),
            vars: slots
                .iter()
                .map(|slot| match *slot {
                    NONE => Box::default(),
                    slot => by_slot[slot as usize].clone().into_boxed_str(),
                })
                .collect(),
        }
    }

    /// The names that were wished for, with a number behind them where they would mean something else.
    pub fn readable(script: &Script) -> Self {
        let mut found = Found::new(&script.vars, false);
        found.script(script);
        let mut vars: Vec<Box<str>> = vec![Box::default(); script.vars.len()];
        let mut taken: HashSet<Box<str>> = HashSet::new();
        let choose = |var: Var, taken: &mut HashSet<Box<str>>, vars: &mut Vec<Box<str>>| {
            let wish = readable_name(script.vars.name(var).as_str());
            let is_free = |name: &str| {
                !taken.contains(name) && !KEYWORDS.contains(&name) && !found.globals.contains(name)
            };
            let mut name = wish.clone();
            let mut n = 2;
            while !is_free(&name) {
                name = format!("{wish}{}{n}", if ends_in_digit(&wish) { "_" } else { "" });
                n += 1;
            }
            taken.insert(name.clone().into_boxed_str());
            vars[var.0 as usize] = name.into_boxed_str();
        };
        for var in &found.scopes[0].declared {
            choose(*var, &mut taken, &mut vars);
        }
        for scope in &found.scopes[1..] {
            taken.clear();
            for var in &scope.outside {
                taken.insert(vars[var.0 as usize].clone());
            }
            for var in &scope.declared {
                choose(*var, &mut taken, &mut vars);
            }
        }
        Self {
            vars,
            properties: HashMap::new(),
        }
    }
}

fn ends_in_digit(name: &str) -> bool {
    name.ends_with(|c: char| c.is_ascii_digit())
}

/// Names from the source may be anything that Mosaic allows, and ones that the generator makes may be empty.
fn readable_name(wish: &str) -> String {
    let mut name = String::with_capacity(wish.len());
    for c in wish.chars() {
        if c.is_alphanumeric() || c == '_' {
            name.push(c);
        } else if !name.is_empty() && !name.ends_with('_') {
            name.push('_');
        }
    }
    // `_x` and `$x` are for properties.
    let name = name.trim_matches('_');
    if name.is_empty() || name.starts_with(|c: char| c.is_ascii_digit()) {
        return format!("t{name}");
    }
    name.to_owned()
}

/// The short name with a number, from 0.
pub fn short(i: u32) -> String {
    Short(i).next().expect("there is always one more")
}

/// `a`, `b`, …, `Z`, `a0`, …
#[derive(Default)]
struct Short(u32);

impl Iterator for Short {
    type Item = String;

    fn next(&mut self) -> Option<String> {
        const FIRST: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
        const REST: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
        let mut left = self.0 as usize;
        self.0 += 1;
        let mut name = String::from(FIRST[left % FIRST.len()] as char);
        left /= FIRST.len();
        while left > 0 {
            left -= 1;
            name.push(REST[left % REST.len()] as char);
            left /= REST.len();
        }
        Some(name)
    }
}

const NONE: u32 = u32::MAX;

/// Part of a program in which variables are known.
#[derive(Default)]
struct Scope {
    /// Declared here, in order.
    declared: Vec<Var>,
    /// Used here or further inside, but declared outside.
    outside: Vec<Var>,
}

/// What is used in a program.
struct Found<'a> {
    vars: &'a Vars,
    /// Properties are only counted for short names.
    counts_properties: bool,
    /// How often each variable is used.
    uses: Vec<u32>,
    /// Every scope comes after those around it. The first is the whole program.
    scopes: Vec<Scope>,
    /// Scopes that are open, from the outermost.
    open: Vec<usize>,
    /// The scope in which each variable is declared.
    declared_in: Vec<u32>,
    /// Labels around the current statement.
    labels: Vec<Var>,
    /// The last scope that has each variable among those from outside, so that it isn't noted twice.
    noted_in: Vec<u32>,
    globals: HashSet<String>,
    global_symbols: HashSet<Symbol>,
    properties: HashMap<Symbol, u32>,
}

impl<'a> Found<'a> {
    fn new(vars: &'a Vars, counts_properties: bool) -> Self {
        Self {
            vars,
            counts_properties,
            uses: vec![0; vars.len()],
            scopes: vec![Scope::default()],
            open: vec![0],
            declared_in: vec![NONE; vars.len()],
            labels: Vec::new(),
            noted_in: vec![NONE; vars.len()],
            globals: HashSet::new(),
            global_symbols: HashSet::new(),
            properties: HashMap::new(),
        }
    }

    fn script(&mut self, script: &Script) {
        for (var, _) in &script.imports {
            self.declare(*var);
        }
        for item in &script.items {
            self.declare(item.var);
        }
        self.declare_all(&script.start);
        for item in &script.items {
            self.expr(&item.value);
        }
        read::stmts(self, &script.start);
        for (var, _) in &script.exports {
            self.used(*var);
        }
    }

    fn scope(&self) -> usize {
        *self.open.last().expect("the whole program is one")
    }

    fn declare(&mut self, var: Var) {
        debug_assert_eq!(
            self.declared_in[var.0 as usize],
            NONE,
            "`{}` is declared twice",
            self.vars.name(var).as_str()
        );
        let scope = self.scope();
        self.declared_in[var.0 as usize] = scope as u32;
        self.scopes[scope].declared.push(var);
        self.uses[var.0 as usize] += 1;
    }

    fn declare_binding(&mut self, b: &Binding) {
        declared(b, &mut |var| self.declare(var));
        if self.counts_properties {
            self.binding_names(b);
        }
    }

    fn binding_names(&mut self, b: &Binding) {
        match b {
            Binding::Var(_) => {}
            Binding::Array(parts, _) => {
                for (name, _) in parts.iter().flatten() {
                    self.binding_names(name);
                }
            }
            Binding::Object(parts) => {
                for (key, name, _) in parts {
                    self.property(*key);
                    self.binding_names(name);
                }
            }
        }
    }

    fn declare_all(&mut self, stmts: &[Stmt]) {
        for s in stmts {
            if let StmtKind::Let(_, parts) = &s.kind {
                for (name, _) in parts {
                    self.declare_binding(name);
                }
            }
        }
    }

    fn used(&mut self, var: Var) {
        self.uses[var.0 as usize] += 1;
        self.note(var);
    }

    /// The current scope can't use the name of this variable for something else.
    fn note(&mut self, var: Var) {
        let at = var.0 as usize;
        let scope = self.scope();
        let home = self.declared_in[at];
        debug_assert_ne!(
            home,
            NONE,
            "`{}` isn't declared",
            self.vars.name(var).as_str()
        );
        // Scopes close from the inside out, and pass on what they have used.
        if home as usize != scope && self.noted_in[at] != scope as u32 {
            self.noted_in[at] = scope as u32;
            self.scopes[scope].outside.push(var);
        }
    }

    fn property(&mut self, name: Name) {
        if self.counts_properties && name.ours {
            *self.properties.entry(name.text).or_default() += 1;
        }
    }

    fn inside(&mut self, f: impl FnOnce(&mut Self)) {
        self.scopes.push(Scope::default());
        self.open.push(self.scopes.len() - 1);
        f(self);
        let scope = self.open.pop().expect("it was opened");
        let around = self.scope();
        // The same variable can be noted again after another scope was open.
        self.scopes[scope].outside.sort_unstable();
        self.scopes[scope].outside.dedup();
        for i in 0..self.scopes[scope].outside.len() {
            let var = self.scopes[scope].outside[i];
            let at = var.0 as usize;
            if self.declared_in[at] as usize != around && self.noted_in[at] != around as u32 {
                self.noted_in[at] = around as u32;
                self.scopes[around].outside.push(var);
            }
        }
    }

    /// Gives each variable that is used a slot.
    fn slots(&self, script: &Script) -> Vec<u32> {
        let mut slots = vec![NONE; script.vars.len()];
        let mut top = self.scopes[0].declared.clone();
        top.sort_by_key(|var| (std::cmp::Reverse(self.uses[var.0 as usize]), *var));
        for (slot, var) in top.into_iter().enumerate() {
            slots[var.0 as usize] = slot as u32;
        }
        let mut taken: Vec<u32> = Vec::new();
        for scope in &self.scopes[1..] {
            taken.clear();
            taken.extend(scope.outside.iter().map(|var| slots[var.0 as usize]));
            taken.sort_unstable();
            let mut taken = taken.iter().copied().peekable();
            let mut next = 0;
            for var in &scope.declared {
                while let Some(slot) = taken.next_if(|slot| *slot <= next) {
                    if slot == next {
                        next += 1;
                    }
                }
                slots[var.0 as usize] = next;
                next += 1;
            }
        }
        slots
    }
}

impl Visit for Found<'_> {
    fn expr(&mut self, e: &Expr) {
        match e {
            Expr::Var(var) => self.used(*var),
            Expr::Global(name) => {
                if self.global_symbols.insert(*name) {
                    self.globals.insert(name.as_str().to_owned());
                }
            }
            Expr::Raw(text) => {
                // Any word in it may be a name of the browser.
                let is_part = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$');
                let words = text.as_str().split(|c| !is_part(c));
                self.globals.extend(words.map(str::to_owned));
            }
            Expr::Member(of, name, _) => {
                self.property(*name);
                self.expr(of);
            }
            Expr::Object(props) => {
                for prop in props {
                    if let Prop::Named(name, _) | Prop::Getter(name, _) = prop {
                        self.property(*name);
                    }
                }
                read::expr(self, e);
            }
            _ => read::expr(self, e),
        }
    }

    fn stmts(&mut self, stmts: &Vec<Stmt>) {
        self.inside(|found| {
            found.declare_all(stmts);
            read::stmts(found, stmts);
        });
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::For(f) => self.inside(|found| {
                if let Some(first) = &f.first {
                    found.declare_all(std::slice::from_ref(first));
                }
                read::stmt(found, s);
            }),
            StmtKind::ForOf(f) => {
                // `for (const a of a)` finds the inner one, which has no value yet.
                self.inside(|found| {
                    found.expr(&f.items);
                    found.declare_binding(&f.item);
                    found.binding(&f.item);
                    found.stmts(&f.body);
                });
            }
            StmtKind::Label(label, body) => self.inside(|found| {
                found.declare(*label);
                // Labels inside of each other can't be the same, even if nobody uses them.
                for i in 0..found.labels.len() {
                    found.note(found.labels[i]);
                }
                found.labels.push(*label);
                found.stmt(body);
                found.labels.pop();
            }),
            StmtKind::Break(Some(label)) | StmtKind::Continue(Some(label)) => self.used(*label),
            StmtKind::Try(t) => {
                self.stmts(&t.body);
                if let Some((name, body)) = &t.catch {
                    self.inside(|found| {
                        if let Some(name) = name {
                            found.declare_binding(name);
                            found.binding(name);
                        }
                        // The same scope: a name can't be declared again.
                        found.declare_all(body);
                        read::stmts(found, body);
                    });
                }
                if let Some(body) = &t.finally {
                    self.stmts(body);
                }
            }
            _ => read::stmt(self, s),
        }
    }

    fn func(&mut self, f: &Func) {
        let labels = std::mem::take(&mut self.labels);
        self.inside(|found| {
            for (name, _) in &f.params {
                found.declare_binding(name);
            }
            if let Some(rest) = f.rest {
                found.declare(rest);
            }
            for (name, default) in &f.params {
                found.binding(name);
                if let Some(e) = default {
                    found.expr(e);
                }
            }
            found.declare_all(&f.body);
            read::stmts(found, &f.body);
        });
        self.labels = labels;
    }
}
