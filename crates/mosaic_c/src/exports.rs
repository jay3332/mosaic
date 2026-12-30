//! What a library offers to programs in other languages, for `mosaic build --lib`.

use mosaic_base::{Diagnostic, IndexVec, Span, Symbol};
use mosaic_ir::{CompId, Expr, ExprKind, Func, FuncBody, FuncId, LocalId, Program, Test};

use crate::maps::HashMap;
use crate::names;

/// The components and functions that other programs use. `mosaic_check::exports` finds them.
#[derive(Clone, Debug, Default)]
pub struct Exports {
    /// The name of the library, as in `libmusic.so` and `music.h`. Names of functions and structs begin with it.
    pub name: String,
    /// Components without type parameters.
    pub comps: Vec<CompId>,
    /// Functions without type parameters, instances and services, that don't wait.
    pub funcs: Vec<FuncId>,
    /// The library can open windows.
    pub has_windows: bool,
    /// The package of the classes in Java that a library for Android has around everything: `mosaic.music`.
    pub java: Option<String>,
}

/// Words of C++ that a name in a header can't be. Those of C have a `_` already.
const WORDS: &[&str] = &[
    "alignas",
    "alignof",
    "and",
    "and_eq",
    "bitand",
    "bitor",
    "catch",
    "class",
    "compl",
    "concept",
    "const_cast",
    "consteval",
    "constexpr",
    "constinit",
    "co_await",
    "co_return",
    "co_yield",
    "decltype",
    "delete",
    "dynamic_cast",
    "explicit",
    "export",
    "friend",
    "mutable",
    "namespace",
    "new",
    "noexcept",
    "not",
    "not_eq",
    "nullptr",
    "operator",
    "or",
    "or_eq",
    "private",
    "protected",
    "public",
    "reinterpret_cast",
    "requires",
    "static_assert",
    "static_cast",
    "template",
    "this",
    "thread_local",
    "throw",
    "try",
    "typeid",
    "typename",
    "using",
    "virtual",
    "xor",
    "xor_eq",
];

/// The name of a parameter or a field in a header.
pub(crate) fn part(name: &str) -> String {
    let mut name = names::member(name);
    if WORDS.contains(&name.as_str()) {
        name.push('_');
    }
    name
}

/// The name without that of its module.
pub(crate) fn last(name: Symbol) -> String {
    let name = name.as_str();
    name.rsplit('.').next().unwrap_or(name).to_owned()
}

/// `track_row` for `TrackRow`, and `url_field` for `URLField`.
pub(crate) fn snake(name: &str) -> String {
    let letters: Vec<char> = name.chars().collect();
    let mut out = String::with_capacity(name.len() + 4);
    for (i, c) in letters.iter().enumerate() {
        let before = i.checked_sub(1).map(|at| letters[at]);
        let starts = c.is_uppercase()
            && before.is_some_and(|before| {
                let ends_a_word = letters.get(i + 1).is_some_and(|next| next.is_lowercase());
                before != '_' && (!before.is_uppercase() || ends_a_word)
            });
        if starts {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    names::plain(&out)
}

impl Exports {
    /// The name of a component in C.
    pub(crate) fn comp_name(&self, program: &Program, comp: CompId) -> String {
        part(&snake(&last(program.comps[comp].name)))
    }

    /// The name of a function or struct.
    pub(crate) fn name_of(&self, name: Symbol) -> String {
        format!("{}_{}", names::plain(&self.name), snake(&last(name)))
    }

    /// Everything that the header can have, with where it is declared.
    fn names(&self, program: &Program) -> Vec<(String, Span)> {
        let mut all = Vec::new();
        for id in &self.comps {
            let (comp, name) = (&program.comps[*id], self.comp_name(program, *id));
            for end in ["new", "free", "view"] {
                all.push((format!("{name}_{end}"), comp.span));
            }
            for prop in &comp.props {
                let cell = &comp.cells[prop.cell];
                all.push((format!("{name}_set_{}", cell.name), cell.span));
            }
            let events = comp.events.iter();
            all.extend(events.map(|event| (format!("{name}_on_{}", event.name), comp.span)));
            all.push((name, comp.span));
        }
        let funcs = self.funcs.iter().map(|func| &program.funcs[*func]);
        all.extend(funcs.map(|func| (self.name_of(func.name), func.span)));
        all
    }

    /// The names that nothing else in the C of the program has.
    pub(crate) fn reserved(&self, program: &Program) -> Vec<String> {
        let names = self.names(program).into_iter().map(|(name, _)| name);
        let structs = program.structs.iter().map(|of| self.name_of(of.name));
        let enums = program.enums.iter().flat_map(|of| {
            let name = self.name_of(of.name);
            let cases = of.cases.iter();
            let mut all: Vec<String> = cases
                .map(|case| format!("{name}_{}", snake(case.name.as_str())).to_uppercase())
                .collect();
            all.push(name);
            all
        });
        names.chain(structs).chain(enums).collect()
    }

    /// Two exports with one name.
    pub(crate) fn same_names(&self, program: &Program) -> Option<Diagnostic> {
        let mut seen: HashMap<String, Span> = HashMap::default();
        for (name, span) in self.names(program) {
            if let Some(first) = seen.insert(name.clone(), span) {
                let message = format!("two exports of the library are called `{name}` in C");
                return Some(
                    Diagnostic::error("export.name", span, message)
                        .label(first, "the first one is here"),
                );
            }
        }
        None
    }
}

/// Puts a function around each that is exported, which nobody in the program calls. So it is known that these get any values from outside, whatever
/// the program gives them itself. They stay in the program like tests, until [`take`] has them.
pub(crate) fn keep(program: &mut Program, funcs: &[FuncId]) {
    program.tests.clear();
    for func in funcs {
        let of = &program.funcs[*func];
        let span = of.span;
        let params = of.locals.iter().take(of.params as usize);
        let locals: IndexVec<LocalId, _> = params.cloned().collect();
        let args = locals.iter_enumerated().map(|(id, local)| Expr {
            kind: ExprKind::Local(id),
            ty: local.ty,
            span,
        });
        let body = Expr {
            kind: ExprKind::Call(*func, Vec::new(), args.collect()),
            ty: of.ret,
            span,
        };
        let made = Func {
            defaults: vec![None; locals.len()],
            locals,
            body: FuncBody::Expr(body),
            ..of.clone()
        };
        let name = last(of.name);
        let func = program.funcs.push(made);
        program.tests.push(Test {
            name,
            func,
            services: Vec::new(),
            contexts: Vec::new(),
            span,
        });
    }
}

/// The functions that [`keep`] has made, after everything else was taken out of the program.
pub(crate) fn take(program: &mut Program) -> Vec<FuncId> {
    let kept = std::mem::take(&mut program.tests);
    kept.into_iter().map(|test| test.func).collect()
}

#[cfg(test)]
mod tests {
    use super::{part, snake};

    #[test]
    fn names_in_other_languages() {
        let all = ["TrackRow", "App", "URLField", "HTTPServerView", "Row2"];
        let given = all.map(snake);
        assert_eq!(
            given,
            ["track_row", "app", "url_field", "http_server_view", "row2"]
        );
        assert_eq!(
            ["title", "default", "class"].map(part),
            ["title", "default_", "class_"]
        );
    }
}
