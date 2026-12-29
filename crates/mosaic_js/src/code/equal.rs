//! Equality, order, keys, and values as text for tests: a function for each type that needs one.

use mosaic_base::Span;
use mosaic_ir::{Dim, OpaqueId, Ty, TyId};

use super::pattern::all;
use super::{Gen, Helper};
use crate::js::tree::{Binary, StmtKind as Js};
use crate::js::{self, Stmt, Var};

/// When two values count as the same.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Relation {
    /// `a == b`: numbers as usual, maps and sets in any order.
    Equal,
    /// Nobody could tell that one was replaced by the other. The order of maps and sets counts.
    Same,
}

impl Relation {
    const fn helper(self) -> Helper {
        match self {
            Self::Equal => Helper::Equal,
            Self::Same => Helper::Same,
        }
    }
}

fn nowhere() -> Span {
    Span::default()
}

fn or(a: js::Expr, b: js::Expr) -> js::Expr {
    js::Expr::binary(Binary::Or, a, b)
}

fn is(a: js::Expr, b: js::Expr) -> js::Expr {
    js::Expr::binary(Binary::Eq, a, b)
}

fn plus(a: js::Expr, b: js::Expr) -> js::Expr {
    js::Expr::binary(Binary::Add, a, b)
}

impl<'p> Gen<'p> {
    /// `a == b`
    pub(super) fn equal(&mut self, ty: TyId, a: js::Expr, b: js::Expr) -> js::Expr {
        self.related(ty, Relation::Equal, a, b)
    }

    /// Whether `===` is enough.
    fn is_primitive(&self, ty: TyId, relation: Relation) -> bool {
        match self.types.get(ty) {
            Ty::Bool | Ty::Char | Ty::Str | Ty::Color | Ty::Int(_) | Ty::Dim(Dim::Bytes) => true,
            Ty::Float | Ty::Float32 | Ty::Dim(_) => relation == Relation::Equal,
            Ty::Enum(id, _) => self.types.is_plain(*id),
            Ty::Optional(inner) => {
                !self.types.has_undefined(*inner) && self.is_primitive(*inner, relation)
            }
            // Functions, views, handles, and pictures if all are addresses.
            Ty::Opaque(id) => !self.can_be_pixels(*id),
            Ty::Struct(..) | Ty::Tuple(_) | Ty::List(_) | Ty::Map(..) | Ty::Set(_) => false,
            _ => true,
        }
    }

    /// Whether a type is that of pictures, and some have no address.
    fn can_be_pixels(&self, id: OpaqueId) -> bool {
        self.facts.has_pixels && self.program.opaques[id].name.as_str() == "image"
    }

    fn related(&mut self, ty: TyId, relation: Relation, a: js::Expr, b: js::Expr) -> js::Expr {
        if self.is_primitive(ty, relation) {
            return is(a, b);
        }
        let call = |f: js::Expr, args| js::Expr::call(f, args, nowhere());
        match self.types.get(ty) {
            Ty::Void | Ty::Never => js::Expr::Bool(true),
            Ty::Opaque(_) => self.call("samePicture", vec![a, b], nowhere()),
            // The two zeros are different values, and NaN is one.
            Ty::Float | Ty::Float32 | Ty::Dim(_) => {
                call(js::Expr::global("Object").member("is"), vec![a, b])
            }
            _ => {
                let f = self.relation(ty, relation);
                call(f, vec![a, b])
            }
        }
    }

    /// A function that compares two values, or `None` for `===`.
    pub fn same(&mut self, ty: TyId) -> Option<js::Expr> {
        (!self.is_primitive(ty, Relation::Same)).then(|| self.relation(ty, Relation::Same))
    }

    /// A function that compares two values.
    fn relation(&mut self, ty: TyId, relation: Relation) -> js::Expr {
        if matches!(self.types.get(ty), Ty::Float | Ty::Float32 | Ty::Dim(_))
            && relation == Relation::Same
        {
            return js::Expr::global("Object").member("is");
        }
        self.helper(relation.helper(), ty).into()
    }

