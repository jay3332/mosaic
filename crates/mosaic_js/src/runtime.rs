//! The runtime: its sources, which are a part of the compiler, and the pieces of them that a program needs.

use std::collections::{HashMap, HashSet};

use mosaic_base::{Span, Symbol};

use crate::js::tree::{Binding, Prop};
use crate::js::walk::{Visit, read as walk};
use crate::js::{Expr, Item, Script, Var, Vars, read, scope};

macro_rules! modules {
    ($($name:literal)*) => {
        /// Each module with its text, in an order in which their constants can be made.
        pub const MODULES: &[(&str, &str)] = &[$(($name, include_str!(concat!("../runtime/src/", $name, ".js")))),*];
    };
}
modules! {
    "stop" "number" "text" "value" "bytes" "color" "json" "moment" "tree" "block" "task" "work" "apart" "card" "watch" "env" "event" "state" "focus" "layer" "command" "field" "scroll" "motion" "carry" "style" "router"
    "canvas" "shader" "effect" "ruler" "arrange" "service" "answers" "files" "socket" "sound" "microphone" "video" "camera" "gamepad" "location" "launch" "pixels" "outside" "test" "hands" "extern" "part" "locale" "again"
}

macro_rules! parts {
    ($($name:ident)*) => {
        /// A part of the runtime that not every program needs: lines that end in `//?NAME`. `runtime/names.js` says what each is for.
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        #[allow(clippy::upper_case_acronyms, missing_docs)]
        pub enum Part { $($name),* }
        impl Part {
            /// All of them.
            pub const ALL: &[Part] = &[$(Part::$name),*];
            /// As it is written in the sources.
            pub const fn name(self) -> &'static str {
                match self { $(Self::$name => stringify!($name)),* }
            }
        }
    };
}
parts! {
    SCOPE THEME WAYS DIRECTION TASKS UNTIL WATCH ASYNC SETTLE TIME LOOP GONE UNDO ENDS PARK MOUNT FIRST SIZE ORDER AFTER MEMO SLOT FRESH KEYS ENTER EXIT COLLAPSE MOTIONS DEEP PLACES SPRING STAGE SHARED SHOW LAYER STACK MODAL DISMISS POINTER FOCUS GROUP SOMETIMES FIELD
    SELECTION SENDS CARET SIDEWAYS HISTORY CHOSEN LIMIT LIVE LONG STEPS DRAG CLAIM HOLD TURNED PRESS LEADS LOST LINK OPENS ROUTER FILES ADOPT SEVERAL HOME LOOKED RESTART WINDOWS KIND PROBLEM TYPING FULL BACK TITLE STATE CUT CARD LATE RELEASE ALONG TYPED CARRY OFF DEV AGAIN TESTED GUEST
}

// Each has a bit in `Parts`.
const _: () = assert!(Part::ALL.len() <= u128::BITS as usize);

/// Parts that follow from others.
const FOLLOW: &[(Part, &[Part])] = {
    use Part::*;
    &[
        (PARK, &[MOUNT, TASKS]),
        (EXIT, &[ENTER, AFTER]),
        (DEEP, &[EXIT, STAGE]),
        (THEME, &[SCOPE]),
        (PROBLEM, &[SCOPE]),
        (TYPING, &[SCOPE, FOCUS]),
        (FULL, &[SCOPE]),
        (BACK, &[FOCUS]),
        (PLACES, &[ENTER, AFTER, STAGE]),
        (LAYER, &[FIRST, UNDO, AFTER, SHOW]),
        (MODAL, &[LAYER, DISMISS]),
        (DISMISS, &[STACK]),
        (STACK, &[LAYER]),
        (SHARED, &[UNDO, AFTER, SHOW]),
        (SIZE, &[FIRST]),
        (STATE, &[UNDO]),
        (ENTER, &[SHOW]),
        (DRAG, &[PRESS]),
        (CLAIM, &[PRESS]),
        (HOLD, &[PRESS]),
        (LOST, &[PRESS]),
        (MOUNT, &[AFTER]),
        (FIRST, &[AFTER]),
        (FOCUS, &[AFTER]),
        (CHOSEN, &[AFTER]),
        (RELEASE, &[ALONG]),
        (ALONG, &[AFTER]),
        (CARRY, &[HOLD, LOST, FOCUS, AFTER]),
        (WATCH, &[SETTLE, LOOP]),
        (ASYNC, &[SETTLE, LOOP, TASKS]),
        (OFF, &[SETTLE, LOOP]),
        // Views from before the change can depend on something.
        (AGAIN, &[FRESH]),
        (TASKS, &[LOOP, ENDS]),
        (GONE, &[LOOP, ENDS]),
        (UNTIL, &[TASKS]),
        (OPENS, &[LINK]),
        (ROUTER, &[LINK]),
        (FILES, &[ROUTER]),
    ]
};

