//! A library for Android: classes in Java for what the header has, and the C between the two. `runtime/include/mosaic/java.h` says how values cross, and
//! has what is the same in every library.

use std::fmt::Write;

use mosaic_base::{Diagnostic, Span};
use mosaic_ir::EnumId;

use super::border::{Border, Event, Way};
use crate::exports::{last, part, snake};
use crate::{Class, Java};

/// Names that a class can't have, because the others in its package use them.
const CLASSES: &[&str] = &[
    "Boolean",
    "Devices",
    "Double",
    "Enum",
    "Float",
    "IllegalStateException",
    "Integer",
    "Library",
    "Long",
    "Loop",
    "MosaicView",
    "Native",
    "Nodes",
    "Object",
    "Override",
    "Services",
    "String",
    "Struct",
    "SuppressWarnings",
    "TextConnection",
    "Voice",
    "Web",
];

/// Words of Java, and methods of every object that nobody can have again.
const WORDS: &[&str] = &[
    "abstract",
    "assert",
    "boolean",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "class",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extends",
    "false",
    "final",
    "finally",
    "float",
    "for",
    "goto",
    "if",
    "implements",
    "import",
    "instanceof",
    "int",
    "interface",
    "long",
    "native",
    "new",
    "notify",
    "null",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "short",
    "static",
    "strictfp",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "transient",
    "true",
    "try",
    "void",
    "volatile",
    "wait",
    "while",
];

/// The package of the classes of a library whose functions in C begin with this name.
pub fn java_package(name: &str) -> String {
    let end = if WORDS.contains(&name) { "_" } else { "" };
    format!("mosaic.{name}{end}")
}

/// `is_new` as `isNew`.
fn camel(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut is_start = false;
    for c in crate::names::plain(name).chars() {
        match c {
            '_' if !out.is_empty() => is_start = true,
            c if std::mem::take(&mut is_start) => out.extend(c.to_uppercase()),
            c => out.push(c),
        }
    }
    if WORDS.contains(&out.as_str()) {
        out.push('_');
    }
    out
}

