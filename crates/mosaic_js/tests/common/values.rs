//! Values as a text that says everything about them, written by JavaScript and by Rust, for comparing the two.
//!
//! What a value looks like in JavaScript is written down here a second time, from the README of the runtime, so that a mistake of the generator
//! doesn't hide itself.

use mosaic_base::Symbol;
use mosaic_ir::const_intrinsics::float_to_string;
use mosaic_ir::{Dim, Program, Ty, TyId};
use mosaic_js::js::tree::{Binary, Expr as E, Func, Name, Var, Vars};

fn add(parts: Vec<E>) -> E {
    let mut parts = parts.into_iter();
    let first = parts.next().expect("a part");
    parts.fold(first, |a, b| E::binary(Binary::Add, a, b))
}

pub fn base(program: &Program, mut ty: TyId) -> TyId {
    while let Ty::Refined(id) = program.types.get(ty) {
        ty = program.refined[*id].base;
    }
    ty
}

/// Whether the key of a map stands for itself, and no text stands for it.
fn is_simple(program: &Program, ty: TyId) -> bool {
    match program.types.get(base(program, ty)) {
        Ty::Bool | Ty::Char | Ty::Str | Ty::Color | Ty::Int(_) | Ty::Dim(Dim::Bytes) => true,
        Ty::Enum(id, _) => is_plain(program, *id),
        Ty::Optional(inner) => !has_undefined(program, *inner) && is_simple(program, *inner),
        _ => false,
    }
}

fn is_plain(program: &Program, id: mosaic_ir::EnumId) -> bool {
    program.enums[id].cases.iter().all(|c| c.payload.is_empty())
}

fn has_undefined(program: &Program, ty: TyId) -> bool {
    let ty = program.types.get(base(program, ty));
    matches!(ty, Ty::Optional(_) | Ty::Void)
}

/// Functions `x => text` for types.
pub struct Writer<'a> {
    pub program: &'a Program,
    pub vars: &'a mut Vars,
    /// Those that are done or being written. Types can have themselves inside.
    pub done: Vec<(TyId, Var)>,
    /// The functions.
    pub items: Vec<(Var, E)>,
}

