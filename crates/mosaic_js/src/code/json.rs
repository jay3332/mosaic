//! JSON: for each type a function that writes a value as text, and one that reads what `JSON.parse` gives, by section 5 of the runtime's README.

use mosaic_base::{Span, Symbol};
use mosaic_ir::const_intrinsics::{JsonNames, json_name};
use mosaic_ir::json::JsonForm;
use mosaic_ir::{Dim, IntTy, Ty, TyId};

use super::{Gen, Helper, Want};
use crate::js::tree::{Binary, Binding, Let, StmtKind as Js, Unary};
use crate::js::{self, Stmt};

fn plus(a: js::Expr, b: js::Expr) -> js::Expr {
    match (a, b) {
        (js::Expr::Str(a), js::Expr::Str(b)) => js::Expr::str(&format!("{a}{b}")),
        // Texts that meet become one.
        (js::Expr::Binary(Binary::Add, sides), js::Expr::Str(b))
            if matches!(sides.1, js::Expr::Str(_)) =>
        {
            let (first, second) = *sides;
            let second = plus(second, js::Expr::Str(b));
            js::Expr::binary(Binary::Add, first, second)
        }
        (a, js::Expr::Binary(Binary::Add, sides)) if is_text(&a) && starts_with_text(&sides.0) => {
            let (first, second) = *sides;
            let first = plus(a, first);
            plus(first, second)
        }
        (a, b) => js::Expr::binary(Binary::Add, a, b),
    }
}

const fn is_text(e: &js::Expr) -> bool {
    matches!(e, js::Expr::Str(_) | js::Expr::Binary(Binary::Add, _))
}

fn starts_with_text(e: &js::Expr) -> bool {
    match e {
        js::Expr::Str(_) => true,
        js::Expr::Binary(Binary::Add, sides) => starts_with_text(&sides.0),
        _ => false,
    }
}

fn call(f: js::Expr, args: Vec<js::Expr>) -> js::Expr {
    js::Expr::call(f, args, Span::default())
}

fn quoted(name: &str) -> js::Expr {
    js::Expr::str(&format!("{}:", mosaic_base::json::Json::from(name)))
}

fn number(value: i128, is_big: bool) -> js::Expr {
    if !is_big {
        return js::Expr::int(value as i64);
    }
    let digits = js::Expr::Big(Symbol::new(&value.unsigned_abs().to_string()));
    if value < 0 {
        js::Expr::Unary(Unary::Neg, Box::new(digits))
    } else {
        digits
    }
}

impl<'p> Gen<'p> {
    /// `json.encode(value, pretty, names)`. Without the last two, a short text with the names of the program.
    pub(super) fn encode(
        &mut self,
        value: js::Expr,
        from: TyId,
        pretty: Option<js::Expr>,
        names: Option<js::Expr>,
        at: Span,
    ) -> js::Expr {
        let is_known = matches!(pretty, None | Some(js::Expr::Bool(_)))
            && matches!(names, None | Some(js::Expr::Num(_)));
        // What decides between texts is computed before them, so the value has to be there by then.
        let value = if is_known {
            value
        } else {
            self.stable("x", value)
        };
        let mut text = self.by_names(names, |g| g.write_text(from, value.clone()));
        if self.is_recursive(from) {
            text = self.call("limited", vec![text], at);
        }
        match pretty {
            None | Some(js::Expr::Bool(false)) => text,
            Some(js::Expr::Bool(true)) => self.call("pretty", vec![text], at),
            Some(is_pretty) => {
                let is_pretty = self.stable("pretty", is_pretty);
                let text = self.stable("text", text);
                let long = self.call("pretty", vec![text.clone()], at);
                js::Expr::cond(is_pretty, long, text)
            }
        }
    }