    /// The body of a function `(a, b) => …` that compares two values.
    pub(super) fn equality(&mut self, ty: TyId, relation: Relation) -> js::Func {
        let params = [self.var("a"), self.var("b")];
        let [a, b] = params.map(js::Expr::from);
        let same = is(a.clone(), b.clone());
        // With `NaN` inside, `==` isn't true for a value and itself.
        let first = |g: &Self, rest| {
            if relation == Relation::Equal && g.has_nan(ty, &mut Vec::new()) {
                rest
            } else {
                or(same.clone(), rest)
            }
        };
        let value = match self.types.get(ty) {
            Ty::Struct(id, _) => {
                let fields = &self.program.structs[*id].fields;
                let tests = (fields.iter().enumerate()).map(|(i, field)| {
                    let [a, b] = [&a, &b].map(|x| self.part(x.clone(), ty, i as u32));
                    Some(self.related(field.ty, relation, a, b))
                });
                match all(tests.collect::<Vec<_>>()) {
                    Some(tests) => first(self, tests),
                    None => js::Expr::Bool(true),
                }
            }
            Ty::Tuple(parts) => {
                let tests = (parts.iter().enumerate()).map(|(i, part)| {
                    let [a, b] = [&a, &b].map(|x| self.part(x.clone(), ty, i as u32));
                    Some(self.related(*part, relation, a, b))
                });
                let tests = all(tests.collect::<Vec<_>>()).unwrap_or(js::Expr::Bool(true));
                first(self, tests)
            }
            Ty::Enum(id, _) => {
                let mut tests = Vec::new();
                let tag = a.clone().member("_tag");
                for (i, case) in self.program.enums[*id].cases.iter().enumerate() {
                    if case.payload.is_empty() {
                        continue;
                    }
                    let parts = (case.payload.iter().enumerate()).map(|(i, (_, ty))| {
                        let name = format!("_{i}");
                        let [a, b] = [&a, &b].map(|x| x.clone().member(&name));
                        Some(self.related(*ty, relation, a, b))
                    });
                    let parts = all(parts.collect::<Vec<_>>()).expect("it has parts");
                    let other = js::Expr::binary(Binary::Ne, tag.clone(), js::Expr::int(i as i64));
                    tests.push(Some(or(other, parts)));
                }
                let same_case = is(tag, b.clone().member("_tag"));
                let tests = std::iter::once(Some(same_case)).chain(tests);
                first(self, all(tests).expect("there is one"))
            }
            Ty::Optional(inner) => {
                let has =
                    |x: &js::Expr| js::Expr::binary(Binary::Ne, x.clone(), js::Expr::Undefined);
                let [x, y] = [&a, &b].map(|x| self.inside(x.clone(), ty));
                let inside = self.related(*inner, relation, x, y);
                or(
                    same,
                    all([Some(has(&a)), Some(has(&b)), Some(inside)]).expect("tests"),
                )
            }
            Ty::List(item) => {
                let f = self.relation_or_same(*item, relation);
                let name = if relation == Relation::Equal && self.has_nan(*item, &mut Vec::new()) {
                    "equalList"
                } else {
                    "sameList"
                };
                self.call(name, vec![a, b, f], nowhere())
            }
            Ty::Map(key, value) => {
                let is_simple = self.types.is_simple_key(*key);
                let key_ty = *key;
                let same_value = self.relation_or_same(*value, relation);
                match (relation, is_simple) {
                    (Relation::Same, true) => {
                        let same_key = self.relation_or_same(key_ty, relation);
                        self.call("sameMap", vec![a, b, same_key, same_value], nowhere())
                    }
                    (Relation::Equal, true) => {
                        self.call("equalMap", vec![a, b, same_value], nowhere())
                    }
                    // Entries are pairs with a text for the key in front.
                    (Relation::Same, false) => {
                        // The two zeros have the same text.
                        let same_key = (self.has_nan(key_ty, &mut Vec::new()))
                            .then(|| self.relation_or_same(key_ty, relation));
                        let pair = self.pair_relation(same_key, same_value);
                        let text = self.relation_or_same(mosaic_ir::TypeTable::STR, relation);
                        self.call("sameMap", vec![a, b, text, pair], nowhere())
                    }
                    (Relation::Equal, false) => {
                        let pair = self.pair_relation(None, same_value);
                        self.call("equalMap", vec![a, b, pair], nowhere())
                    }
                }
            }
            Ty::Set(item)
                if relation == Relation::Same
                    && !self.types.is_simple_key(*item)
                    && self.has_nan(*item, &mut Vec::new()) =>
            {
                let text = self.of_runtime("isSame");
                let same_item = self.relation_or_same(*item, relation);
                self.call("sameMap", vec![a, b, text, same_item], nowhere())
            }
            // Sets with texts for their items are maps, and those are what `keys` gives.
            Ty::Set(_) if relation == Relation::Same => self.call("sameSet", vec![a, b], nowhere()),
            Ty::Set(_) => self.call("equalSet", vec![a, b], nowhere()),
            _ => self.related(ty, relation, a, b),
        };
        js::Func::giving(params.to_vec(), value)
    }

