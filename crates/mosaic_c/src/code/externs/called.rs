//! Function values that go to C. A parameter of a function type is two in C: a pointer to a function, and a `void *` right behind it, which C gives
//! back as the first or the last argument. The file for the library has functions with both shapes, and the C compiler takes the one that fits
//! the header. They list their arguments, and the runtime calls the function value, at once or in a turn of its own.

use std::fmt::Write;

use mosaic_ir::{FuncId, TyId};

use super::c::{COUNTS, Foreign, Wire, behind, other_64_bits};
use crate::code::quoted;
use crate::context::Cx;
use crate::items::{Item, Needs};

/// The most signatures that a header is compared with. Each parameter that can have several types multiplies them.
const MOST: usize = 256;

/// Where C puts the `void *`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum With {
    First,
    Last,
    /// The library has none.
    Missing,
}

/// A type that a pointer to a function can have in the header.
#[derive(Clone)]
struct Shape {
    text: String,
    /// Which of the types for counts is in it, if any.
    count: Option<usize>,
}

impl Cx<'_> {
    /// How a function value crosses the border to C.
    pub(super) fn called_wire(&self, ty: TyId) -> Option<Wire> {
        let (params, ret) = self.function_parts(ty)?;
        let takes = params.iter().all(|ty| {
            let wire = self.wire(*ty);
            wire.is_some_and(|wire| !matches!(wire, Wire::Struct(_) | Wire::Copied { .. }))
        });
        let gives = self.result_name(ret).is_none()
            || matches!(
                self.wire(ret),
                Some(Wire::Plain(_) | Wire::Handle { optional: true, .. })
            );
        (takes && gives).then_some(Wire::Called(self.layouts.base(ty)))
    }

    /// How everything crosses that a function value takes, and what it gives.
    pub(super) fn called_parts(&self, ty: TyId) -> (Vec<Wire>, Option<Wire>) {
        let Some((params, ret)) = self.function_parts(ty) else {
            return (Vec::new(), None);
        };
        let params = params.iter().filter_map(|ty| self.wire(*ty)).collect();
        let ret = self.result_name(ret).and_then(|_| self.wire(ret));
        (params, ret)
    }

    /// An expression that makes the `mos_callback` for a function value.
    pub(super) fn new_called(
        &self,
        needs: &mut Needs,
        func: FuncId,
        ty: TyId,
        value: &str,
        is_kept: bool,
    ) -> String {
        needs.add(Item::Callback(self.layouts.base(ty)));
        let has_result = self.called_parts(ty).1.is_some();
        format!(
            "mos_callback_for_c(&{value}->head, {}_called, {has_result}, {is_kept}, {}, at)",
            self.layouts.name(ty),
            quoted(self.program.funcs[func].name.as_str())
        )
    }

    /// Statements after a call, for what C goes on using. `given` says where each value is that the call gives, and `place` where an argument
    /// is. The handles that come out of the call hold it, or else the first one that went in, if there is any.
    pub(super) fn holds(
        &self,
        foreign: &Foreign,
        func: FuncId,
        given: &[(&Wire, String)],
        place: impl Fn(&str, TyId) -> String,
        callback: impl Fn(&str) -> String,
    ) -> String {
        if !foreign.keeps.contains(&true) {
            return String::new();
        }
        let handles = |wire: &Wire, place: &str| {
            let mut inside = Vec::new();
            self.inside(wire, place, &mut inside);
            inside.retain(|(wire, _)| matches!(wire, Wire::Handle { .. }));
            inside
        };
        let gives = given.iter().flat_map(|(wire, place)| handles(wire, place));
        let mut owners: Vec<String> = gives.map(|(_, place)| place).collect();
        if owners.is_empty() {
            let gets = foreign.params.iter().filter(|p| !p.3);
            let gets = gets.filter(|p| !self.is_closed_by(func, &p.2));
            let all: Vec<_> = gets
                .flat_map(|(name, ty, wire, _)| handles(wire, &place(name, *ty)))
                .collect();
            let first = all
                .iter()
                .rev()
                .fold("NULL".to_owned(), |rest, (wire, at)| {
                    match matches!(wire, Wire::Handle { optional: true, .. }) {
                        true => format!("{at} ? {at} : {rest}"),
                        false => at.clone(),
                    }
                });
            owners.push(first);
        }
        let mut out = String::new();
        for (i, (name, ty, wire, _)) in foreign.params.iter().enumerate() {
            if !foreign.is_kept(i) {
                continue;
            }
            let value = place(name, *ty);
            for owner in &owners {
                _ = match wire {
                    Wire::Items(_) => writeln!(
                        out,
                        "  mos_foreign_hold_list({owner}, {value}, sizeof *{value}->at);"
                    ),
                    Wire::Called(_) => writeln!(
                        out,
                        "  mos_foreign_hold_callback({owner}, {});",
                        callback(name)
                    ),
                    _ => writeln!(out, "  mos_foreign_hold_str({owner}, {value});"),
                };
            }
        }
        out
    }

    /// The types that a pointer to a function can have in the header, the most likely ones first.
    fn shapes(&self, ty: TyId, with: With) -> Vec<Shape> {
        let (params, ret) = self.called_parts(ty);
        let has_count = params.iter().any(|wire| matches!(wire, Wire::Items(_)));
        let rets = match &ret {
            None => vec!["void".to_owned()],
            Some(wire) => self.forms(wire, false),
        };
        let counts = if has_count { COUNTS.len() } else { 1 };
        let mut found: Vec<Shape> = Vec::new();
        for (count, count_ty) in COUNTS[..counts].iter().enumerate() {
            let mut lists: Vec<Vec<String>> = params
                .iter()
                .map(|wire| {
                    let mut forms = self.forms(wire, false);
                    if matches!(wire, Wire::Items(_)) {
                        for form in &mut forms {
                            *form = format!("{form}, {count_ty}");
                        }
                    }
                    forms
                })
                .collect();
            match with {
                With::First => lists.insert(0, vec!["void *".into()]),
                With::Last => lists.push(vec!["void *".into()]),
                With::Missing => {}
            }
            lists.push(rets.clone());
            for mut parts in all_of(lists, MOST / counts) {
                let ret = parts.pop().unwrap_or_default();
                if parts.is_empty() {
                    parts.push("void".into());
                }
                let text = format!("{ret} (*)({})", parts.join(", "));
                if found.iter().all(|shape| shape.text != text) {
                    let count = has_count.then_some(count);
                    found.push(Shape { text, count });
                }
            }
        }
        found
    }

    /// The types that a value of the program can have in a header. An address of characters can be one of four.
    pub(super) fn forms(&self, wire: &Wire, is_out: bool) -> Vec<String> {
        let mut forms: Vec<String> = match wire {
            Wire::Plain(ty) => [Some(*ty), other_64_bits(ty)]
                .into_iter()
                .flatten()
                .map(str::to_owned)
                .collect(),
            Wire::Text { .. } => {
                let [a, b, c, d] = behind(wire);
                vec![b, a, d, c]
            }
            Wire::Items(ty) | Wire::Copied { item: ty, .. } => {
                let mut names = vec![*ty];
                names.extend(other_64_bits(ty));
                if matches!(*ty, "uint8_t" | "int8_t") {
                    names.push("char");
                }
                names.push("void");
                let forms = |name: &str| [format!("const {name} *"), format!("{name} *")];
                names.into_iter().flat_map(forms).collect()
            }
            Wire::Handle { of, .. } => vec![self.foreign_ty(*of)],
            Wire::Struct(id) => vec![self.program.structs[*id].name.as_str().to_owned()],
            Wire::Case { of, .. } => vec![self.case_ty(*of).to_owned()],
            Wire::Called(ty) => {
                let mut all = self.shapes(*ty, With::First);
                let last = self.shapes(*ty, With::Last);
                for shape in last {
                    if all.iter().all(|known| known.text != shape.text) {
                        all.push(shape);
                    }
                }
                let text = |shape: Shape| format!("{}, void *", shape.text);
                all.into_iter().map(text).collect()
            }
        };
        if is_out {
            forms.iter_mut().for_each(|form| form.push_str(" *"));
        }
        forms
    }

    /// The types with which a header can have a function, each with that of its parameter `p`. `ret` is what it gives, and `is_whole` says that
    /// there is a `void *` behind that parameter.
    fn signatures(
        &self,
        foreign: &Foreign,
        p: usize,
        shapes: &[Shape],
        ret: &str,
        is_whole: bool,
    ) -> Vec<(String, Shape)> {
        let has_count = foreign.params.iter().any(|p| matches!(p.2, Wire::Items(_)));
        let counts = if has_count { COUNTS.len() } else { 1 };
        // The type of this parameter is the position of its shape until all are there.
        let positions: Vec<String> = (0..shapes.len()).map(|i| i.to_string()).collect();
        let mut found: Vec<(String, Shape)> = Vec::new();
        for count in &COUNTS[..counts] {
            let lists = foreign.params.iter().enumerate();
            let lists = lists.map(|(i, (_, _, wire, is_out))| {
                if i == p {
                    return positions.clone();
                }
                let mut forms = self.forms(wire, *is_out);
                if matches!(wire, Wire::Items(_)) && !is_out {
                    for form in &mut forms {
                        *form = format!("{form}, {count}");
                    }
                }
                forms
            });
            for mut parts in all_of(lists.collect(), MOST / counts) {
                let Some(shape) = parts[p].parse::<usize>().ok().and_then(|i| shapes.get(i)) else {
                    continue;
                };
                parts[p] = match is_whole {
                    true => format!("{}, void *", shape.text),
                    false => shape.text.clone(),
                };
                let text = format!("{ret} (*)({})", parts.join(", "));
                if found.iter().all(|(known, _)| *known != text) {
                    found.push((text, shape.clone()));
                }
            }
        }
        found
    }

    /// What a function in C gives, whatever that is: the type of a call with zeros, which never runs.
    fn ret_in_header(&self, foreign: &Foreign) -> String {
        let zeros = foreign
            .params
            .iter()
            .map(|(_, _, wire, is_out)| match wire {
                _ if *is_out => "0".to_owned(),
                Wire::Items(_) | Wire::Called(_) => "0, 0".into(),
                Wire::Handle { of, .. } => format!("({})0", self.foreign_ty(*of)),
                Wire::Struct(id) => format!("({}){{0}}", self.program.structs[*id].name),
                Wire::Case { of, .. } => format!("({})0", self.case_ty(*of)),
                Wire::Plain(_) | Wire::Text { .. } | Wire::Copied { .. } => "0".into(),
            });
        let zeros: Vec<String> = zeros.collect();
        format!("__typeof__({}({}))", foreign.name, zeros.join(", "))
    }

    /// The functions that C calls in the place of function values, and macros that choose between them. Behind them are questions for the C
    /// compiler that say more than the mistakes it would find by itself.
    pub(super) fn called_text(&self, foreign: &Foreign) -> (String, String) {
        let (mut text, mut asks) = (String::new(), String::new());
        for (p, (name, _, wire, _)) in foreign.params.iter().enumerate() {
            let Wire::Called(ty) = wire else { continue };
            let start = format!("{}_{name}", foreign.link_name);
            let first = self.shapes(*ty, With::First);
            let last = self.shapes(*ty, With::Last);
            let mut counts: Vec<Option<usize>> = first.iter().map(|shape| shape.count).collect();
            counts.dedup();
            for count in counts {
                text += &self.called_functions(foreign, p, *ty, &start, count);
            }
            let ret = self.ret_in_header(foreign);
            let first = self.signatures(foreign, p, &first, &ret, true);
            let last = self.signatures(foreign, p, &last, &ret, true);
            let choices = |all: &[(String, Shape)], way: &str| {
                let choice = |(signature, shape): &(String, Shape)| {
                    let name = named(&start, way, shape.count);
                    format!("{signature}: ({})(void (*)(void)){name}, ", shape.text)
                };
                all.iter().map(choice).collect::<String>()
            };
            let otherwise = named(
                &start,
                "last",
                last.first().and_then(|(_, shape)| shape.count),
            );
            _ = writeln!(
                text,
                "#define {start}_called _Generic(&{0}, {1}default: _Generic(&{0}, {2}default: {otherwise}))",
                foreign.name,
                choices(&first, "first"),
                choices(&last, "last")
            );
            let shown = foreign.shown(name);
            asks += &self.asks_for_context(foreign, p, *ty, shown);
            if !self.called_parts(*ty).0.is_empty() {
                let is_one = |all: &[(String, Shape)]| {
                    let all: String = all.iter().map(|(ty, _)| format!("{ty}: 1, ")).collect();
                    format!("_Generic(&{}, {all}default: 0)", foreign.name)
                };
                let message = format!(
                    "the function for `{}` gets a `void *` as the first and as the last argument, so nobody knows whose `{shown}` is called",
                    foreign.name
                );
                _ = write!(
                    asks,
                    "_Static_assert({} + {} < 2, {}); ",
                    is_one(&first),
                    is_one(&last),
                    quoted(&message)
                );
            }
        }
        (text, asks)
    }

    /// Finds a function of a library that has no `void *` behind the function that it gets, or gives none back.
    fn asks_for_context(&self, foreign: &Foreign, p: usize, ty: TyId, shown: &str) -> String {
        let without = self.shapes(ty, With::Missing);
        let first = self.shapes(ty, With::First);
        let last = self.shapes(ty, With::Last);
        // The call with zeros has too many of them here. What isn't declared is most often one of these.
        let rets = match &foreign.ret {
            Some((_, wire)) => self.forms(wire, false),
            None => ["void", "int", "void *"].map(str::to_owned).to_vec(),
        };
        // Types of two groups can be the same one with other names, which a single question can't have.
        let groups = [
            (&without, true),
            (&without, false),
            (&first, false),
            (&last, false),
        ];
        let groups = groups.map(|(shapes, is_whole)| {
            let of_ret = |ret: &String| self.signatures(foreign, p, shapes, ret, is_whole);
            let all: String = (rets.iter().flat_map(of_ret))
                .map(|(signature, _)| format!("{signature}: 0, "))
                .collect();
            format!("_Generic(&{}, {all}default: 1)", foreign.name)
        });
        let message = format!(
            "`{}` {NO_CONTEXT}, so nobody knows whose `{shown}` is called",
            foreign.name
        );
        format!(
            "_Static_assert({}, {}); ",
            groups.join(" && "),
            quoted(&message)
        )
    }

    /// The functions for a parameter, with the `void *` as the first and as the last argument.
    fn called_functions(
        &self,
        foreign: &Foreign,
        p: usize,
        ty: TyId,
        start: &str,
        count: Option<usize>,
    ) -> String {
        let (params, ret) = self.called_parts(ty);
        let (mut heads, mut passed) = (Vec::new(), Vec::new());
        let (mut before, mut args) = (String::new(), Vec::new());
        for (i, wire) in params.iter().enumerate() {
            let name = format!("a{i}");
            let (mut value, mut size) = (format!("&{name}"), format!("sizeof {name}"));
            let (mut items, mut what, mut is_optional) = ("0".to_owned(), "PLAIN", false);
            match wire {
                Wire::Plain(ty) => heads.push(format!("{ty} {name}")),
                Wire::Text { optional } => {
                    heads.push(format!("const char *{name}"));
                    (value, size, what) = (name.clone(), "1".into(), "TEXT");
                    is_optional = *optional;
                }
                Wire::Items(ty) => {
                    heads.push(format!("const {ty} *{name}"));
                    heads.push(format!("{} {name}_count", COUNTS[count.unwrap_or(0)]));
                    passed.push(name.clone());
                    passed.push(format!("{name}_count"));
                    items = format!("(int64_t){name}_count");
                    (value, size, what) = (name.clone(), format!("sizeof *{name}"), "ITEMS");
                }
                Wire::Handle { of, optional } => {
                    heads.push(format!("{} {name}", self.foreign_ty(*of)));
                    (value, size, what) = (format!("(const void *){name}"), "0".into(), "HANDLE");
                    is_optional = *optional;
                }
                Wire::Case { of, optional } => {
                    heads.push(format!("{} {name}", self.case_ty(*of)));
                    _ = writeln!(
                        before,
                        "  int32_t {name}_case = mos_case{}_from({name});",
                        of.0
                    );
                    (value, size, what) = (format!("&{name}_case"), "4".into(), "CASE");
                    is_optional = *optional;
                }
                Wire::Struct(_) | Wire::Copied { .. } | Wire::Called(_) => {}
            }
            if !matches!(wire, Wire::Items(_)) {
                passed.push(name);
            }
            args.push(format!(
                "{{{value}, {items}, {size}, MOS_FROM_{what}, {is_optional}}}"
            ));
        }
        let list = match args.is_empty() {
            true => "0".to_owned(),
            false => {
                _ = writeln!(
                    before,
                    "  const mos_from_c args[] = {{{}}};",
                    args.join(", ")
                );
                "args".into()
            }
        };
        let (c_ty, given, to, end) = match &ret {
            None => ("void".to_owned(), String::new(), "0, 0", String::new()),
            Some(wire) => {
                let ty = match wire {
                    Wire::Handle { of, .. } => self.foreign_ty(*of),
                    _ => self.wire_ty(wire).trim_end().to_owned(),
                };
                let end = format!("  return ({ty})given;\n");
                let given = format!("  {}given;\n", self.wire_ty(wire));
                (ty, given, "&given, sizeof given", end)
            }
        };
        let f = &self.program.funcs[foreign.func];
        let at = self
            .line(f.span)
            .map_or(0, |(file, line)| (file << 20) | line);
        let (first, last) = (named(start, "first", count), named(start, "last", count));
        let with = "void *with".to_owned();
        let of_first: Vec<_> = [&with].into_iter().chain(&heads).cloned().collect();
        let of_last: Vec<_> = heads.iter().chain([&with]).cloned().collect();
        let passed: Vec<_> = ["with".to_owned()].into_iter().chain(passed).collect();
        let back = if ret.is_some() { "return " } else { "" };
        format!(
            "__attribute__((unused)) static {c_ty} {first}({}) {{\n{before}{given}  mos_callback_from_c(with, {}, {}, {at}u, {list}, {}, {to});\n{end}}}\n\
             __attribute__((unused)) static {c_ty} {last}({}) {{ {back}{first}({}); }}\n",
            of_first.join(", "),
            quoted(foreign.shown(&foreign.params[p].0)),
            quoted(f.name.as_str()),
            args.len(),
            of_last.join(", "),
            passed.join(", ")
        )
    }
}