/// Words that are others with [`Part::GUEST`]: a document knows little of what is in a shadow root. `runtime/names.js` has the same.
const WORDS: &[(&str, &str)] = &[
    ("document.activeElement", "activeHere()"),
    ("document.querySelectorAll(", "everywhere("),
    ("document.elementFromPoint(", "atPoint("),
    ("document.addEventListener(type, ", "hear(type, "),
    ("document.addEventListener('pointer", "hear('pointer"),
    (
        "new MutationObserver(ask).observe(document, ",
        "watchRoots(ask, ",
    ),
    (
        "'pointerout' && e.relatedTarget",
        "'pointerout' && leavesTo(e)",
    ),
    (
        "document.addEventListener('keydown', onHintKey, true)",
        "guests._hintKey = onHintKey",
    ),
    ("e.relatedTarget", "goesTo(e)"),
    ("composed: true, clientX", "composed: false, clientX"),
    ("p._from.target", "p._target"),
    ("document.dir ===", "guests._way ==="),
    ("_dark: [4, isDark()]", "_dark: [4, guests._dark]"),
    (
        "!el.parentElement ? own : turned(el.parentElement)",
        "!outerOf(el) ? own : turned(outerOf(el))",
    ),
    (
        "_scroller = scrollerOf(el)",
        "_scroller = scrollerAround(el)",
    ),
    ("scroller.style.overflowAnchor", "el.style.overflowAnchor"),
    (
        "_scroller.scrollTop += moved",
        "_scroller.scrollBy({ top: moved, behavior: 'instant' })",
    ),
    (
        "([inert])') ?? document.body",
        "([inert])') ?? voiceHome(words)",
    ),
    (
        "line.textContent = words",
        "line.textContent = words.textContent ?? words",
    ),
    (
        "document.body.append(copy)",
        "el.getRootNode().querySelector('m-body').append(copy)",
    ),
    ("document.body.append(wall)", "appendWall(el, wall)"),
    ("document.body.append(box)", "appendRuler(box)"),
    (
        "clientHeight: h } = document.documentElement",
        "clientHeight: h } = seenBox()",
    ),
    (
        "pointed._target = e.target",
        "pointed._target = e.composedPath()[0]",
    ),
    (
        "document.elementFromPoint?.(e.clientX, e.clientY) || e.target",
        "atPoint(e.clientX, e.clientY) || e.composedPath()[0]",
    ),
    (
        "focusables([el])[0] === el",
        "(isOfPage(el) || focusables([el])[0] === el)",
    ),
];

/// Functions of the runtime that only work with a part.
const NEEDS: &[(&str, Part)] = {
    use Part::*;
    &[
        ("start", TASKS),
        ("startValue", TASKS),
        ("begin", TASKS),
        ("runTest", TASKS),
        ("runTest", TESTED),
        ("untilHolds", UNTIL),
        ("watch", WATCH),
        ("followHistory", WATCH),
        ("load", ASYNC),
        ("tried", OFF),
        ("withArgs", OFF),
        ("provide", SCOPE),
        ("setContext", SCOPE),
        ("follow", SCOPE),
        ("sightOf", SCOPE),
        ("service", SCOPE),
        ("serve", SCOPE),
        ("newHome", HOME),
        ("renderTest", LOOKED),
        ("restart", RESTART),
        ("renderTest", WINDOWS),
        ("localeHere", SCOPE),
        ("fontsHere", SCOPE),
        ("storageHere", PROBLEM),
        ("typingHere", TYPING),
        ("focusBack", BACK),
        ("pointer", KIND),
        ("startThemes", THEME),
        ("turnTime", TIME),
        ("memo", MEMO),
        ("view", SLOT),
        ("refresh", FRESH),
        ("viewWith", SLOT),
        ("eachKeyed", KEYS),
        ("eachVarying", KEYS),
        ("gone", GONE),
        ("undo", UNDO),
        ("pictureOfTape", LIVE),
        ("cameraPicture", LIVE),
        ("platformView", UNDO),
        ("parked", PARK),
        ("mount", MOUNT),
        ("arranging", FIRST),
        ("eachLazy", FIRST),
        ("placeScroll", FIRST),
        ("runAdopted", ADOPT),
        ("statesOf", STATE),
        ("readInt", LONG),
        ("readInt64", LONG),
        ("transitionOf", COLLAPSE),
        ("transitionOf", MOTIONS),
        ("motionsOf", SPRING),
        ("orderLayers", STACK),
        ("openModal", MODAL),
        ("openEither", MODAL),
        ("carries", CARRY),
        ("takes", CARRY),
        ("setGrip", CARRY),
        ("define", GUEST),
        ("runAgain", AGAIN),
    ]
};