    /// Compares entries `[key, value]`, the keys only if there is a function for them.
    fn pair_relation(&mut self, same_key: Option<js::Expr>, same: js::Expr) -> js::Expr {
        let params = [self.var("a"), self.var("b")];
        let compare = |same: js::Expr, i| {
            let args = params.map(|x| js::Expr::from(x).index(js::Expr::int(i)));
            js::Expr::call(same, args.to_vec(), nowhere())
        };
        let mut test = compare(same, 1);
        if let Some(same_key) = same_key {
            test = js::Expr::binary(Binary::And, compare(same_key, 0), test);
        }
        js::Func::giving(params.to_vec(), test).into()
    }

    /// A function that compares, also where `===` would do.
    fn relation_or_same(&mut self, ty: TyId, relation: Relation) -> js::Expr {
        if !self.is_primitive(ty, relation) {
            if matches!(self.types.get(ty), Ty::Void) {
                return js::Func::giving(Vec::new(), js::Expr::Bool(true)).into();
            }
            return self.relation(ty, relation);
        }
        self.of_runtime("isSame")
    }

    /// Whether a value of the type can have a number inside that isn't equal to itself.
    fn has_nan(&self, ty: TyId, seen: &mut Vec<TyId>) -> bool {
        let ty = self.types.base(ty);
        if seen.contains(&ty) {
            return false;
        }
        match self.types.get(ty) {
            Ty::Dim(Dim::Bytes) => false,
            Ty::Float | Ty::Float32 | Ty::Dim(_) => true,
            Ty::Optional(of) | Ty::List(of) | Ty::Map(_, of) => {
                seen.push(ty);
                self.has_nan(*of, seen)
            }
            Ty::Tuple(parts) => {
                seen.push(ty);
                parts.iter().any(|part| self.has_nan(*part, seen))
            }
            Ty::Struct(id, _) => {
                seen.push(ty);
                let fields = &self.program.structs[*id].fields;
                fields.iter().any(|field| self.has_nan(field.ty, seen))
            }
            Ty::Enum(id, _) => {
                seen.push(ty);
                let cases = &self.program.enums[*id].cases;
                (cases.iter()).any(|c| c.payload.iter().any(|(_, ty)| self.has_nan(*ty, seen)))
            }
            // Keys are compared as such, where NaN is one.
            _ => false,
        }
    }

    // Order

    /// A function that gives a number below 0, 0 or above 0, or NaN if the two have no order.
    pub(super) fn comparer(&mut self, ty: TyId) -> Var {
        self.helper(Helper::Compare, ty)
    }

