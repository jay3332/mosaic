//! Values of the interpreter, and constants for calling functions of all kinds.

use mosaic_interp::Value;
use mosaic_ir::builder::make;
use mosaic_ir::*;

use super::values::{base, float, text};

/// The text of a value, as [`super::values::Writer`] writes it.
pub fn show(program: &Program, ty: TyId, value: &Value) -> String {
    let ty = base(program, ty);
    let parts = |open: &str, types: Vec<TyId>, values: &[Value], close: &str| {
        let parts = types.iter().zip(values);
        let parts: String = parts.map(|(ty, v)| show(program, *ty, v) + ",").collect();
        format!("{open}{parts}{close}")
    };
    match (program.types.get(ty), value) {
        (Ty::Optional(inner), value) => match value.clone().into_option() {
            None => "-".to_owned(),
            Some(value) => format!("+{}", show(program, *inner, &value)),
        },
        (_, Value::Void) => "()".to_owned(),
        (_, Value::Bool(b)) => b.to_string(),
        (_, Value::Int(i)) => i.to_string(),
        (_, Value::UInt64(i)) => i.to_string(),
        (_, Value::Color(i)) => i.to_string(),
        (_, Value::Float(x)) => float(*x),
        (_, Value::Str(s)) => text(s),
        (_, Value::Char(c)) => text(&c.to_string()),
        (Ty::Tuple(types), Value::Struct(all)) => parts("(", types.clone(), all.as_slice(), ")"),
        (Ty::Struct(id, _), Value::Struct(all)) => {
            let fields = program.structs[*id].fields.iter();
            parts("(", fields.map(|f| f.ty).collect(), all.as_slice(), ")")
        }
        (Ty::Enum(id, _), Value::Enum(case, all)) => {
            let types = program.enums[*id].cases[*case as usize].payload.iter();
            let types = types.map(|(_, ty)| *ty).collect();
            parts(&format!(".{case}("), types, all.as_slice(), ")")
        }
        (Ty::List(item), Value::List(items)) => {
            let items = items.iter().map(|v| show(program, *item, &v));
            format!("[{}]", items.collect::<Vec<_>>().join(","))
        }
        (Ty::Set(item), Value::Set(items)) => {
            let items = items.iter().map(|v| show(program, *item, v));
            format!("{{{}}}", items.collect::<Vec<_>>().join(","))
        }
        (Ty::Map(key, item), Value::Map(items)) => {
            let items = (items.iter())
                .map(|(k, v)| format!("{}={}", show(program, *key, k), show(program, *item, v)));
            format!("{{{}}}", items.collect::<Vec<_>>().join(","))
        }
        (_, Value::Func(_)) => "a function".to_owned(),
        (ty, v) => panic!("{v:?} isn't a {ty:?}"),
    }
}

/// Whether values of a type are only data, and those that there are can be written down.
pub fn is_data(program: &Program, ty: TyId) -> bool {
    fn go(program: &Program, ty: TyId, inside: &mut Vec<TyId>) -> bool {
        if inside.contains(&ty) {
            return true;
        }
        inside.push(ty);
        match program.types.get(ty) {
            Ty::Void | Ty::Bool | Ty::Char | Ty::Str | Ty::Color => true,
            Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) => true,
            Ty::Optional(ty) | Ty::List(ty) | Ty::Set(ty) => go(program, *ty, inside),
            Ty::Map(key, value) => go(program, *key, inside) && go(program, *value, inside),
            Ty::Tuple(types) => types.iter().all(|ty| go(program, *ty, inside)),
            Ty::Struct(id, _) => {
                let mut fields = program.structs[*id].fields.iter();
                fields.all(|f| go(program, f.ty, inside))
            }
            Ty::Enum(id, _) => {
                let mut parts = program.enums[*id].cases.iter().flat_map(|c| &c.payload);
                parts.all(|(_, ty)| go(program, *ty, inside))
            }
            _ => false,
        }
    }
    go(program, ty, &mut Vec::new())
}

/// Makes constants.
pub struct Random<'a> {
    pub program: &'a Program,
    pub state: u64,
    /// Whether there are integers far from 0. Some functions make lists as long as an argument says.
    pub has_big: bool,
}

const FLOATS: &[f64] = &[
    0.0,
    -0.0,
    1.0,
    -1.0,
    0.5,
    1.5,
    2.5,
    -2.5,
    0.1,
    3.0,
    100.0,
    1e21,
    1e-7,
    123_456.789,
    2_147_483_647.0,
    2_147_483_648.0,
    -2_147_483_649.0,
    9_007_199_254_740_993.0,
    1.8e19,
    f64::INFINITY,
    f64::NEG_INFINITY,
    f64::NAN,
    5e-324,
    f64::MAX,
];