/// A set of [`Part`]s.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Parts {
    all: u128,
    /// Those that don't only follow from others.
    asked: u128,
}

impl Parts {
    /// Every one that all programs can have at once: not [`Part::DEV`] and [`Part::GUEST`].
    pub fn all() -> Self {
        let mut parts = Self::default();
        for part in Part::ALL {
            if !matches!(part, Part::DEV | Part::GUEST) {
                parts.add(*part);
            }
        }
        parts
    }

    /// Adds one and those that follow from it.
    pub fn add(&mut self, part: Part) {
        self.asked |= 1 << part as u32;
        self.follow(part);
    }

    fn follow(&mut self, part: Part) {
        if self.has(part) {
            return;
        }
        self.all |= 1 << part as u32;
        for (from, to) in FOLLOW {
            if *from == part {
                for part in *to {
                    self.follow(*part);
                }
            }
        }
        // In a shadow root, `layer.js` finds what had the focus in another way, in the lines of both.
        if self.has(Part::GUEST) && self.has(Part::LAYER) {
            self.follow(Part::STACK);
        }
    }

    /// Whether it is one of them.
    pub const fn has(self, part: Part) -> bool {
        self.all & 1 << part as u32 != 0
    }

    /// Those that are still there when nobody asks for some of them.
    fn without(self, is_out: &dyn Fn(&str) -> bool) -> Self {
        let mut parts = Self::default();
        for part in Part::ALL {
            if self.asked & 1 << *part as u32 != 0 && !is_out(part.name()) {
                parts.add(*part);
            }
        }
        parts
    }

    fn has_name(self, name: &str) -> bool {
        let part = Part::ALL.iter().find(|part| part.name() == name);
        self.has(*part.unwrap_or_else(|| panic!("the runtime has no part `{name}`")))
    }
}

/// The functions and constants of the runtime that a program uses.
#[derive(Clone, Debug, Default)]
pub struct Runtime {
    vars: HashMap<&'static str, Var>,
    /// Besides those that follow from the functions that are used.
    pub parts: Parts,
    /// For tests: works do every loop in pieces that can be cut.
    pub(crate) cuts_all: bool,
    /// The `id` of the app, for what the browser keeps.
    pub(crate) id: Option<String>,
}

impl Runtime {
    /// Nothing but these parts.
    pub fn with(parts: Parts) -> Self {
        Self {
            parts,
            ..Self::default()
        }
    }

    /// The variable of something in the runtime.
    pub fn var(&mut self, vars: &mut Vars, name: &'static str) -> Var {
        *self
            .vars
            .entry(name)
            .or_insert_with(|| vars.add(Symbol::new(name)))
    }

    /// The variable of a function that the program asks for.
    pub(crate) fn known(&self, name: &str) -> Option<Var> {
        self.vars.get(name).copied()
    }

    /// Whether the program asks for one of these parts and functions.
    pub(crate) fn has_any(&self, is_it: impl Fn(&str) -> bool) -> bool {
        let mut parts = Part::ALL.iter().filter(|part| self.parts.has(**part));
        parts.any(|part| is_it(part.name())) || self.vars.keys().any(|name| is_it(name))
    }

    /// Puts what the program needs in front of it.
    ///
    /// # Panics
    /// When the program uses a name that the runtime doesn't have.
    pub fn link(self, script: &mut Script) {
        self.link_without(script, &|_| false);
    }