    pub(super) fn comparison(&mut self, ty: TyId) -> js::Func {
        let params = [self.var("a"), self.var("b")];
        let [a, b] = params.map(js::Expr::from);
        let Ty::Tuple(parts) = self.types.get(ty) else {
            let value = self.order_of(ty, a, b);
            return js::Func::giving(params.to_vec(), value);
        };
        // The first that differs decides. NaN is no 0 but counts as false, so it has to be looked at.
        let c = self.changing_var("c");
        let mut stmts = vec![Stmt::variable(c, None)];
        for (i, part) in parts.iter().enumerate() {
            let [a, b] = [&a, &b].map(|x| self.part(x.clone(), ty, i as u32));
            let order = self.order_of(*part, a, b);
            if i + 1 == parts.len() {
                stmts.push(Stmt::new(Js::Return(Some(order))));
            } else {
                let set = js::Expr::assign(c.into(), order);
                let differs = js::Expr::binary(Binary::Ne, set, js::Expr::int(0));
                let leave = Stmt::new(Js::Return(Some(c.into())));
                stmts.push(Stmt::new(Js::If(differs, vec![leave], Vec::new())));
            }
        }
        js::Func::arrow(params.to_vec(), stmts)
    }

    fn order_of(&mut self, ty: TyId, a: js::Expr, b: js::Expr) -> js::Expr {
        match self.types.get(ty) {
            Ty::Str => self.call("compareText", vec![a, b], nowhere()),
            Ty::Tuple(_) => {
                let f = self.comparer(ty);
                js::Expr::call(f.into(), vec![a, b], nowhere())
            }
            // Infinities have no difference, and BigInts give one that isn't a number.
            _ => self.call("compare", vec![a, b], nowhere()),
        }
    }

    // Keys

    /// A function that makes a text of a key: the same one for keys that are the same, and different ones for others.
    pub(super) fn key(&mut self, ty: TyId) -> js::Expr {
        self.helper(Helper::Key, ty).into()
    }

    pub(super) fn key_function(&mut self, ty: TyId) -> js::Func {
        let x = self.var("x");
        let value = self.key_text(ty, x.into());
        js::Func::giving(vec![x], value)
    }

    fn key_part(&mut self, ty: TyId, x: js::Expr) -> js::Expr {
        match self.types.get(ty) {
            Ty::Struct(..) | Ty::Tuple(_) | Ty::List(_) | Ty::Map(..) | Ty::Set(_) => {
                let f = self.key(ty);
                js::Expr::call(f, vec![x], nowhere())
            }
            Ty::Enum(id, _) if !self.types.is_plain(*id) => {
                let f = self.key(ty);
                js::Expr::call(f, vec![x], nowhere())
            }
            Ty::Optional(_) => {
                let f = self.key(ty);
                js::Expr::call(f, vec![x], nowhere())
            }
            _ => self.key_text(ty, x),
        }
    }