    /// `json.decode(text, names)`, which gives a `Result`.
    pub(super) fn decode(
        &mut self,
        text: js::Expr,
        to: TyId,
        names: Option<js::Expr>,
        at: Span,
    ) -> js::Expr {
        let Ty::Enum(result, _) = self.types.get(to) else {
            unreachable!("`decode` gives a `Result`");
        };
        let ty = self.program.enums[*result].cases[0].payload[0].1;
        let text = match names {
            None | Some(js::Expr::Num(_)) => text,
            Some(_) => self.stable("text", text),
        };
        let read = self.by_names(names, |g| g.reader(ty));
        self.call("decode", vec![text, read], at)
    }

    /// What reads a value from the JSON of a page before, where a name may be missing.
    pub(super) fn state_reader(&mut self, ty: TyId) -> js::Expr {
        self.with_names(JsonNames::Same, |g| g.reader(ty))
    }

    /// Does something for one way of writing names.
    pub(super) fn with_names<R>(
        &mut self,
        names: JsonNames,
        make: impl FnOnce(&mut Self) -> R,
    ) -> R {
        let before = std::mem::replace(&mut self.names, names);
        let made = make(self);
        self.names = before;
        made
    }

    /// The same for the value of an argument `names`. If only the running program knows it, this makes all of them, and a choice.
    fn by_names(
        &mut self,
        names: Option<js::Expr>,
        mut make: impl FnMut(&mut Self) -> js::Expr,
    ) -> js::Expr {
        let known = match &names {
            None => Some(JsonNames::Same),
            Some(js::Expr::Num(n)) => JsonNames::ALL.get(*n as usize).copied(),
            Some(_) => None,
        };
        if let Some(names) = known {
            return self.with_names(names, make);
        }
        let names = self.stable("names", names.expect("without one it is known"));
        let mut made = self.with_names(JsonNames::Same, &mut make);
        for (i, one) in JsonNames::ALL.into_iter().enumerate().skip(1) {
            let is_it = js::Expr::binary(Binary::Eq, names.clone(), js::Expr::int(i as i64));
            made = js::Expr::cond(is_it, self.with_names(one, &mut make), made);
        }
        made
    }