    /// The same as if nobody asked for these parts and functions, which shows how much they are. The script doesn't run then: where the program has
    /// such a function, there is a number.
    pub(crate) fn link_without(mut self, script: &mut Script, is_out: &dyn Fn(&str) -> bool) {
        self.parts = self.parts.without(is_out);
        let mut asked = Asked {
            vars: vec![false; script.vars.len()],
            fields: HashSet::new(),
        };
        for item in &script.items {
            asked.expr(&item.value);
        }
        walk::stmts(&mut asked, &script.start);
        for (var, _) in &script.exports {
            asked.vars[var.0 as usize] = true;
        }
        for (name, part) in NEEDS {
            let var = self.vars.get(name).filter(|_| !is_out(name));
            if !is_out(part.name()) && var.is_some_and(|var| asked.vars[var.0 as usize]) {
                self.parts.add(*part);
            }
        }
        let mut top: HashMap<Symbol, Var> = (self.vars.iter())
            .map(|(name, var)| (Symbol::new(name), *var))
            .collect();
        let mut found: Vec<Item> = Vec::new();
        let mut names = HashSet::new();
        // A program that was changed can still have a value from before.
        let reads =
            |field: &str| self.parts.has(Part::AGAIN) || asked.fields.contains(&Symbol::new(field));
        for (name, text) in MODULES {
            let text = with_parts(name, text, self.parts, &reads);
            let items = read::module(&text, &mut script.vars).unwrap_or_else(|(at, what)| {
                let line = text[..at].matches('\n').count() + 1;
                panic!("{name}.js, line {line} without the parts that aren't used: {what}")
            });
            for item in items {
                debug_assert!(
                    names.insert(item.name),
                    "`{}` is twice in the runtime",
                    item.name
                );
                let var = *top
                    .entry(item.name)
                    .or_insert_with(|| script.vars.add(item.name));
                found.push(Item {
                    var,
                    value: item.value,
                    at: Span::default(),
                    pure: true,
                });
            }
        }
        // What a look for changes has to look at.
        let flags = 1
            | u32::from(self.parts.has(Part::WATCH)) << 1
            | u32::from(self.parts.has(Part::ASYNC)) << 2;
        for item in &mut found {
            if script.vars.name(item.var).as_str() == "ALL" {
                item.value = Expr::Num(f64::from(flags));
            } else if script.vars.name(item.var).as_str() == "WORKS_AT" {
                item.value = crate::code::apart::address();
            } else if self.cuts_all && script.vars.name(item.var).as_str() == "CUT_ALL" {
                item.value = Expr::Bool(true);
            } else if let Some(id) = &self.id
                && script.vars.name(item.var).as_str() == "PROGRAM"
            {
                item.value = Expr::str(id);
            } else {
                scope::resolve(&mut item.value, &top, &script.vars);
            }
        }

        let mut by_var = vec![NONE; script.vars.len()];
        for (i, item) in found.iter().enumerate() {
            by_var[item.var.0 as usize] = i as u32;
        }
        let is_missing = |var: &Var| by_var[var.0 as usize] == NONE;
        if let Some((name, _)) = self.vars.iter().find(|(_, var)| is_missing(var)) {
            panic!("the runtime has no `{name}`");
        }
        let mut used = Used {
            by_var: &by_var,
            found: vec![false; found.len()],
            next: Vec::new(),
        };
        for item in &script.items {
            used.expr(&item.value);
        }
        walk::stmts(&mut used, &script.start);
        for (var, _) in &script.exports {
            used.var(*var);
        }
        let outs = self.vars.iter().filter(|(name, _)| is_out(name));
        let outs: Vec<Var> = outs.map(|(_, var)| *var).collect();
        let next = std::mem::take(&mut used.next).into_iter();
        let (outs, next): (Vec<usize>, Vec<usize>) =
            next.partition(|i| outs.contains(&found[*i].var));
        // The runtime itself can need them too.
        for i in &outs {
            used.found[*i] = false;
        }
        used.next = next;
        while let Some(i) = used.next.pop() {
            used.expr(&found[i].value);
        }
        let mut used = used.found;
        for i in outs {
            if !std::mem::replace(&mut used[i], true) {
                found[i].value = Expr::Num(0.0);
            }
        }
        let kept = found
            .into_iter()
            .zip(used)
            .filter_map(|(item, used)| used.then_some(item));
        let before = script.items.len();
        script.items.splice(0..0, kept);
        script.of_runtime = script.items.len() - before;
    }
}