const TEXTS: &[&str] = &[
    "",
    "a",
    "b",
    "ab",
    "one two one",
    "Ünï cödé",
    "👩‍👩‍👧é",
    "a,b,,c",
    " \t x\r\ny\n",
    "12",
    "-7",
    "1.5e3",
    "true",
    "null",
    "\"q\" \\ \u{1}\u{2028}",
    "ΟΔΟΣ Straße",
    "2024-02-29",
    "2024-02-29T12:30:00Z",
    "#ff8800",
    "\u{ffff}\u{10000}",
    "{\"a\":[1,2.5,null,{\"b\":\"\\u00e9\"}]}",
    "zz",
];

const CHARS: &[char] = &[
    'a',
    'b',
    'Z',
    '0',
    '9',
    ' ',
    '\n',
    'é',
    'ß',
    '\u{3000}',
    '👩',
    '\u{ffff}',
    '\u{10ffff}',
    '\0',
];

const TAGS: &[&str] = &[
    "en",
    "en-GB",
    "en-AU",
    "de",
    "de-AT",
    "de-CH",
    "de-DE-u-hc-h12",
    "ru",
    "ja",
    "ar-EG",
    "zh-Hant-HK",
    "deu",
    "",
];

impl Random<'_> {
    fn next(&mut self, below: usize) -> usize {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % below as u64) as usize
    }

    fn pick<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.next(all.len())]
    }

    fn integer(&mut self, min: i128, max: i128) -> i128 {
        let small = self.next(12) as i128 - 3;
        let value = match self.next(if self.has_big { 10 } else { 7 }) {
            0..5 => small,
            5 => self.next(130) as i128 - 20,
            6 => self.next(2000) as i128,
            7 => max - self.next(3) as i128,
            8 => min + self.next(3) as i128,
            _ => (self.next(usize::MAX) as i128) >> self.next(60),
        };
        value.clamp(min, max)
    }

    /// A constant of a type that is only data.
    pub fn value(&mut self, ty: TyId, depth: u32) -> Expr {
        let program = self.program;
        let kind = match program.types.get(base(program, ty)) {
            Ty::Void => ExprKind::Const(Const::Void),
            Ty::Bool => ExprKind::Const(Const::Bool(self.next(2) == 0)),
            Ty::Char => ExprKind::Const(Const::Char(self.pick(CHARS))),
            Ty::Str => ExprKind::Const(Const::Str(self.pick(TEXTS).into())),
            Ty::Color => {
                let colors = [0, 0xff, 0xffff_ffff, 0xff88_00ff, 0x1234_5678, 0x8080_80ff];
                ExprKind::Const(Const::Color(self.pick(&colors)))
            }
            Ty::Int(ty) => {
                let (min, max) = ty.range();
                ExprKind::Const(Const::Int(self.integer(min, max)))
            }
            Ty::Dim(Dim::Bytes) => {
                let value = self.integer(i64::MIN.into(), i64::MAX.into());
                ExprKind::Const(Const::Int(value))
            }
            Ty::Float | Ty::Dim(_) => {
                let value = if self.has_big {
                    self.pick(FLOATS)
                } else {
                    self.pick(&FLOATS[..11])
                };
                ExprKind::Const(Const::Float(value))
            }
            Ty::Float32 => ExprKind::Const(Const::Float(f64::from(self.pick(FLOATS) as f32))),
            Ty::Optional(_) if depth > 3 || self.next(4) == 0 => ExprKind::None,
            Ty::Optional(inner) => ExprKind::Some(Box::new(self.value(*inner, depth + 1))),
            Ty::Tuple(types) => {
                ExprKind::Tuple(types.iter().map(|ty| self.value(*ty, depth + 1)).collect())
            }
            Ty::List(item) | Ty::Set(item) => {
                let count = if depth > 3 { 0 } else { self.next(6) };
                ExprKind::List((0..count).map(|_| self.value(*item, depth + 1)).collect())
            }
            Ty::Map(key, value) => {
                let count = if depth > 3 { 0 } else { self.next(5) };
                let entries = (0..count)
                    .map(|_| (self.value(*key, depth + 1), self.value(*value, depth + 1)));
                ExprKind::Map(entries.collect())
            }
            // Any other text than the name of a language says little about functions that depend on it.
            Ty::Struct(id, _) if program.structs[*id].name == "Locale" => {
                let tag = Const::Str(self.pick(TAGS).into());
                let ty = program.structs[*id].fields[0].ty;
                ExprKind::Struct(vec![make(ExprKind::Const(tag), ty)])
            }
            Ty::Struct(id, _) => {
                let fields = program.structs[*id].fields.iter();
                ExprKind::Struct(fields.map(|f| self.value(f.ty, depth + 1)).collect())
            }
            Ty::Enum(id, _) => {
                let cases = &program.enums[*id].cases;
                let mut case = self.next(cases.len());
                if depth > 3 {
                    // The one with the least inside, so that this ends.
                    let least = (0..cases.len()).min_by_key(|i| cases[*i].payload.len());
                    case = least.expect("a case");
                }
                let parts = cases[case].payload.iter();
                let parts = parts.map(|(_, ty)| self.value(*ty, depth + 1));
                ExprKind::Variant(case as u32, parts.collect())
            }
            other => panic!("no constants of {other:?}"),
        };
        make(kind, ty)
    }
}
