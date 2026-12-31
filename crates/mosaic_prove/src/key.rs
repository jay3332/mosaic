//! When an answer from before still counts.
//!
//! An answer depends on the component with its `spec`s, on every declaration that the component uses, and on how the prover works. A [`Key`] is a
//! hash of all that. Tools store answers under it and ask again only when it changes.

use std::collections::HashMap;
use std::fmt::Write as _;

use mosaic_abi::TEXT_SIZES;
use mosaic_base::Idx;
use mosaic_ir::visit::{Visitor, read};
use mosaic_ir::{
    CellKind, Code, CompId, ContextId, Expr, FuncId, GlobalId, KernelId, Program, RefinedId,
    ServiceId, ThemeId, TokenId, Ty, TyId, print,
};

use crate::prove::Prover;

/// Goes up whenever the prover can answer a question about the same program in another way.
const VERSION: u32 = 4;

/// Identifies the question that an answer belongs to. It is the same on every machine.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Key {
    /// The same for programs that differ in names of files, positions, comments and layout of the source only. Then what was proved is
    /// still proved.
    pub meaning: u128,
    /// The same if all positions are too. Then everything in an answer still counts, also the places that it points at.
    pub exact: u128,
}

impl Prover<'_> {
    /// Identifies the answers to the `spec`s of a component. `more` is about what [`crate::spec::MoreFacts`] says, for example a version and what
    /// it depends on besides the program.
    pub fn key(&self, comp: CompId, more: &str) -> Key {
        let mut uses = Uses::new(self.program);
        uses.reach(Part::Comp(comp));
        uses.environment();
        let mut index = 0;
        while let Some(part) = uses.parts.get(index).copied() {
            uses.describe(part);
            index += 1;
        }
        let about = format!("{VERSION} {} {more:?}\n", self.options.steps);
        Key {
            meaning: hash(&[&about, &renumbered(&uses.text)]),
            exact: hash(&[&about, &uses.text, &uses.places]),
        }
    }

    /// Identifies the answers about a kernel.
    pub fn kernel_key(&self, id: KernelId) -> Key {
        let kernel = &self.program.kernels[id];
        let mut uses = Uses::new(self.program);
        uses.reach(Part::Func(kernel.reference));
        for (_, func) in &kernel.impls {
            uses.reach(Part::Func(*func));
        }
        let mut index = 0;
        while let Some(part) = uses.parts.get(index).copied() {
            uses.describe(part);
            index += 1;
        }
        let versions = kernel.impls.iter().map(|(name, _)| name.as_str());
        let versions: Vec<&str> = versions.collect();
        let about = format!("{VERSION} {:?} {versions:?}\n", kernel.verify);
        Key {
            meaning: hash(&[&about, &renumbered(&uses.text)]),
            exact: hash(&[&about, &uses.text, &uses.places]),
        }
    }
}

/// A hash of what a function does, with everything that it uses. Programs that only differ elsewhere have the same.
pub(crate) fn meaning_of(program: &Program, func: FuncId) -> u128 {
    let mut uses = Uses::new(program);
    uses.reach(Part::Func(func));
    let mut index = 0;
    while let Some(part) = uses.parts.get(index).copied() {
        uses.describe(part);
        if let Part::Func(id) = part
            && let func = &program.funcs[id]
            && let Some((comp, _)) = func.owner
        {
            for (cell, known) in program.comps[comp].cells.iter_enumerated() {
                if let CellKind::Computed(code) | CellKind::Let(code) = &known.kind
                    && func.reads.contains(cell.index())
                {
                    uses.code(code);
                }
            }
        }
        index += 1;
    }
    hash(&[&renumbered(&uses.text)])
}

/// A declaration.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Part {
    Comp(CompId),
    Func(FuncId),
    Global(GlobalId),
    Token(TokenId),
    Context(ContextId),
    Service(ServiceId),
    Type(TyId),
}

/// Collects everything that a component uses.
struct Uses<'p> {
    program: &'p Program,
    /// In the order they were found.
    parts: Vec<Part>,
    known: HashMap<Part, usize>,
    /// All of them as text.
    text: String,
    /// The same with everything that `text` leaves out.
    places: String,
}

impl<'p> Uses<'p> {
    fn new(program: &'p Program) -> Self {
        Self {
            program,
            parts: Vec::new(),
            known: HashMap::new(),
            text: String::new(),
            places: String::new(),
        }
    }

    fn reach(&mut self, part: Part) {
        if !self.known.contains_key(&part) {
            self.known.insert(part, self.parts.len());
            self.parts.push(part);
        }
    }