    /// A name of a field or a case as it stands in the JSON of now.
    fn named<'n>(&self, name: &'n str) -> std::borrow::Cow<'n, str> {
        json_name(name, self.names)
    }

    /// Whether a value of the type can have one of the same type inside.
    fn is_recursive(&self, ty: TyId) -> bool {
        // Whether `inner` leads back to one of `path`.
        fn visit(g: &Gen<'_>, ty: TyId, path: &mut Vec<TyId>, done: &mut Vec<TyId>) -> bool {
            let ty = g.types.base(ty);
            if path.contains(&ty) {
                return true;
            }
            if done.contains(&ty) {
                return false;
            }
            path.push(ty);
            let found = match g.types.get(ty) {
                Ty::Optional(of) | Ty::List(of) | Ty::Set(of) | Ty::Map(_, of) => {
                    visit(g, *of, path, done)
                }
                Ty::Tuple(parts) => parts.iter().any(|part| visit(g, *part, path, done)),
                Ty::Struct(id, _) => (g.program.structs[*id].fields.iter())
                    .any(|field| visit(g, field.ty, path, done)),
                Ty::Enum(id, _) => (g.program.enums[*id].cases.iter())
                    .flat_map(|case| &case.payload)
                    .any(|(_, ty)| visit(g, *ty, path, done)),
                _ => false,
            };
            path.pop();
            done.push(ty);
            found
        }
        visit(self, ty, &mut Vec::new(), &mut Vec::new())
    }

    /// How values of a type stand in JSON.
    fn form(&self, ty: TyId) -> JsonForm {
        self.json_forms.form(self.types.get(ty))
    }

    // Writing

    /// A function that writes a value.
    fn writer(&mut self, ty: TyId) -> js::Expr {
        match self.types.get(ty) {
            Ty::Bool | Ty::Int(_) | Ty::Dim(Dim::Bytes) => js::Expr::global("String"),
            Ty::Float32 => self.of_runtime("writeFloat32"),
            Ty::Float | Ty::Dim(_) => self.of_runtime("writeNumber"),
            Ty::Str => self.of_runtime("writeText"),
            of if self.json_forms.form(of) == JsonForm::Any => self.of_runtime("writeAny"),
            _ => self.helper(Helper::Write(self.names), ty).into(),
        }
    }

    pub(super) fn json_writer(&mut self, ty: TyId) -> js::Func {
        let x = self.var("x");
        let value = self.write_parts(ty, x.into());
        js::Func::giving(vec![x], value)
    }

    /// The text for a value.
    fn write_text(&mut self, ty: TyId, x: js::Expr) -> js::Expr {
        let at = Span::default();
        match self.types.get(ty) {
            Ty::Bool | Ty::Int(_) | Ty::Dim(Dim::Bytes) => {
                js::Expr::binary(Binary::Add, js::Expr::str(""), x)
            }
            Ty::Float32 => self.call("writeFloat32", vec![x], at),
            Ty::Float | Ty::Dim(_) => self.call("writeNumber", vec![x], at),
            Ty::Str => self.call("writeText", vec![x], at),
            Ty::Char => {
                let text = js::Expr::method(js::Expr::global("String"), "fromCodePoint", vec![x]);
                self.call("writeText", vec![text], at)
            }
            Ty::Color => {
                let text = self.call("hex", vec![x], at);
                self.call("writeText", vec![text], at)
            }
            Ty::List(item) | Ty::Set(item) => {
                let is_plain =
                    matches!(self.types.get(ty), Ty::List(_)) || self.types.is_simple_key(*item);
                let write = self.writer(*item);
                let items = if is_plain {
                    x
                } else {
                    js::Expr::method(x, "values", Vec::new())
                };
                self.call("writeList", vec![items, write], at)
            }
            Ty::Map(key, value) => {
                let write = self.writer(*value);
                let mut args = vec![x, write];
                if matches!(self.types.get(*key), Ty::Enum(..)) {
                    args.push(self.helper(Helper::WriteKey(self.names), *key).into());
                }
                self.call("writeMap", args, at)
            }
            Ty::Struct(id, _) if self.form(ty) == JsonForm::Rest => {
                let values = self.program.structs[*id].fields[0].ty;
                let map = self.part(x, ty, 0);
                self.write_text(values, map)
            }
            _ => call(self.writer(ty), vec![x]),
        }
    }

    /// The text for a value that is in a variable.
    fn write_parts(&mut self, ty: TyId, x: js::Expr) -> js::Expr {
        let text = js::Expr::str;
        match self.types.get(ty) {
            Ty::Optional(inner) => {
                let inside = self.inside(x.clone(), ty);
                let written = self.write_text(*inner, inside);
                let is_none = js::Expr::binary(Binary::Eq, x, js::Expr::Undefined);
                js::Expr::cond(is_none, text("null"), written)
            }
            Ty::Tuple(parts) => {
                let mut value = text("[");
                for (i, part) in parts.iter().enumerate() {
                    if i > 0 {
                        value = plus(value, text(","));
                    }
                    let written = self.write_text(*part, self.part(x.clone(), ty, i as u32));
                    value = plus(value, without_empty(written));
                }
                plus(value, text("]"))
            }
            Ty::Struct(..) if self.form(ty) == JsonForm::Rest => self.write_text(ty, x),
            // The words for these need no escapes.
            Ty::Struct(id, _) if self.form(ty) != JsonForm::Parts => {
                let name = match self.form(ty) {
                    JsonForm::Instant => "isoInstant",
                    JsonForm::Date => "isoDate",
                    _ => "isoTime",
                };
                let count = self.program.structs[*id].fields.len() as u32;
                let fields = (0..count).map(|i| self.part(x.clone(), ty, i)).collect();
                let written = self.call(name, fields, Span::default());
                let quote = text("\"");
                plus(plus(quote.clone(), written), quote)
            }
            Ty::Struct(id, _) => {
                let fields = &self.program.structs[*id].fields;
                let leaves_out = |g: &Self, field| g.json_forms.leaves_out_none(g.program, field);
                let has_optional = fields.iter().any(|field| leaves_out(self, field));
                let rest = self.json_forms.rest_of(self.program, *id);
                let mut written = Vec::with_capacity(fields.len());
                for (i, field) in fields.iter().enumerate() {
                    if rest == Some(i) {
                        continue;
                    }
                    let value = self.part(x.clone(), ty, i as u32);
                    let name = quoted(&self.named(field.name.as_str()));
                    if leaves_out(self, field)
                        && let Ty::Optional(inner) = self.types.get(field.ty)
                    {
                        let is_there =
                            js::Expr::binary(Binary::Ne, value.clone(), js::Expr::Undefined);
                        let inside = self.inside(value, field.ty);
                        let inside = without_empty(self.write_text(*inner, inside));
                        written.push(js::Expr::binary(Binary::And, is_there, plus(name, inside)));
                    } else {
                        written.push(plus(name, without_empty(self.write_text(field.ty, value))));
                    }
                }
                if let Some(rest) = rest {
                    let value = self.part(x, ty, rest as u32);
                    let map = self.part(value, fields[rest].ty, 0);
                    let mut names = Vec::with_capacity(fields.len());
                    for (i, field) in fields.iter().enumerate() {
                        if i != rest {
                            names.push(text(&self.named(field.name.as_str())));
                        }
                    }
                    let args = vec![map, js::Expr::Array(names)];
                    written.push(self.call("writeRest", args, Span::default()));
                }
                if has_optional || rest.is_some() {
                    return self.call("writeFields", written, Span::default());
                }
                let mut value = text("{");
                for (i, field) in written.into_iter().enumerate() {
                    if i > 0 {
                        value = plus(value, text(","));
                    }
                    value = plus(value, field);
                }
                plus(value, text("}"))
            }
            Ty::Enum(id, _) => {
                let of = &self.program.enums[*id];
                let is_plain = self.types.is_plain(*id);
                let names = js::Expr::Array(
                    (of.cases.iter())
                        .map(|case| {
                            let name = self.named(case.name.as_str());
                            text(&mosaic_base::json::Json::from(&*name).to_string())
                        })
                        .collect(),
                );
                let tag = if is_plain {
                    x.clone()
                } else {
                    x.clone().member("_tag")
                };
                let mut value = names.index(tag.clone());
                for (i, case) in of.cases.iter().enumerate().rev() {
                    if case.payload.is_empty() {
                        continue;
                    }
                    let mut written = plus(text("{"), quoted(&self.named(case.name.as_str())));
                    if let [(None, ty)] = &case.payload[..] {
                        let part = self.write_text(*ty, x.clone().member("_0"));
                        written = plus(written, without_empty(part));
                    } else {
                        written = plus(written, text("{"));
                        for (i, (name, ty)) in case.payload.iter().enumerate() {
                            if i > 0 {
                                written = plus(written, text(","));
                            }
                            let name = name.map_or_else(
                                || i.to_string(),
                                |n| self.named(n.as_str()).into_owned(),
                            );
                            written = plus(written, quoted(&name));
                            let part = self.write_text(*ty, x.clone().member(&format!("_{i}")));
                            written = plus(written, without_empty(part));
                        }
                        written = plus(written, text("}"));
                    }
                    written = plus(written, text("}"));
                    let is_case =
                        js::Expr::binary(Binary::Eq, tag.clone(), js::Expr::int(i as i64));
                    value = js::Expr::cond(is_case, written, value);
                }
                value
            }
            _ => self.write_text(ty, x),
        }
    }

    /// The names of the cases of an enum.
    pub(super) fn case_names(&self, ty: TyId) -> js::Expr {
        let Ty::Enum(id, _) = self.types.get(ty) else {
            unreachable!("an enum");
        };
        let cases = self.program.enums[*id].cases.iter();
        js::Expr::Array(
            cases
                .map(|case| js::Expr::str(&self.named(case.name.as_str())))
                .collect(),
        )
    }

    /// The name of a key that is a case of an enum.
    pub(super) fn json_key_writer(&mut self, ty: TyId) -> js::Func {
        let k = self.var("k");
        js::Func::giving(vec![k], self.case_names(ty).index(k.into()))
    }

    // Reading

    /// A function `(v, path) => value`.
    fn reader(&mut self, ty: TyId) -> js::Expr {
        if self.is_refined(ty) {
            return self.helper_exact(Helper::Read(self.names), ty).into();
        }
        match self.types.get(ty) {
            Ty::Str => self.of_runtime("readString"),
            Ty::Char => self.of_runtime("readChar"),
            Ty::Float | Ty::Dim(Dim::Px | Dim::Fr | Dim::Deg | Dim::Duration | Dim::Ratio) => {
                self.of_runtime("readNumber")
            }
            _ if self.form(ty) == JsonForm::Any => self.of_runtime("readAny"),
            _ if self.form(ty) == JsonForm::Instant => self.of_runtime("readInstant"),
            _ if self.form(ty) == JsonForm::Date => self.of_runtime("readDate"),
            _ if self.form(ty) == JsonForm::Time => self.of_runtime("readTime"),
            _ => self.helper(Helper::Read(self.names), ty).into(),
        }
    }

    fn is_refined(&self, ty: TyId) -> bool {
        matches!(self.program.types.get(ty), Ty::Refined(_))
    }

    pub(super) fn json_reader(&mut self, ty: TyId) -> js::Func {
        let params = [self.var("v"), self.var("path")];
        let [v, path] = params.map(js::Expr::from);
        let (mut stmts, value) = self.apart(|g| g.read_value(ty, v, path));
        stmts.push(Stmt::new(Js::Return(Some(value))));
        js::Func::arrow(params.to_vec(), stmts)
    }

    fn read_value(&mut self, ty: TyId, v: js::Expr, path: js::Expr) -> js::Expr {
        let at = Span::default();
        let text = js::Expr::str;
        if let Ty::Refined(id) = self.program.types.get(ty) {
            let refined = &self.program.refined[*id];
            let read = self.reader(refined.base);
            let found = call(read, vec![v, path.clone()]);
            return self.refined(ty, found, path);
        }
        match self.types.get(ty) {
            Ty::Bool => self.call("expect", vec![v, path, js::Expr::Bool(false)], at),
            Ty::Int(_) | Ty::Dim(Dim::Bytes) => {
                let int = self.types.int(ty).expect("an integer");
                let is_big = int.bits() == 64;
                let (least, greatest) = int.range();
                let limits = [least, greatest].map(|n| number(n, is_big));
                let [least, greatest] = limits;
                let name = if is_big { "readInt64" } else { "readInt" };
                self.call(name, vec![v, path, least, greatest], at)
            }
            Ty::Float32 => {
                let found = self.call("readNumber", vec![v, path], at);
                super::ops::fround(found)
            }
            Ty::Color => {
                let found = self.call("readString", vec![v, path.clone()], at);
                let color = self.call("parseColor", vec![found], at);
                let bad = self.call(
                    "bad",
                    vec![path, text("expected a color such as #ff8000")],
                    at,
                );
                js::Expr::binary(Binary::Else, color, bad)
            }
            Ty::Optional(inner) => {
                let read = self.reader(*inner);
                let found = call(read, vec![v.clone(), path]);
                let some = self.some(found, ty);
                // A `Json` can be `null` itself.
                if self.form(*inner) == JsonForm::Any {
                    return some;
                }
                let is_null = js::Expr::binary(Binary::Eq, v, js::Expr::Null);
                js::Expr::cond(is_null, js::Expr::Undefined, some)
            }
            Ty::Tuple(parts) => {
                let mut values = Vec::with_capacity(parts.len());
                for (i, part) in parts.iter().enumerate() {
                    let read = self.reader(*part);
                    let args = vec![v.clone(), path.clone(), js::Expr::int(i as i64), read];
                    values.push(self.call("readPart", args, at));
                }
                js::Expr::Array(values)
            }
            Ty::List(item) => {
                let read = self.reader(*item);
                let items = self.call("readList", vec![v, path, read], at);
                self.list_of(items, ty)
            }
            Ty::Set(item) => {
                let read = self.reader(*item);
                let items = self.call("readList", vec![v, path, read], at);
                self.set_of(items, *item)
            }
            Ty::Map(key, value) => {
                let read = self.reader(*value);
                let mut args = vec![v, path, read];
                if self.is_refined(*key) || *self.types.get(*key) != Ty::Str {
                    args.push(self.helper_exact(Helper::ReadKey(self.names), *key).into());
                }
                self.call("readMap", args, at)
            }
            Ty::Struct(id, _) if self.form(ty) == JsonForm::Rest => {
                let read = self.reader(self.program.structs[*id].fields[0].ty);
                let values = vec![call(read, vec![v, path])];
                self.struct_of(ty, values)
            }
            Ty::Struct(id, _) => {
                let program = self.program;
                let fields = &program.structs[*id].fields;
                let rest = self.json_forms.rest_of(program, *id);
                let mut parts = Vec::with_capacity(fields.len());
                let mut names = Vec::with_capacity(fields.len());
                for (i, field) in fields.iter().enumerate() {
                    if rest == Some(i) {
                        continue;
                    }
                    names.push(field.name.as_str());
                    let mut part = vec![
                        text(&self.named(field.name.as_str())),
                        self.reader(field.ty),
                    ];
                    if let Some(default) = &field.default {
                        part.push(self.missing_part(default));
                    } else if matches!(self.types.get(field.ty), Ty::Optional(_)) {
                        part.push(nothing());
                    }
                    parts.push(js::Expr::Array(part));
                }
                let Some(rest) = rest else {
                    let values = self.read_fields("readFields", v, path, parts, &names);
                    return self.struct_of(ty, values);
                };
                // It is the last one of what this gives.
                names.push(fields[rest].name.as_str());
                let mut values = self.read_fields("readFieldsAndRest", v, path, parts, &names);
                let map = values.pop().into_iter().collect();
                values.insert(rest, self.struct_of(fields[rest].ty, map));
                self.struct_of(ty, values)
            }
            Ty::Enum(id, _) => {
                let names = self.case_names(ty);
                if self.types.is_plain(*id) {
                    return self.call("readCase", vec![v, path, names], at);
                }
                let program = self.program;
                let mut reads = Vec::new();
                for (i, case) in program.enums[*id].cases.iter().enumerate() {
                    reads.push(self.case_reader(ty, i as u32, case));
                }
                self.call(
                    "readVariant",
                    vec![v, path, names, js::Expr::Array(reads)],
                    at,
                )
            }
            ty => unreachable!("{ty:?} has no JSON"),
        }
    }

    /// The function that reads the parts of a case, or a hole if it has none.
    fn case_reader(&mut self, ty: TyId, i: u32, case: &'p mosaic_ir::Case) -> js::Expr {
        if case.payload.is_empty() {
            return js::Expr::Hole;
        }
        let params = [self.var("v"), self.var("path")];
        let [v, path] = params.map(js::Expr::from);
        let (mut stmts, value) = self.apart(|g| {
            let values = if let [(None, ty)] = &case.payload[..] {
                let read = g.reader(*ty);
                vec![call(read, vec![v, path])]
            } else {
                let names: Vec<String> = (case.payload.iter().enumerate())
                    .map(|(i, (name, _))| {
                        name.map_or_else(|| i.to_string(), |n| g.named(n.as_str()).into_owned())
                    })
                    .collect();
                let mut parts = Vec::new();
                for (at, (name, (_, ty))) in names.iter().zip(&case.payload).enumerate() {
                    let mut part = vec![js::Expr::str(name), g.reader(*ty)];
                    if let Some(default) = case.default_of(at) {
                        part.push(g.missing_part(default));
                    } else if matches!(g.types.get(*ty), Ty::Optional(_)) {
                        part.push(nothing());
                    }
                    parts.push(js::Expr::Array(part));
                }
                let names: Vec<_> = names.iter().map(String::as_str).collect();
                g.read_fields("readFields", v, path, parts, &names)
            };
            g.variant(ty, i, values)
        });
        stmts.push(Stmt::new(Js::Return(Some(value))));
        js::Func::arrow(params.to_vec(), stmts).into()
    }

    /// `() => value`, for a part that isn't there.
    fn missing_part(&mut self, default: &'p mosaic_ir::Code) -> js::Expr {
        let (mut stmts, value) = self.apart(|g| g.code(None, default, Want::Keep));
        stmts.push(Stmt::new(Js::Return(Some(value))));
        js::Func::arrow(Vec::new(), stmts).into()
    }

    /// `const [a, b] = readFields(v, path, […])`, with this function of the runtime.
    fn read_fields(
        &mut self,
        function: &'static str,
        v: js::Expr,
        path: js::Expr,
        parts: Vec<js::Expr>,
        names: &[&str],
    ) -> Vec<js::Expr> {
        let found = self.call(
            function,
            vec![v, path, js::Expr::Array(parts)],
            Span::default(),
        );
        let vars: Vec<_> = names.iter().map(|name| self.var(name)).collect();
        let bindings = vars.iter().map(|var| Some((Binding::Var(*var), None)));
        let binding = Binding::Array(bindings.collect(), None);
        let parts = vec![(binding, Some(found))];
        self.out.push(Stmt::new(Js::Let(Let::Const, parts)));
        vars.into_iter().map(js::Expr::from).collect()
    }

    /// Checks the condition of a refinement type.
    fn refined(&mut self, ty: TyId, value: js::Expr, path: js::Expr) -> js::Expr {
        let Ty::Refined(id) = self.program.types.get(ty) else {
            return value;
        };
        let refined = &self.program.refined[*id];
        let value = self.stable("x", value);
        let holds = self.meets(refined.condition, value.clone(), Span::default());
        let message = js::Expr::str(&format!("the value isn't a `{}`", refined.name));
        let bad = self.call("bad", vec![path, message], Span::default());
        js::Expr::cond(holds, value, bad)
    }

    /// `(name, path) => key`
    pub(super) fn json_key_reader(&mut self, ty: TyId) -> js::Func {
        let params = [self.var("name"), self.var("path")];
        let [name, path] = params.map(js::Expr::from);
        let (mut stmts, value) = self.apart(|g| g.read_key(ty, name, path));
        stmts.push(Stmt::new(Js::Return(Some(value))));
        js::Func::arrow(params.to_vec(), stmts)
    }

    fn read_key(&mut self, ty: TyId, name: js::Expr, path: js::Expr) -> js::Expr {
        let at = Span::default();
        if let Ty::Refined(id) = self.program.types.get(ty) {
            let found = self.read_key(self.program.refined[*id].base, name, path.clone());
            return self.refined(ty, found, path);
        }
        let text = self.call("readString", vec![name, path.clone()], at);
        match self.types.get(ty) {
            Ty::Str => text,
            Ty::Enum(..) => {
                let names = self.case_names(ty);
                self.call("readCase", vec![text, path, names], at)
            }
            Ty::Int(int) => {
                let bad = js::Expr::str("the key isn't a whole number that fits");
                let bad = self.call("bad", vec![path, bad], at);
                let (least, greatest) = int.range();
                let limits = [least, greatest].map(|n| number(n, true));
                let [least, greatest] = limits;
                let found = match int {
                    IntTy::I32 => self.call("parseInt32", vec![text], at),
                    _ => self.call("parseInteger", vec![text, least, greatest], at),
                };
                let found = js::Expr::binary(Binary::Else, found, bad);
                if int.bits() == 64 || *int == IntTy::I32 {
                    found
                } else {
                    call(js::Expr::global("Number"), vec![found])
                }
            }
            ty => unreachable!("{ty:?} can't be a key in JSON"),
        }
    }
}

/// `() => undefined`
fn nothing() -> js::Expr {
    js::Func::arrow(Vec::new(), Vec::new()).into()
}

/// `'' + x` next to a text is just `x`.
fn without_empty(text: js::Expr) -> js::Expr {
    match text {
        js::Expr::Binary(Binary::Add, sides) if matches!(&sides.0, js::Expr::Str(s) if s.as_str().is_empty()) => {
            sides.1
        }
        text => text,
    }
}
