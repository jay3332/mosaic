//! Values that are made: constants, structs, enums, maps and texts.

use mosaic_base::{Span, Symbol};
use mosaic_ir::const_intrinsics::float_to_string;
use mosaic_ir::{Const, Conversion, Dim, Expr, ExprKind, Ty, TyId};

use super::Gen;
use super::expr::Want;
use crate::js::tree::{Binary, Prop};
use crate::js::{self, Name};

/// The most bytes that are written as numbers. In base64 they are shorter, but that needs a function of the runtime.
const FEW_BYTES: usize = 16;

fn base64(bytes: &[u8]) -> String {
    const SIGNS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for group in bytes.chunks(3) {
        let at = |i: usize| u32::from(group.get(i).copied().unwrap_or(0));
        let bits = at(0) << 16 | at(1) << 8 | at(2);
        for i in 0..=group.len() {
            out.push(char::from(SIGNS[(bits >> (18 - 6 * i) & 63) as usize]));
        }
    }
    while !out.len().is_multiple_of(4) {
        out.push('=');
    }
    out
}

impl<'p> Gen<'p> {
    pub(super) fn constant(&mut self, c: &Const, ty: TyId) -> js::Expr {
        match c {
            Const::Bool(b) => js::Expr::Bool(*b),
            Const::Int(i) if *self.types.get(ty) == Ty::Opaque(self.theme_type()) => {
                self.theme(*i as u32)
            }
            Const::Int(i) if self.types.is_big(ty) => js::Expr::Big(Symbol::new(&i.to_string())),
            Const::Int(i) => js::Expr::Num(*i as f64),
            Const::Float(x) => js::Expr::Num(*x),
            Const::Char(c) => js::Expr::int(u32::from(*c).into()),
            Const::Str(text) => self.text(*text),
            Const::Color(c) => js::Expr::int((*c).into()),
            Const::Void => js::Expr::Undefined,
            Const::Bytes(bytes) if bytes.len() <= FEW_BYTES => {
                let numbers = bytes.iter().map(|byte| js::Expr::int((*byte).into()));
                let numbers = js::Expr::Array(numbers.collect());
                self.list_of(numbers, ty)
            }
            Const::Bytes(bytes) => {
                let text = js::Expr::str(&base64(bytes));
                self.call("bytesFrom", vec![text], Span::default())
            }
        }
    }

    /// A struct with these fields.
    pub(super) fn struct_of(&self, ty: TyId, values: Vec<js::Expr>) -> js::Expr {
        let Ty::Struct(id, _) = self.types.get(ty) else {
            return js::Expr::Array(values);
        };
        let fields = &self.program.structs[*id].fields;
        let props = fields.iter().zip(values);
        js::Expr::Object(
            props
                .map(|(field, value)| Prop::Named(Name::field(field.name.as_str()), value))
                .collect(),
        )
    }

    /// `a.field`, or a part of a tuple.
    pub(super) fn part(&self, of: js::Expr, ty: TyId, i: u32) -> js::Expr {
        match self.types.get(ty) {
            Ty::Struct(id, _) => {
                let field = &self.program.structs[*id].fields[i as usize];
                of.named(Name::field(field.name.as_str()))
            }
            _ => of.index(js::Expr::int(i.into())),
        }
    }

    /// A case of an enum with its parts.
    pub(super) fn variant(&self, ty: TyId, case: u32, parts: Vec<js::Expr>) -> js::Expr {
        if matches!(self.types.get(ty), Ty::Enum(id, _) if self.types.is_plain(*id)) {
            return js::Expr::int(case.into());
        }
        let mut props = vec![Prop::Named(Name::new("_tag"), js::Expr::int(case.into()))];
        for (i, part) in parts.into_iter().enumerate() {
            props.push(Prop::Named(Name::new(&format!("_{i}")), part));
        }
        js::Expr::Object(props)
    }

    /// The set of the items of a new list.
    pub(super) fn set_of(&mut self, items: js::Expr, item: TyId) -> js::Expr {
        if self.types.is_simple_key(item) {
            let args = match items {
                js::Expr::Array(items) if items.is_empty() => Vec::new(),
                items => vec![items],
            };
            return new("Set", args);
        }
        let key = self.key(item);
        self.call("setFrom", vec![items, key], Span::default())
    }

    pub(super) fn map(&mut self, entries: &'p [(Expr, Expr)], ty: TyId) -> js::Expr {
        let Ty::Map(key, _) = self.types.get(ty) else {
            unreachable!("a map has the type of one");
        };
        let mut parts = Vec::with_capacity(entries.len() * 2);
        for (key, value) in entries {
            parts.extend([(key, Want::Keep), (value, Want::Keep)]);
        }
        let mut values = self.values(&parts).into_iter();
        let mut pairs = Vec::with_capacity(entries.len());
        while let (Some(key), Some(value)) = (values.next(), values.next()) {
            pairs.push(js::Expr::Array(vec![key, value]));
        }
        if self.types.is_simple_key(*key) {
            let args = if pairs.is_empty() {
                Vec::new()
            } else {
                vec![js::Expr::Array(pairs)]
            };
            return new("Map", args);
        }
        if pairs.is_empty() {
            return new("Map", Vec::new());
        }
        let key = self.key(*key);
        self.call(
            "mapFrom",
            vec![js::Expr::Array(pairs), key],
            Span::default(),
        )
    }