    /// What the prover looks at without being told by the component: which themes there are, which of them are dark, and what texts
    /// and the window look like if nothing else is said.
    fn environment(&mut self) {
        let program = self.program;
        for theme in &program.themes {
            self.say(format_args!("theme {}", theme.name));
        }
        for laid in &program.laid {
            let [around, theme] = [laid.around, laid.theme].map(|(id, form)| (id.0, form));
            self.say(format_args!("{theme:?} on {around:?} is {}", laid.gives.0));
        }
        if let Some(app) = &program.app {
            for theme in [app.theme, app.dark_theme] {
                self.say(format_args!("may use {}", program.themes[theme].name));
            }
            if app.follows_text_size {
                self.say(format_args!("text in {TEXT_SIZES:?}"));
            }
        }
        let is_used = |name: &str| {
            matches!(
                name,
                "look.dark" | "color.text" | "font.body" | "color.surface"
            )
        };
        let tokens = program.tokens.iter_enumerated();
        for (id, _) in tokens.filter(|(_, token)| is_used(token.name.as_str())) {
            self.reach(Part::Token(id));
        }
    }

    fn say(&mut self, text: std::fmt::Arguments<'_>) {
        writeln!(self.text, "{text}").expect("strings don't fail");
    }

    fn place(&mut self, what: &dyn std::fmt::Debug) {
        writeln!(self.places, "{what:?}").expect("strings don't fail");
    }

    fn code(&mut self, code: &Code) {
        let text = print::expr(self.program, None, &code.locals, &code.expr);
        self.say(format_args!("{text}"));
        self.place(code);
        Visitor::code(self, code);
    }

    fn value(&mut self, value: &Expr) {
        let text = print::expr(self.program, None, &Default::default(), value);
        self.say(format_args!("{text}"));
        self.place(value);
        Visitor::expr(self, value);
    }

    fn describe(&mut self, part: Part) {
        let program = self.program;
        match part {
            Part::Comp(id) => {
                let comp = &program.comps[id];
                self.say(format_args!("{}", print::component(program, id)));
                self.place(comp);
                self.component(comp);
            }
            Part::Func(id) => {
                let func = &program.funcs[id];
                self.say(format_args!("{}", print::func(program, id)));
                self.place(func);
                self.func(func);
            }
            Part::Global(id) => {
                let global = &program.globals[id];
                self.say(format_args!("const {}", global.name));
                self.ty(&global.ty);
                self.code(&global.value);
            }
            Part::Token(id) => {
                let token = &program.tokens[id];
                self.say(format_args!("token {}", token.name));
                self.ty(&token.ty);
                let values = program
                    .themes
                    .iter()
                    .filter_map(|theme| theme.values.get(id));
                for value in values.chain(&token.derived) {
                    self.value(value);
                }
            }
            Part::Context(id) => {
                let context = &program.contexts[id];
                self.say(format_args!("context {}", context.name));
                self.ty(&context.ty);
                self.code(&context.default);
            }
            Part::Service(id) => {
                let service = &program.services[id];
                self.say(format_args!("service {}", service.name));
                for method in &service.methods {
                    self.reach(Part::Func(*method));
                }
                for (name, ty) in &service.cells {
                    self.say(format_args!("{name}"));
                    self.ty(ty);
                }
                if let Some(comp) = service.default {
                    self.say(format_args!("default {}", program.comps[comp].path));
                    self.reach(Part::Comp(comp));
                }
            }
            Part::Type(id) => self.describe_type(id),
        }
    }

    fn describe_type(&mut self, id: TyId) {
        let program = self.program;
        self.say(format_args!("type {}", print::ty(program, id)));
        match program.types.get(id) {
            Ty::Struct(id, args) => {
                let of = &program.structs[*id];
                for field in &of.fields {
                    self.say(format_args!(
                        "{}: {}",
                        field.name,
                        print::ty(program, field.ty)
                    ));
                    self.ty(&field.ty);
                }
                // Then the languages that somebody can have matter.
                if program.lang.structs.contains(&("Locale".into(), *id)) {
                    self.say(format_args!("speaks {:?}", program.languages));
                }
                args.iter().for_each(|ty| self.ty(ty));
            }
            Ty::Enum(id, args) => {
                let of = &program.enums[*id];
                for case in &of.cases {
                    self.say(format_args!("case {}", case.name));
                    for (name, ty) in &case.payload {
                        self.say(format_args!("{name:?}: {}", print::ty(program, *ty)));
                        self.ty(ty);
                    }
                }
                args.iter().for_each(|ty| self.ty(ty));
            }
            Ty::Refined(id) => self.refined_id(id),
            Ty::Optional(ty) | Ty::List(ty) | Ty::Set(ty) | Ty::Task(ty) => self.ty(ty),
            Ty::Map(key, value) => {
                self.ty(key);
                self.ty(value);
            }
            Ty::Tuple(parts) => parts.iter().for_each(|ty| self.ty(ty)),
            Ty::Func { params, ret, .. } => {
                params.iter().for_each(|ty| self.ty(ty));
                self.ty(ret);
            }
            Ty::Service(service, comp) => {
                self.reach(Part::Service(*service));
                self.reach(Part::Comp(*comp));
            }
            Ty::Rendered(comp) | Ty::StateRef(comp) | Ty::TransitionRef(comp) => {
                self.reach(Part::Comp(*comp));
            }
            _ => {}
        }
    }
}