/// `play_all` as `PlayAll`.
fn pascal(name: &str) -> String {
    let name = camel(name);
    let mut letters = name.trim_end_matches('_').chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

fn class_name(name: &str) -> String {
    let name = crate::names::plain(name);
    if CLASSES.contains(&name.as_str()) {
        name + "_"
    } else {
        name
    }
}

/// Writes C with names of its own for what lies between.
#[derive(Default)]
struct Steps {
    text: String,
    names: usize,
}

impl Steps {
    fn line(&mut self, depth: usize, line: &str) {
        _ = writeln!(self.text, "{}{line}", "  ".repeat(depth));
    }

    fn name(&mut self) -> usize {
        self.names += 1;
        self.names
    }
}

impl Border<'_, '_> {
    /// The classes in this package, and the C that they call.
    pub fn java(&self, package: &str) -> Java {
        let mut made = Java::default();
        let program = self.cx.program;
        let mut names: Vec<(String, Span)> = Vec::new();
        for id in &self.enums {
            let of = &program.enums[*id];
            let name = class_name(&last(of.name));
            made.classes.push(self.java_enum(&name, *id));
            names.push((name, of.span));
        }
        for id in &self.structs {
            let of = &program.structs[*id];
            let name = class_name(&last(of.name));
            let fields: Vec<(String, Way)> = (of.fields.iter())
                .filter_map(|field| Some((camel(field.name.as_str()), self.way(field.ty)?)))
                .collect();
            made.classes.push(self.java_struct(&name, &fields));
            names.push((name, of.span));
        }
        let (mut property, mut event) = (0, 0);
        for (at, comp) in self.comps.iter().enumerate() {
            let of = &program.comps[comp.id];
            let name = class_name(&format!("{}View", last(of.name)));
            let mut text = format!(
                "public class {name} extends MosaicView {{
    public {name}(android.content.Context context) {{
        this(context, null);
    }}

    public {name}(android.content.Context context, android.util.AttributeSet attributes) {{
        super(context, attributes, {at});
    }}
"
            );
            for prop in &comp.props {
                let (method, ty) = (camel(&prop.name), self.java_type(&prop.way, false));
                _ = write!(
                    text,
                    "\n    public {name} {method}({ty} value) {{\n        set({property}, value);\n        return this;\n    }}\n"
                );
                property += 1;
            }
            let mut heard = String::new();
            for of in &comp.events {
                self.java_event(&name, of, event, &mut text, &mut heard);
                event += 1;
            }
            if !heard.is_empty() {
                _ = write!(
                    text,
                    "\n    @Override\n    void hear(int event, Object[] values) {{\n        switch (event) {{\n{heard}        }}\n    }}\n"
                );
            }
            text.push_str("}\n");
            made.classes.push(Class {
                name: name.clone(),
                text,
            });
            names.push((name, of.span));
        }
        made.classes.extend(self.java_library());
        for class in &mut made.classes {
            class.text.insert_str(0, &format!("package {package};\n\n"));
        }
        made.wrong = same_names(&names);
        made.glue = self.java_glue(package);
        made
    }

    /// The type in Java. In a list and for an optional, numbers have to be objects.
    fn java_type(&self, way: &Way, is_boxed: bool) -> String {
        let program = self.cx.program;
        match way {
            Way::Plain(ty) => {
                let (plain, boxed) = match *ty {
                    "bool" => ("boolean", "Boolean"),
                    "double" => ("double", "Double"),
                    "float" => ("float", "Float"),
                    "int64_t" | "uint32_t" | "uint64_t" => ("long", "Long"),
                    _ => ("int", "Integer"),
                };
                if is_boxed { boxed } else { plain }.to_owned()
            }
            Way::Text { .. } => "String".to_owned(),
            Way::Enum(id) => class_name(&last(program.enums[*id].name)),
            Way::Struct(id) => class_name(&last(program.structs[*id].name)),
            Way::Maybe(_, of) => self.java_type(of, true),
            Way::Many(_, of) => format!("java.util.List<{}>", self.java_type(of, true)),
        }
    }

    /// A value of its type from an object that came out of the library.
    fn java_value(&self, way: &Way, from: &str) -> String {
        match way {
            Way::Enum(_) | Way::Struct(_) => format!("{}.of({from})", self.java_type(way, true)),
            Way::Maybe(_, of) => self.java_value(of, from),
            Way::Many(_, of) if matches!(**of, Way::Enum(_) | Way::Struct(_)) => {
                format!("{}.all({from})", self.java_type(of, true))
            }
            Way::Many(..) => format!("Struct.<{}>plain({from})", self.java_type(way, true)),
            _ => format!("({}) {from}", self.java_type(way, true)),
        }
    }

    fn java_enum(&self, name: &str, id: EnumId) -> Class {
        let cases = self.cx.program.enums[id].cases.iter();
        let cases: Vec<String> = cases
            .map(|case| snake(case.name.as_str()).to_uppercase())
            .collect();
        let text = format!(
            "public enum {name} {{
    {};

    static {name} of(Object from) {{
        return from == null ? null : values()[(Integer) from];
    }}
{}}}\n",
            cases.join(",\n    "),
            all_of(name)
        );
        Class {
            name: name.to_owned(),
            text,
        }
    }

    fn java_struct(&self, name: &str, fields: &[(String, Way)]) -> Class {
        let typed: Vec<String> = (fields.iter())
            .map(|(field, way)| format!("{} {field}", self.java_type(way, false)))
            .collect();
        let lines = |each: &dyn Fn(usize) -> String| -> String {
            (0..fields.len())
                .map(|at| each(at) + "\n")
                .collect::<String>()
        };
        let values: Vec<String> = (fields.iter().enumerate())
            .map(|(at, (_, way))| self.java_value(way, &format!("all[{at}]")))
            .collect();
        let names: Vec<&str> = fields.iter().map(|(field, _)| field.as_str()).collect();
        let text = format!(
            "public final class {name} extends Struct {{
{}
    public {name}({}) {{
{}    }}

    @Override
    Object[] array() {{
        return new Object[] {{{}}};
    }}

    static {name} of(Object from) {{
        if (from == null) {{
            return null;
        }}
        Object[] all = (Object[]) from;
        return new {name}({});
    }}
{}}}\n",
            lines(&|at| format!("    public final {};", typed[at])),
            typed.join(", "),
            lines(&|at| format!("        this.{0} = {0};", names[at])),
            names.join(", "),
            values.join(", "),
            all_of(name)
        );
        Class {
            name: name.to_owned(),
            text,
        }
    }

    /// The interface of an event, the method that takes one, and the case that passes the event on.
    fn java_event(
        &self,
        class: &str,
        event: &Event,
        number: usize,
        text: &mut String,
        heard: &mut String,
    ) {
        let interface = format!("On{}", pascal(&event.name));
        let method = format!("on{}", pascal(&event.name));
        let params = event.params.iter();
        let params: Vec<String> = params
            .map(|(name, _, way)| format!("{} {}", self.java_type(way, false), camel(name)))
            .collect();
        let values = event.params.iter().enumerate();
        let values: Vec<String> = values
            .map(|(at, (_, _, way))| self.java_value(way, &format!("values[{at}]")))
            .collect();
        _ = write!(
            text,
            "
    public interface {interface} {{
        void call({});
    }}

    private {interface} {method};

    /** Null hears nothing. */
    public {class} {method}({interface} call) {{
        {method} = call;
        return this;
    }}
",
            params.join(", ")
        );
        _ = write!(
            heard,
            "            case {number}:
                if ({method} != null) {{
                    {method}.call({});
                }}
                break;
",
            values.join(", ")
        );
    }

    /// The class with the functions, if there are any.
    fn java_library(&self) -> Option<Class> {
        if self.funcs.is_empty() {
            return None;
        }
        let cx = self.cx;
        let mut text = "/** The functions of the library. */
public final class Library {
    private Library() {}
"
        .to_owned();
        for (at, func) in self.funcs.iter().enumerate() {
            let of = &cx.program.funcs[*func];
            let params = of.locals.iter().take(of.params as usize);
            let (mut typed, mut names) = (Vec::new(), Vec::new());
            for param in params {
                if let Some(way) = self.way(param.ty) {
                    let name = camel(param.name.as_str());
                    typed.push(format!("{} {name}", self.java_type(&way, false)));
                    names.push(name);
                }
            }
            let call = format!(
                "MosaicView.call({at}, new Object[] {{{}}})",
                names.join(", ")
            );
            let (ret, call) = match self.way(of.ret) {
                Some(way) => (
                    self.java_type(&way, false),
                    format!("return {}", self.java_value(&way, &call)),
                ),
                None => ("void".to_owned(), call),
            };
            _ = write!(
                text,
                "\n    public static {ret} {}({}) {{\n        {call};\n    }}\n",
                camel(&snake(&last(of.name))),
                typed.join(", ")
            );
        }
        text.push_str("}\n");
        Some(Class {
            name: "Library".to_owned(),
            text,
        })
    }

    /// The C that belongs to one library, which stands behind its header.
    fn java_glue(&self, package: &str) -> String {
        let folder = package.replace('.', "/");
        let mut out = format!(
            "\n#define MOS_JAVA_CLASS \"{folder}/Native\"\n#define MOS_JAVA_SERVICES \"{folder}/Services\"\n#include \"mosaic/java.h\"\n\n"
        );
        for id in &self.structs {
            self.struct_glue(*id, &mut out);
        }
        let (mut make, mut free, mut set) = (String::new(), String::new(), String::new());
        let (mut property, mut event) = (0, 0);
        for (at, comp) in self.comps.iter().enumerate() {
            let name = &comp.name;
            _ = writeln!(make, "  case {at}: {{\n    {name} *view = {name}_new();");
            for of in &comp.events {
                self.event_glue(of, event, &mut out);
                _ = writeln!(
                    make,
                    "    {name}_on_{}(view, mos_java_hears_{event}, {name}_view(view));",
                    of.name
                );
                event += 1;
            }
            _ = writeln!(make, "    return (jlong)(intptr_t){name}_view(view);\n  }}");
            _ = writeln!(
                free,
                "  case {at}: {name}_free(({name} *)(intptr_t)view); break;"
            );
            for prop in &comp.props {
                let mut steps = Steps::default();
                let given = self.take_from_java(&mut steps, 2, &prop.way, "value", "made");
                _ = write!(
                    set,
                    "  case {property}: {{\n{}    is_fine = !j.is_wrong && {name}_set_{}(({name} *)(intptr_t)view, {given});\n    break;\n  }}\n",
                    steps.text, prop.name
                );
                property += 1;
            }
        }
        let mut call = String::new();
        for (at, func) in self.funcs.iter().enumerate() {
            let of = &self.cx.program.funcs[*func];
            let (mut steps, mut given) = (Steps::default(), Vec::new());
            let params = of.locals.iter().take(of.params as usize).enumerate();
            for (i, param) in params {
                if let Some(way) = self.way(param.ty) {
                    let from = format!("mos_java_item(&j, values, {i})");
                    let made = format!("made_{i}");
                    given.push(self.take_from_java(&mut steps, 2, &way, &from, &made));
                }
            }
            let run = format!("{}({})", self.exports.name_of(of.name), given.join(", "));
            let run = match self.way(of.ret) {
                Some(way) => {
                    let ty = self.c_type(&way);
                    format!(
                        "{ty}given = {run};\n    result = {}",
                        self.give_with(&way, "given", "&j")
                    )
                }
                None => run,
            };
            _ = write!(
                call,
                "  case {at}: {{\n{}    if (mos_java_refuses(&j)) break;\n    {run};\n    break;\n  }}\n",
                steps.text
            );
        }
        // An instance and its view are at the same address: see `exports.rs`.
        _ = write!(
            out,
            "static jlong JNICALL mos_java_make(JNIEnv *env, jclass of, jint component) {{
  (void)env, (void)of;
  switch (component) {{
{make}  default: return 0;
  }}
}}

static void JNICALL mos_java_free(JNIEnv *env, jclass of, jint component, jlong view) {{
  (void)env, (void)of, (void)view;
  switch (component) {{
{free}  default: break;
  }}
}}

static jboolean JNICALL mos_java_set(JNIEnv *env, jclass of, jlong view, jint property, jobject value) {{
  mos_java j = {{.env = env}};
  bool is_fine = false;
  (void)of, (void)view, (void)value;
  switch (property) {{
{set}  default: break;
  }}
  mos_java_end(&j);
  return is_fine;
}}

static jobject JNICALL mos_java_call(JNIEnv *env, jclass of, jint function, jobjectArray values) {{
  mos_java j = {{.env = env}};
  jobject result = NULL;
  (void)of, (void)values;
  switch (function) {{
{call}  default: break;
  }}
  mos_java_end(&j);
  return result;
}}
"
        );
        out
    }

    /// The functions that take a struct from Java and give one.
    fn struct_glue(&self, id: mosaic_ir::StructId, out: &mut String) {
        let ty = self.c_type(&Way::Struct(id));
        let name = ty.trim_end();
        let (mut steps, mut give) = (Steps::default(), String::new());
        for (i, field) in self.cx.program.structs[id].fields.iter().enumerate() {
            let Some(way) = self.way(field.ty) else {
                continue;
            };
            let place = part(field.name.as_str());
            let from = format!("mos_java_item(j, of, {i})");
            let given = self.take_with(&mut steps, 1, &way, &from, &format!("made_{i}"), "j");
            steps.line(1, &format!("made.{place} = {given};"));
            _ = writeln!(
                give,
                "  mos_java_put(j, all, {i}, {});",
                self.give_with(&way, &format!("from.{place}"), "j")
            );
        }
        let count = self.cx.program.structs[id].fields.len();
        _ = write!(
            out,
            "static inline {name} mos_take_{name}(mos_java *j, jobject of) {{
  {name} made = {{0}};
  if (!of) {{
    j->is_wrong = true;
    return made;
  }}
{}  (*j->env)->DeleteLocalRef(j->env, of);
  return made;
}}
static inline jobject mos_give_{name}(mos_java *j, {name} from) {{
  jobjectArray all = mos_java_array(j, {count});
{give}  return all;
}}