impl Writer<'_> {
    fn var(&mut self, name: &str) -> Var {
        self.vars.add(Symbol::new(name))
    }

    /// The function for a type.
    pub fn of(&mut self, ty: TyId) -> E {
        let ty = base(self.program, ty);
        if let Some((_, var)) = self.done.iter().find(|(t, _)| *t == ty) {
            return (*var).into();
        }
        let name = self.var("write");
        self.done.push((ty, name));
        let x = self.var("x");
        let body = self.text(ty, x.into());
        self.items.push((name, Func::giving(vec![x], body).into()));
        name.into()
    }

    fn call(&mut self, ty: TyId, x: E) -> E {
        E::call(self.of(ty), vec![x], Default::default())
    }

    fn all(&mut self, open: &str, items: E, give: E, close: &str) -> E {
        let list = E::method(E::global("Array"), "from", vec![items, give]);
        add(vec![
            E::str(open),
            E::method(list, "join", vec![E::str(",")]),
            E::str(close),
        ])
    }

    fn parts(&mut self, open: &str, parts: Vec<(TyId, E)>, close: &str) -> E {
        let mut all = vec![E::str(open)];
        for (ty, x) in parts {
            all.push(self.call(ty, x));
            all.push(E::str(","));
        }
        all.push(E::str(close));
        add(all)
    }

    fn text(&mut self, ty: TyId, x: E) -> E {
        let program = self.program;
        let checked = |name: &str, x: E| E::call(E::global(name), vec![x], Default::default());
        match program.types.get(ty) {
            Ty::Void | Ty::Never => E::str("()"),
            Ty::Bool => checked("checkBool", x),
            Ty::Int(ty) if ty.bits() == 64 => checked("checkBig", x),
            Ty::Dim(Dim::Bytes) => checked("checkBig", x),
            Ty::Int(_) | Ty::Color => checked("checkInt", x),
            Ty::Float | Ty::Float32 | Ty::Dim(_) => checked("checkFloat", x),
            Ty::Str => checked("checkText", x),
            Ty::Char => {
                let c = E::method(E::global("String"), "fromCodePoint", vec![x]);
                checked("checkText", c)
            }
            Ty::Tuple(parts) => {
                let parts = (0..).zip(parts);
                let parts = parts
                    .map(|(i, ty)| (*ty, x.clone().index(E::int(i))))
                    .collect();
                self.parts("(", parts, ")")
            }
            Ty::Struct(id, _) => {
                let fields = program.structs[*id].fields.iter();
                let parts = fields.map(|field| {
                    let name = Name::field(field.name.as_str());
                    (field.ty, x.clone().named(name))
                });
                self.parts("(", parts.collect(), ")")
            }
            Ty::Enum(id, _) if is_plain(program, *id) => {
                add(vec![E::str("."), checked("checkInt", x), E::str("()")])
            }
            Ty::Enum(id, _) => {
                let tag = x.clone().member("_tag");
                let mut all = E::str("no such case");
                for (i, case) in program.enums[*id].cases.iter().enumerate() {
                    let parts = case.payload.iter().enumerate();
                    let parts = parts.map(|(i, (_, ty))| (*ty, x.clone().member(&format!("_{i}"))));
                    let this = self.parts(&format!(".{i}("), parts.collect(), ")");
                    let is = E::binary(Binary::Eq, tag.clone(), E::int(i as i64));
                    all = E::cond(is, this, all);
                }
                all
            }
            Ty::Optional(inner) => {
                let is_none = E::binary(Binary::Eq, x.clone(), E::Undefined);
                let inside = if has_undefined(program, *inner) {
                    x.member("_v")
                } else {
                    x
                };
                let some = add(vec![E::str("+"), self.call(*inner, inside)]);
                E::cond(is_none, E::str("-"), some)
            }
            Ty::List(item) => {
                let is_byte =
                    *program.types.get(base(program, *item)) == Ty::Int(mosaic_ir::IntTy::U8);
                let list = checked(if is_byte { "checkBytes" } else { "checkList" }, x);
                let give = self.of(*item);
                self.all("[", list, give, "]")
            }
            Ty::Set(item) => {
                let items = E::method(x, "values", Vec::new());
                let give = self.of(*item);
                self.all("{", items, give, "}")
            }
            Ty::Map(key, value) => {
                let items = if is_simple(program, *key) {
                    x
                } else {
                    E::method(x, "values", Vec::new())
                };
                let entry = self.var("entry");
                let [k, v] = [0, 1].map(|i| E::from(entry).index(E::int(i)));
                let pair = add(vec![self.call(*key, k), E::str("="), self.call(*value, v)]);
                let give = Func::giving(vec![entry], pair).into();
                self.all("{", items, give, "}")
            }
            Ty::Func { .. } => E::str("a function"),
            other => panic!("values of {other:?} can't be compared"),
        }
    }
}

/// A float as JavaScript writes it, and `-0` apart from 0.
pub fn float(x: f64) -> String {
    if x == 0.0 && x.is_sign_negative() {
        "-0".to_owned()
    } else {
        float_to_string(x)
    }
}

/// A text with its length, so that nothing in it can be mistaken for something else.
pub fn text(s: &str) -> String {
    format!("{}:{s}", s.encode_utf16().count())
}

/// What the functions above use. Everything is tested for being what it should be.
pub const CHECKS: &str = r"
const wrong = (what, x) => { throw Error('NOT ' + what + ': ' + String(x) + (Object.is(x, -0) ? ' (-0)' : '')) };
globalThis.checkBool = x => typeof x === 'boolean' ? '' + x : wrong('a bool', x);
globalThis.checkBig = x => typeof x === 'bigint' ? '' + x : wrong('a big integer', x);
globalThis.checkInt = x => typeof x === 'number' && x % 1 === 0 && !Object.is(x, -0) ? '' + x : wrong('an integer', x);
globalThis.checkFloat = x => typeof x === 'number' ? Object.is(x, -0) ? '-0' : '' + x : wrong('a float', x);
globalThis.checkText = x => typeof x === 'string' ? x.length + ':' + x : wrong('a text', x);
globalThis.checkList = x => Array.isArray(x) ? x : wrong('a list', x);
globalThis.checkBytes = x => x?.constructor?.name === 'Uint8Array' ? [...x] : wrong('bytes', x);
";