    fn key_text(&mut self, ty: TyId, x: js::Expr) -> js::Expr {
        let text = js::Expr::str;
        match self.types.get(ty) {
            Ty::Void | Ty::Never => text(""),
            // The length in front shows where it ends.
            Ty::Str => plus(plus(x.clone().member("length"), text(":")), x),
            Ty::Struct(id, _) => {
                let fields: Vec<_> = (self.program.structs[*id].fields.iter())
                    .map(|field| field.ty)
                    .collect();
                self.key_of_parts(text("("), &fields, |g, i| g.part(x.clone(), ty, i))
            }
            Ty::Tuple(parts) => {
                self.key_of_parts(text("("), parts, |g, i| g.part(x.clone(), ty, i))
            }
            Ty::Enum(id, _) if !self.types.is_plain(*id) => {
                let tag = x.clone().member("_tag");
                let mut value = plus(tag.clone(), text(""));
                for (i, case) in self.program.enums[*id].cases.iter().enumerate().rev() {
                    if case.payload.is_empty() {
                        continue;
                    }
                    let types: Vec<_> = case.payload.iter().map(|(_, ty)| *ty).collect();
                    let part = |_: &mut Self, i| x.clone().member(&format!("_{i}"));
                    let name = text(&format!("{i}("));
                    let parts = self.key_of_parts(name, &types, part);
                    value = js::Expr::cond(is(tag.clone(), js::Expr::int(i as i64)), parts, value);
                }
                value
            }
            Ty::Optional(inner) => {
                let inside = self.inside(x.clone(), ty);
                let inside = self.key_part(*inner, inside);
                let some = plus(text("+"), inside);
                js::Expr::cond(is(x, js::Expr::Undefined), text("-"), some)
            }
            Ty::List(item) => {
                // `map` of bytes gives bytes again.
                let texts = if self.types.is_bytes(ty) {
                    x
                } else {
                    let part = self.key_of_item(*item);
                    js::Expr::method(x, "map", vec![part])
                };
                plus(
                    plus(text("["), js::Expr::method(texts, "join", Vec::new())),
                    text("]"),
                )
            }
            Ty::Set(item) => {
                let f = if self.types.is_simple_key(*item) {
                    self.key_of_item(*item)
                } else {
                    let (_, text) = (self.var("_"), self.var("k"));
                    let unused = self.var("x");
                    js::Func::giving(vec![unused, text], text.into()).into()
                };
                self.call("keyOfEntries", vec![x, f], nowhere())
            }
            Ty::Map(key, value) => {
                let is_simple = self.types.is_simple_key(*key);
                let [v, k] = [self.var("v"), self.var("k")];
                let (name, of) = if is_simple {
                    (self.key_part(*key, k.into()), js::Expr::from(v))
                } else {
                    (k.into(), js::Expr::from(v).index(js::Expr::int(1)))
                };
                let value = self.key_part(*value, of);
                let pair = plus(plus(name, text("=")), value);
                let f = js::Func::giving(vec![v, k], pair).into();
                self.call("keyOfEntries", vec![x, f], nowhere())
            }
            Ty::Opaque(id) if self.can_be_pixels(*id) => {
                self.call("keyOfPicture", vec![x], nowhere())
            }
            // Numbers, and values that are numbers.
            _ => plus(text(""), x),
        }
    }

    fn key_of_item(&mut self, item: TyId) -> js::Expr {
        let x = self.var("x");
        let text = self.key_part(item, x.into());
        js::Func::giving(vec![x], text).into()
    }

    /// `(a,b)`
    fn key_of_parts(
        &mut self,
        open: js::Expr,
        types: &[TyId],
        mut part: impl FnMut(&mut Self, u32) -> js::Expr,
    ) -> js::Expr {
        let mut value = open;
        for (i, ty) in types.iter().enumerate() {
            if i > 0 {
                value = plus(value, js::Expr::str(","));
            }
            let x = part(self, i as u32);
            let text = self.key_part(*ty, x);
            // `'' +` isn't needed behind a text.
            value = match text {
                js::Expr::Binary(Binary::Add, sides) if matches!(&sides.0, js::Expr::Str(s) if s.as_str().is_empty()) => {
                    plus(value, sides.1)
                }
                text => plus(value, text),
            };
        }
        plus(value, js::Expr::str(")"))
    }

    // Values as text, as a program would write them

    /// A function that writes a value for somebody who reads the result of a test.
    pub(super) fn show_function(&mut self, ty: TyId) -> js::Func {
        let x = self.var("x");
        let value = self.show_text(ty, x.into());
        js::Func::giving(vec![x], value)
    }

    fn show(&mut self, ty: TyId) -> js::Expr {
        self.helper(Helper::Show, ty).into()
    }