impl Visitor for Uses<'_> {
    fn ty(&mut self, id: &TyId) {
        self.reach(Part::Type(*id));
    }

    fn func_id(&mut self, id: &FuncId, args: Option<&Vec<TyId>>) {
        self.reach(Part::Func(*id));
        read::walk_type_args(self, args);
    }

    fn comp_id(&mut self, id: &CompId, args: Option<&Vec<TyId>>) {
        self.reach(Part::Comp(*id));
        read::walk_type_args(self, args);
    }

    fn global_id(&mut self, id: &GlobalId) {
        self.reach(Part::Global(*id));
    }

    fn token_id(&mut self, id: &TokenId) {
        self.reach(Part::Token(*id));
    }

    fn theme_id(&mut self, id: &ThemeId) {
        // Another theme for a part of a component: any of its tokens counts.
        self.say(format_args!("uses {}", self.program.themes[*id].name));
        for (token, _) in self.program.tokens.iter_enumerated() {
            self.reach(Part::Token(token));
        }
    }

    fn refined_id(&mut self, id: &RefinedId) {
        let refined = &self.program.refined[*id];
        self.ty(&refined.base);
        self.reach(Part::Func(refined.condition));
    }

    fn service_id(&mut self, id: &ServiceId) {
        self.reach(Part::Service(*id));
    }

    fn context_id(&mut self, id: &ContextId) {
        self.reach(Part::Context(*id));
    }
}

/// The text with functions numbered in the order in which they appear, since the numbers that a program gives them change with every other
/// function in it. Strings and characters stay as they are.
fn renumbered(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut numbers: HashMap<&str, usize> = HashMap::new();
    let mut rest = text;
    while let Some(at) = rest.find(['"', '\'', '#']) {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let length = match from.as_bytes()[0] {
            b'"' => quoted(from, '"'),
            b'\'' => quoted(from, '\''),
            _ => {
                let digits = from[1..].bytes().take_while(u8::is_ascii_digit).count();
                let is_name = |c: char| c.is_alphanumeric() || c == '_';
                let start = before.rfind(|c| !is_name(c)).map_or(0, |i| {
                    i + before[i..].chars().next().map_or(1, char::len_utf8)
                });
                if digits > 0 && start < before.len() {
                    let next = numbers.len();
                    let number = *numbers.entry(&rest[start..=at + digits]).or_insert(next);
                    write!(out, "#{number}").expect("strings don't fail");
                    rest = &from[1 + digits..];
                    continue;
                }
                1
            }
        };
        out.push_str(&from[..length]);
        rest = &from[length..];
    }
    out.push_str(rest);
    out
}

/// The length of a string or character with its quotes, or that of the quote if it isn't closed on the same line.
fn quoted(text: &str, quote: char) -> usize {
    let mut chars = text.char_indices().skip(1);
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '\n' => break,
            c if c == quote => return at + 1,
            _ => {}
        }
    }
    1
}

/// FNV-1a with 128 bits, over the parts and their lengths.
pub(crate) fn hash(parts: &[&str]) -> u128 {
    const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
    let mut hash: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    let mut add = |bytes: &[u8]| {
        for byte in bytes {
            hash = (hash ^ u128::from(*byte)).wrapping_mul(PRIME);
        }
    };
    for part in parts {
        add(&(part.len() as u64).to_le_bytes());
        add(part.as_bytes());
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn functions_are_numbered_by_appearance() {
        let a = renumbered("call f#12(g#7) then f#12 \"f#12\" '\\'' 'a' h#3");
        assert_eq!(a, "call f#0(g#1) then f#0 \"f#12\" '\\'' 'a' h#2");
        let b = renumbered("call f#13(g#8) then f#13 \"f#12\" '\\'' 'a' h#4");
        assert_eq!(a, b);
        // Which one is called matters, and so do strings.
        assert_ne!(
            a,
            renumbered("call f#12(g#7) then g#7 \"f#12\" '\\'' 'a' h#3")
        );
        assert_ne!(
            a,
            renumbered("call f#12(g#7) then f#12 \"f#13\" '\\'' 'a' h#3")
        );
        assert_eq!(renumbered("#12 a# x"), "#12 a# x");
    }

    #[test]
    fn parts_dont_run_into_each_other() {
        assert_ne!(hash(&["ab", "c"]), hash(&["a", "bc"]));
        assert_eq!(hash(&[]), 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d);
    }
}