/// The names of everything in some modules.
pub(crate) fn names_of(modules: &[&str]) -> std::collections::HashSet<Symbol> {
    let of = MODULES.iter().filter(|(name, _)| modules.contains(name));
    of.flat_map(|(name, text)| {
        let items = read::module(text, &mut Vars::default());
        items.unwrap_or_else(|(_, what)| panic!("{name}.js: {what}"))
    })
    .map(|item| item.name)
    .collect()
}

/// Which variables and properties something mentions.
struct Asked {
    vars: Vec<bool>,
    fields: HashSet<Symbol>,
}

impl Visit for Asked {
    fn expr(&mut self, e: &Expr) {
        match e {
            Expr::Var(var) => self.vars[var.0 as usize] = true,
            Expr::Member(_, name, _) => {
                self.fields.insert(name.text);
            }
            Expr::Object(props) => {
                for prop in props {
                    if let Prop::Named(name, _) | Prop::Getter(name, _) = prop {
                        self.fields.insert(name.text);
                    }
                }
            }
            _ => {}
        }
        walk::expr(self, e);
    }

    fn binding(&mut self, b: &Binding) {
        if let Binding::Object(parts) = b {
            self.fields.extend(parts.iter().map(|(name, ..)| name.text));
        }
        walk::binding(self, b);
    }
}

const NONE: u32 = u32::MAX;

/// Which items are needed, starting from others.
struct Used<'a> {
    /// The number of the item of each variable, or [`NONE`].
    by_var: &'a [u32],
    found: Vec<bool>,
    next: Vec<usize>,
}

impl Used<'_> {
    fn var(&mut self, var: Var) {
        let i = self.by_var[var.0 as usize];
        if i != NONE && !std::mem::replace(&mut self.found[i as usize], true) {
            self.next.push(i as usize);
        }
    }
}

impl Visit for Used<'_> {
    fn expr(&mut self, e: &Expr) {
        if let Expr::Var(var) = e {
            self.var(*var);
        }
        walk::expr(self, e);
    }
}