impl Foreign<'_> {
    /// The name of a parameter as the program has it, for a message.
    fn shown<'n>(&self, name: &'n str) -> &'n str {
        name.rsplit_once('_').map_or(name, |(name, _)| name)
    }

    /// Whether C goes on using a parameter after the call.
    pub(super) fn is_kept(&self, p: usize) -> bool {
        self.keeps.get(p) == Some(&true)
    }

    /// Whether C gets a function value.
    pub(super) fn has_called(&self) -> bool {
        self.params.iter().any(|p| matches!(p.2, Wire::Called(_)))
    }
}

/// The name of a function that C calls.
fn named(start: &str, way: &str, count: Option<usize>) -> String {
    count.map_or_else(
        || format!("{start}_{way}"),
        |count| format!("{start}_{way}{count}"),
    )
}

/// Every choice of one text from each list. If there are more than `most`, the longest lists lose their last texts.
fn all_of(mut lists: Vec<Vec<String>>, most: usize) -> Vec<Vec<String>> {
    while lists.iter().map(Vec::len).product::<usize>() > most.max(1) {
        let longest = lists.iter_mut().max_by_key(|list| list.len());
        let Some(list) = longest.filter(|list| list.len() > 1) else {
            break;
        };
        list.pop();
    }
    let mut all = vec![Vec::new()];
    for list in &lists {
        all = all
            .iter()
            .flat_map(|before: &Vec<String>| {
                list.iter()
                    .map(|next| [&before[..], std::slice::from_ref(next)].concat())
            })
            .collect();
    }
    all
}

/// What the compiler says when a library has no `void *`: the program that asks for a build knows `extern.context` by it.
pub const NO_CONTEXT: &str = "has no `void *` behind the function";

/// What these functions need of the runtime, whose headers aren't there.
pub(super) const FROM_C: &str = "enum { MOS_FROM_PLAIN, MOS_FROM_TEXT, MOS_FROM_ITEMS, MOS_FROM_HANDLE, MOS_FROM_CASE };
typedef struct { const void *at; int64_t count; uint32_t size; uint8_t what; bool is_optional; } mos_from_c;
void mos_callback_from_c(void *number, const char *name, const char *function, uint32_t at, const mos_from_c *args, uint32_t count, void *result, size_t size);";