    fn show_text(&mut self, ty: TyId, x: js::Expr) -> js::Expr {
        let text = js::Expr::str;
        let call = |f, x| js::Expr::call(f, vec![x], nowhere());
        match self.types.get(ty) {
            Ty::Void | Ty::Never => text("void"),
            Ty::Str => self.call("showText", vec![x], nowhere()),
            Ty::Char => {
                let c = js::Expr::method(js::Expr::global("String"), "fromCodePoint", vec![x]);
                self.call("showText", vec![c], nowhere())
            }
            Ty::Color | Ty::Dim(_) | Ty::Int(_) | Ty::Bool | Ty::Float | Ty::Float32 => {
                self.text_of(x, ty, false)
            }
            Ty::Optional(inner) => {
                let inside = self.inside(x.clone(), ty);
                let is_wrapped = self.types.is_wrapped(ty);
                let f = self.show(*inner);
                let mut some = call(f, inside.clone());
                if is_wrapped {
                    some =
                        js::Expr::cond(is(inside, js::Expr::Undefined), text("some(none)"), some);
                }
                js::Expr::cond(is(x, js::Expr::Undefined), text("none"), some)
            }
            Ty::List(item) => {
                let f = self.show(*item);
                self.call("showAll", vec![text("["), x, f, text("]")], nowhere())
            }
            Ty::Set(item) => {
                let f = self.show(*item);
                let items = js::Expr::method(x, "values", Vec::new());
                self.call(
                    "showAll",
                    vec![text("Set(["), items, f, text("])")],
                    nowhere(),
                )
            }
            Ty::Map(key, value) => {
                let is_simple = self.types.is_simple_key(*key);
                let entry = self.var("e");
                let [k, v] = [0, 1].map(|i| js::Expr::from(entry).index(js::Expr::int(i)));
                let (f, g) = (self.show(*key), self.show(*value));
                let pair = plus(plus(call(f, k), text(": ")), call(g, v));
                let f = js::Func::giving(vec![entry], pair).into();
                let size = x.clone().member("size");
                let items = if is_simple {
                    x
                } else {
                    js::Expr::method(x, "values", Vec::new())
                };
                let shown = self.call("showAll", vec![text("["), items, f, text("]")], nowhere());
                js::Expr::cond(size, shown, text("[:]"))
            }
            Ty::Tuple(parts) => {
                let mut value = text("(");
                for (i, part) in parts.iter().enumerate() {
                    if i > 0 {
                        value = plus(value, text(", "));
                    }
                    let f = self.show(*part);
                    value = plus(value, call(f, x.clone().index(js::Expr::int(i as i64))));
                }
                plus(value, text(")"))
            }
            Ty::Struct(id, _) => {
                let of = &self.program.structs[*id];
                let mut value = text(&format!("{}(", of.name));
                for (i, field) in of.fields.iter().enumerate() {
                    let comma = if i > 0 { ", " } else { "" };
                    value = plus(value, text(&format!("{comma}{}: ", field.name)));
                    let f = self.show(field.ty);
                    value = plus(value, call(f, self.part(x.clone(), ty, i as u32)));
                }
                plus(value, text(")"))
            }
            Ty::Enum(id, _) => {
                let is_plain = self.types.is_plain(*id);
                let cases = self.program.enums[*id].cases.iter();
                let names = cases.clone().map(|case| text(&format!(".{}", case.name)));
                let tag = if is_plain {
                    x.clone()
                } else {
                    x.clone().member("_tag")
                };
                let mut value = js::Expr::Array(names.collect()).index(tag.clone());
                for (i, case) in cases.enumerate().rev() {
                    if case.payload.is_empty() {
                        continue;
                    }
                    let mut shown = text(&format!(".{}(", case.name));
                    for (i, (_, ty)) in case.payload.iter().enumerate() {
                        if i > 0 {
                            shown = plus(shown, text(", "));
                        }
                        let f = self.show(*ty);
                        shown = plus(shown, call(f, x.clone().member(&format!("_{i}"))));
                    }
                    let shown = plus(shown, text(")"));
                    value = js::Expr::cond(is(tag.clone(), js::Expr::int(i as i64)), shown, value);
                }
                value
            }
            _ => text("a value"),
        }
    }
}