",
            steps.text
        );
    }

    fn event_glue(&self, event: &Event, number: usize, out: &mut String) {
        let mut body = format!(
            "  mos_java mos_j = mos_java_here();\n  jobjectArray mos_all = mos_java_array(&mos_j, {});\n",
            event.params.len()
        );
        for (i, (name, _, way)) in event.params.iter().enumerate() {
            let value = if let Way::Many(_, of) = way {
                _ = write!(
                    body,
                    "  jobjectArray mos_all_{i} = mos_java_array(&mos_j, {name}_count);\n  for (size_t mos_i = 0; mos_i < {name}_count; mos_i++) mos_java_put(&mos_j, mos_all_{i}, (jsize)mos_i, {});\n",
                    self.give_with(of, &format!("{name}[mos_i]"), "&mos_j")
                );
                format!("mos_all_{i}")
            } else {
                self.give_with(way, name, "&mos_j")
            };
            _ = writeln!(body, "  mos_java_put(&mos_j, mos_all, {i}, {value});");
        }
        _ = write!(
            out,
            "static void mos_java_hears_{number}({}) {{\n{body}  mos_java_heard(&mos_j, context, {number}, mos_all);\n}}\n\n",
            self.heard(event)
        );
    }

    /// Makes a value of C from the object `from`, and gives the arguments that are passed for it: with the count, for a list.
    fn take_from_java(
        &self,
        steps: &mut Steps,
        depth: usize,
        way: &Way,
        from: &str,
        name: &str,
    ) -> String {
        let made = self.take_with(steps, depth, way, from, name, "&j");
        if matches!(way, Way::Maybe(..) | Way::Many(..)) {
            return made;
        }
        steps.line(depth, &format!("{}{name} = {made};", self.c_type(way)));
        name.to_owned()
    }

    fn take_with(
        &self,
        steps: &mut Steps,
        depth: usize,
        way: &Way,
        from: &str,
        name: &str,
        j: &str,
    ) -> String {
        match way {
            Way::Plain("bool") => format!("mos_java_truth({j}, {from})"),
            Way::Plain(ty @ ("double" | "float")) => {
                format!("({ty})mos_java_number({j}, {from})")
            }
            Way::Plain(ty) => {
                let limits = match *ty {
                    // Half of its numbers are negative ones in Java.
                    "int64_t" | "uint64_t" => "INT64_MIN, INT64_MAX".to_owned(),
                    ty => {
                        let limit = ty.trim_end_matches("_t").to_uppercase();
                        let min = if ty.starts_with('u') {
                            "0".to_owned()
                        } else {
                            format!("{limit}_MIN")
                        };
                        format!("{min}, {limit}_MAX")
                    }
                };
                format!("({ty})mos_java_whole({j}, {from}, {limits})")
            }
            Way::Text { optional: true } => format!("mos_java_text({j}, {from})"),
            Way::Text { optional: false } => format!("mos_java_words({j}, {from})"),
            Way::Enum(_) => format!(
                "({})mos_java_whole({j}, {from}, 0, INT32_MAX)",
                self.c_type(way).trim_end()
            ),
            Way::Struct(_) => {
                format!("mos_take_{}({j}, {from})", self.c_type(way).trim_end())
            }
            Way::Maybe(_, of) => {
                let (ty, n) = (self.c_type(of), steps.name());
                steps.line(depth, &format!("jobject of_{name}_{n} = {from};"));
                steps.line(depth, &format!("{ty}*{name} = NULL;"));
                steps.line(depth, &format!("if (of_{name}_{n}) {{"));
                steps.line(
                    depth + 1,
                    &format!("{name} = mos_java_room({j}, sizeof *{name});"),
                );
                let from = format!("of_{name}_{n}");
                let one = self.take_with(steps, depth + 1, of, &from, &format!("{name}_{n}"), j);
                steps.line(depth + 1, &format!("*{name} = {one};"));
                steps.line(depth, "}");
                name.to_owned()
            }
            Way::Many(_, of) => {
                let (ty, n) = (self.c_type(of), steps.name());
                steps.line(depth, &format!("jobject of_{name}_{n} = {from};"));
                steps.line(
                    depth,
                    &format!("jsize {name}_count = mos_java_count({j}, of_{name}_{n});"),
                );
                steps.line(
                    depth,
                    &format!(
                        "{ty}*{name} = mos_java_room({j}, (size_t){name}_count * sizeof *{name});"
                    ),
                );
                steps.line(
                    depth,
                    &format!("for (jsize i = 0; i < {name}_count; i++) {{"),
                );
                let from = format!("mos_java_item({j}, of_{name}_{n}, i)");
                let one = self.take_with(steps, depth + 1, of, &from, &format!("{name}_{n}"), j);
                steps.line(depth + 1, &format!("{name}[i] = {one};"));
                steps.line(depth, "}");
                format!("{name}, (size_t){name}_count")
            }
        }
    }

    /// The object for a value of C, which isn't a list.
    fn give_with(&self, way: &Way, value: &str, j: &str) -> String {
        match way {
            Way::Plain(ty) => {
                let kind = match *ty {
                    "bool" => "truth",
                    "double" => "number",
                    "float" => "single",
                    "int64_t" | "uint32_t" | "uint64_t" => "whole",
                    _ => "integer",
                };
                let cast = if *ty == "uint64_t" { "(int64_t)" } else { "" };
                format!("mos_java_of_{kind}({j}, {cast}{value})")
            }
            Way::Text { .. } => format!("mos_java_of_text({j}, {value})"),
            Way::Enum(_) => format!("mos_java_of_integer({j}, (int32_t){value})"),
            Way::Struct(_) => {
                format!("mos_give_{}({j}, {value})", self.c_type(way).trim_end())
            }
            Way::Maybe(_, of) => {
                format!(
                    "{value} ? {} : NULL",
                    self.give_with(of, &format!("(*{value})"), j)
                )
            }
            // Only parameters of events have them, and these make the items first.
            Way::Many(..) => "NULL".to_owned(),
        }
    }
}