/// The text without the lines of other parts, and without those that end in `//?$field` if the program never names that field.
fn with_parts(name: &str, text: &str, parts: Parts, reads: &dyn Fn(&str) -> bool) -> String {
    let mut kept = String::with_capacity(text.len());
    for line in text.lines() {
        let part = line.rsplit_once("//?").map(|(_, part)| part.trim());
        // Comments may talk about it.
        let part = part
            .filter(|part| part.starts_with('$') || part.bytes().all(|b| b.is_ascii_uppercase()));
        if part.is_none_or(|part| match part.starts_with('$') {
            // Fields of the std begin with it themselves.
            true => reads(if part.starts_with("$_") {
                &part[1..]
            } else {
                part
            }),
            false => parts.has_name(part),
        }) {
            kept.push_str(line);
            kept.push('\n');
        }
    }
    // What the words become is in `part.js`, which means the document itself.
    if parts.has(Part::GUEST) && name != "part" {
        for (from, to) in WORDS {
            kept = kept.replace(from, to);
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of parts, and what follows from what, are the same as in the file that the runtime's own tools use.
    #[test]
    fn parts_are_those_of_the_runtime() {
        let names = include_str!("../runtime/names.js");
        let list = &names[names.find("export const parts").expect("a list of parts")..];
        let there: Vec<&str> = list
            .lines()
            .skip(1)
            .take_while(|line| *line != "};")
            .filter_map(|line| line.trim().split_once(':').map(|(name, _)| name))
            .collect();
        let here: Vec<&str> = Part::ALL.iter().map(|part| part.name()).collect();
        assert_eq!(there, here);
        let modules = names
            .split_once("export const modules = [")
            .and_then(|(_, rest)| rest.split_once(']'))
            .expect("a list of modules")
            .0;
        let there: Vec<&str> = (modules.split(','))
            .map(|name| name.trim().trim_matches('\''))
            .filter(|name| !name.is_empty())
            .collect();
        let here: Vec<&str> = MODULES.iter().map(|(name, _)| *name).collect();
        assert_eq!(there, here);
        let (_, words) = names.split_once("export const words = [").expect("words");
        let (words, _) = words.split_once("];").expect("their end");
        let here = WORDS
            .iter()
            .map(|(from, to)| format!("[{from:?}, {to:?}],"));
        let there = words.lines().map(str::trim).filter(|line| !line.is_empty());
        assert_eq!(there.collect::<Vec<_>>(), here.collect::<Vec<_>>());
    }

    #[test]
    fn layers_in_a_shadow_root_know_their_order() {
        for order in [[Part::GUEST, Part::LAYER], [Part::LAYER, Part::GUEST]] {
            let mut parts = Parts::default();
            order.into_iter().for_each(|part| parts.add(part));
            assert!(parts.has(Part::STACK));
        }
        let mut parts = Parts::default();
        parts.add(Part::LAYER);
        assert!(!parts.has(Part::STACK));
        parts = Parts::default();
        parts.add(Part::GUEST);
        assert!(!parts.has(Part::LAYER) && !parts.has(Part::STACK));
    }

    /// A part that nothing asks for is missing in every program, although the tests of the runtime itself are right.
    #[test]
    fn something_asks_for_every_part() {
        fn read(dir: &std::path::Path, all: &mut String) {
            for entry in std::fs::read_dir(dir).expect("the sources") {
                let path = entry.expect("a file").path();
                if path.is_dir() {
                    read(&path, all);
                } else if !path.ends_with("src/runtime.rs") {
                    all.push_str(&std::fs::read_to_string(&path).expect("text"));
                }
            }
        }
        let mut sources = String::new();
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        read(&dir, &mut sources);
        let mut asked = Parts::default();
        for part in Part::ALL {
            let name = part.name();
            let is_named = |of: &str| {
                sources
                    .match_indices(&format!("{of}::{name}"))
                    .any(|(at, found)| {
                        let next = sources[at + found.len()..].chars().next();
                        !next.is_some_and(|c| c.is_ascii_uppercase())
                    })
            };
            if NEEDS.iter().any(|(_, needed)| needed == part) || is_named("Part") || is_named("Of")
            {
                asked.add(*part);
            }
        }
        let missing: Vec<&str> = (Part::ALL.iter())
            .filter(|part| !asked.has(**part))
            .map(|part| part.name())
            .collect();
        assert!(missing.is_empty(), "nothing asks for {missing:?}");
    }

    /// The texts in single quotes of `export const NAME = […];` in a module.
    fn words_of(module: &str, name: &str) -> Vec<&'static str> {
        let (_, text) = MODULES
            .iter()
            .find(|(of, _)| *of == module)
            .expect("a module");
        let (_, list) = text
            .split_once(&format!("export const {name} = ["))
            .expect("a list");
        let (list, _) = list.split_once("];").expect("its end");
        list.split('\'').skip(1).step_by(2).collect()
    }

    #[test]
    fn lists_are_those_of_the_generator() {
        let roles: Vec<&str> = mosaic_abi::Role::ALL
            .iter()
            .map(|role| role.name())
            .collect();
        assert_eq!(words_of("hands", "ROLES"), roles);
        let kinds = crate::code::view::INPUT_KINDS.map(|(mode, fill)| match fill {
            "" => mode.to_owned(),
            _ => format!("{mode},{fill}"),
        });
        assert_eq!(words_of("field", "INPUT_KINDS"), kinds);
    }

    /// Words that nothing has anymore would stay in the list for ever.
    #[test]
    fn words_exist() {
        for (from, _) in WORDS {
            let mut modules = MODULES.iter().filter(|(name, _)| *name != "part");
            assert!(modules.any(|(_, text)| text.contains(from)), "`{from}`");
        }
    }

    /// `goesTo` in place of `e.relatedTarget` would find nothing of the page there.
    #[test]
    fn words_stay_where_others_are_explained() {
        let mut parts = Parts::default();
        parts.add(Part::GUEST);
        let mut modules = MODULES.iter();
        let (name, text) = modules.find(|(name, _)| *name == "part").expect("it");
        let kept = with_parts(name, text, parts, &|_| true);
        assert!(kept.lines().all(|line| text.contains(line)));
    }

    #[test]
    fn needs_exist() {
        let mut runtime = Runtime::default();
        let mut script = Script::default();
        for (name, _) in NEEDS {
            let var = runtime.var(&mut script.vars, name);
            script.exports.push((var, Symbol::new(name)));
        }
        runtime.link(&mut script);
        assert!(script.items.len() > NEEDS.len());
    }
}