    /// Texts and values with a text, joined.
    pub(super) fn concat(&mut self, parts: &'p [Expr]) -> js::Expr {
        // Numbers and the like become text by themselves.
        let mut wanted = Vec::with_capacity(parts.len());
        for part in parts {
            match &part.kind {
                ExprKind::Convert(Conversion::ToString, of) => wanted.push((&**of, Want::Read)),
                _ => wanted.push((part, Want::Read)),
            }
        }
        let values = self.values(&wanted);
        let mut pieces: Vec<Piece> = Vec::new();
        let mut add = |piece: Piece| match (pieces.last_mut(), piece) {
            (_, Piece::Text(text)) if text.is_empty() => {}
            (Some(Piece::Text(before)), Piece::Text(text)) => before.push_str(&text),
            (_, piece) => pieces.push(piece),
        };
        for (value, (e, _)) in values.into_iter().zip(&wanted) {
            match self.text_of(value, e.ty, true) {
                js::Expr::Str(text) => add(Piece::Text(text.as_str().to_owned())),
                js::Expr::Num(x) => add(Piece::Text(float_to_string(x))),
                js::Expr::Bool(b) => add(Piece::Text(b.to_string())),
                // A number and its unit.
                js::Expr::Binary(Binary::Add, sides) if matches!(sides.1, js::Expr::Str(_)) => {
                    let (number, unit) = *sides;
                    match number {
                        js::Expr::Num(x) => {
                            add(Piece::Text(float_to_string(x)));
                        }
                        number => add(Piece::Value(number, false)),
                    }
                    if let js::Expr::Str(unit) = unit {
                        add(Piece::Text(unit.as_str().to_owned()));
                    }
                }
                value => {
                    let is_text = matches!(
                        self.types.get(e.ty),
                        Ty::Str | Ty::Char | Ty::Color | Ty::Float32 | Ty::Dim(Dim::Ratio)
                    );
                    add(Piece::Value(value, is_text));
                }
            }
        }
        joined(pieces)
    }
}

/// `new Name(…)`
pub(super) fn new(name: &str, args: Vec<js::Expr>) -> js::Expr {
    js::Expr::New(Box::new(js::tree::Call {
        callee: js::Expr::global(name),
        args,
        optional: false,
        at: Span::default(),
    }))
}

/// `{ _a: …, _b: … }`
pub(super) fn object(parts: Vec<(&str, js::Expr)>) -> js::Expr {
    let props = parts.into_iter();
    js::Expr::Object(
        props
            .map(|(name, value)| Prop::Named(Name::new(name), value))
            .collect(),
    )
}

/// A part of a text.
enum Piece {
    Text(String),
    /// And whether it is a text already.
    Value(js::Expr, bool),
}

/// A template, or a sum where that is shorter.
fn joined(pieces: Vec<Piece>) -> js::Expr {
    let texts = pieces
        .iter()
        .filter(|p| matches!(p, Piece::Text(_)))
        .count();
    let values = pieces.len() - texts;
    if values == 0 {
        return match pieces.into_iter().next() {
            Some(Piece::Text(text)) => js::Expr::str(&text),
            _ => js::Expr::str(""),
        };
    }
    // `"a"+b` has 2 characters for each text and 1 between two parts, `` `a${b}` `` has 3 for each value and 2 in all.
    let starts_as_text = |pieces: &[Piece]| {
        let is_text = |p: &Piece| matches!(p, Piece::Text(_) | Piece::Value(_, true));
        pieces.iter().take(2).any(is_text) && (pieces.len() > 1 || is_text(&pieces[0]))
    };
    if texts * 2 + pieces.len() - 1 <= values * 3 + 2 && starts_as_text(&pieces) {
        let parts = pieces.into_iter().map(|p| match p {
            Piece::Text(text) => js::Expr::str(&text),
            Piece::Value(value, _) => value,
        });
        return parts
            .reduce(|a, b| js::Expr::binary(Binary::Add, a, b))
            .expect("there is a value");
    }
    let mut out = vec![String::new()];
    let mut parts = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Text(text) => out
                .last_mut()
                .expect("one more than values")
                .push_str(&text),
            Piece::Value(value, _) => {
                parts.push(value);
                out.push(String::new());
            }
        }
    }
    let out = out.iter().map(|text| Symbol::new(text)).collect();
    js::Expr::Template(Box::new((out, parts)))
}