/// The method that makes a list of all in an array.
fn all_of(name: &str) -> String {
    format!(
        "
    static java.util.List<{name}> all(Object from) {{
        java.util.List<{name}> all = new java.util.ArrayList<>();
        for (Object one : (Object[]) from) {{
            all.add(of(one));
        }}
        return all;
    }}
"
    )
}

/// Classes whose names are the same, also when nobody looks at capital letters: their files would be, on some systems.
fn same_names(names: &[(String, Span)]) -> Vec<Diagnostic> {
    let mut wrong = Vec::new();
    for (at, (name, span)) in names.iter().enumerate() {
        let mut before = names[..at].iter();
        if let Some((_, first)) = before.find(|(other, _)| other.eq_ignore_ascii_case(name)) {
            let message = format!("two classes of the library are called `{name}` in Java");
            let found = Diagnostic::error("export.name", *span, message);
            wrong.push(found.label(*first, "the first one is here"));
        }
    }
    wrong
}

#[cfg(test)]
mod tests {
    use super::{camel, class_name, pascal};

    #[test]
    fn names_in_java() {
        let names = ["title", "is_new", "class", "in", "url_field"];
        assert_eq!(
            names.map(camel),
            ["title", "isNew", "class_", "in", "urlField"]
        );
        assert_eq!(
            ["play_all", "rate", "new"].map(pascal),
            ["PlayAll", "Rate", "New"]
        );
        assert_eq!(["Place", "Object"].map(class_name), ["Place", "Object_"]);
    }
}
