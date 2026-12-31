//! Values that are known completely: those of an example, and those of the interpreter.

use std::rc::Rc;

use mosaic_interp::value as interp;
use mosaic_ir::{IntTy, Program, Ty, TyId};
use mosaic_solver::{Formula, Model, Rational, Term};

use crate::answer::{Input, Shown};
use crate::exec::{Leaf, Leaves, Machine, optional_name};
use crate::value::{List, Value};

/// How deep values are looked into.
const DEEPEST: usize = 12;

/// The longest list that is made for an example.
const LONGEST: i64 = 1000;

/// How far apart numbers may be that count as equal: the model doesn't round.
const NEAR: f64 = 1e-6;

/// A value that is known completely.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum Fixed {
    Void,
    Truth(bool),
    /// Numbers of every kind, and `char` and `Color` by their bits.
    Number(Rational),
    Text(String),
    /// A case of an enum. `none` is case 0, and `some` case 1.
    Case(u32, Vec<Fixed>),
    /// A struct or tuple.
    Parts(Vec<Fixed>),
    /// A list or set.
    List(Vec<Fixed>),
    Map(Vec<(Fixed, Fixed)>),
    /// Something that can't be written down, such as a function.
    Other,
}

impl Machine<'_> {
    /// Looks at a value and its parts, so that a model says what they are.
    pub(super) fn look_into(&mut self, value: &Value, depth: usize) {
        if depth == 0 {
            return;
        }
        match self.settle(value) {
            Value::Cases(cases) => {
                for case in cases.iter() {
                    for part in &case.parts {
                        self.look_into(part, depth - 1);
                    }
                }
            }
            Value::Parts(parts) | Value::List(List::Known(parts)) => {
                for part in parts.iter() {
                    self.look_into(part, depth - 1);
                }
            }
            Value::Either(both) => {
                self.look_into(&both.then, depth - 1);
                self.look_into(&both.otherwise, depth - 1);
            }
            _ => {}
        }
    }

    /// Whether a model may say something else about a value than a run: the items of a list that was changed, or a product.
    pub(super) fn is_guess(&mut self, value: &Value) -> bool {
        let (mut formulas, mut terms) = (Vec::new(), Vec::new());
        self.has_loose_items(value, DEEPEST, &mut formulas, &mut terms)
            || self.g.cx.is_loose(&formulas, &terms)
    }

    /// Whether there is a list with items that nobody knows. Also collects the formulas and terms of the value.
    fn has_loose_items(
        &mut self,
        value: &Value,
        depth: usize,
        formulas: &mut Vec<Formula>,
        terms: &mut Vec<Term>,
    ) -> bool {
        if depth == 0 {
            return false;
        }
        let parts: Vec<Value> = match self.settle(value) {
            Value::Bool(holds) => {
                formulas.push(holds);
                return false;
            }
            Value::Num(term) => {
                terms.push(term);
                return false;
            }
            Value::List(List::Unknown(list)) => {
                terms.push(list.count.clone());
                return list.loose.is_some();
            }
            Value::Cases(cases) => {
                formulas.extend(cases.iter().map(|case| case.when.clone()));
                cases.iter().flat_map(|case| case.parts.clone()).collect()
            }
            Value::Parts(parts) | Value::List(List::Known(parts)) => parts.to_vec(),
            Value::Map(entries) => entries
                .iter()
                .flat_map(|(k, v)| [k.clone(), v.clone()])
                .collect(),
            Value::Either(both) => {
                formulas.push(both.when.clone());
                vec![both.then.clone(), both.otherwise.clone()]
            }
            _ => return false,
        };
        let mut parts = parts.iter();
        parts.any(|part| self.has_loose_items(part, depth - 1, formulas, terms))
    }

    /// What a value is in a model.
    pub(super) fn fixed(&mut self, model: &Model, value: &Value, ty: TyId) -> Fixed {
        self.fixed_to(model, value, ty, DEEPEST)
    }

    fn fixed_to(&mut self, model: &Model, value: &Value, ty: TyId, depth: usize) -> Fixed {
        if depth == 0 {
            return Fixed::Other;
        }
        let program = self.program;
        let all = |m: &mut Self, parts: &[Value], types: &[TyId]| {
            let parts = parts.iter().zip(types);
            let parts = parts.map(|(part, ty)| m.fixed_to(model, part, *ty, depth - 1));
            parts.collect::<Vec<_>>()
        };
        let value = self.settle(value);
        // The solver has nothing to say about what something asked for only now.
        let is_known = match &value {
            Value::Bool(holds) => model.knows_all_of(holds),
            Value::Num(term) => model.knows(term),
            Value::Cases(cases) => cases.iter().all(|case| model.knows_all_of(&case.when)),
            Value::List(List::Unknown(list)) => model.knows(&list.count),
            Value::Either(both) => model.knows_all_of(&both.when),
            _ => true,
        };
        if !is_known {
            return least(program, ty, depth);
        }
        match value {
            Value::Void => Fixed::Void,
            Value::Bool(holds) => Fixed::Truth(model.holds(&holds)),
            Value::Num(term) => Fixed::Number(model.eval(&term)),
            Value::Str(text) => Fixed::Text(self.texts.example(model, &text)),
            Value::Cases(cases) => match cases.iter().find(|case| model.holds(&case.when)) {
                Some(case) => {
                    let types = types_of_case(program, self.base(ty), case.tag);
                    Fixed::Case(case.tag, all(self, &case.parts, &types))
                }
                None => Fixed::Other,
            },
            Value::Parts(parts) => {
                let types = types_of_parts(program, self.base(ty));
                Fixed::Parts(all(self, &parts, &types))
            }
            Value::List(List::Known(items)) => {
                let types = vec![item_of(self.base(ty)).unwrap_or(ty); items.len()];
                Fixed::List(all(self, &items, &types))
            }
            Value::List(List::Unknown(list)) => {
                let count = model.eval(&list.count).to_i64().unwrap_or(0);
                let known: Vec<(Rational, Value)> = {
                    let items = list.items.borrow();
                    let known = items
                        .iter()
                        .filter(|(at, _)| model.knows(at))
                        .map(|(at, item)| (model.eval(at), item.clone()));
                    known.collect()
                };
                let items = (0..count.min(LONGEST)).map(|index| {
                    let at = Rational::from(index);
                    match known.iter().find(|(position, _)| *position == at) {
                        Some((_, item)) => self.fixed_to(model, item, list.item, depth - 1),
                        // The solver has nothing to say about it.
                        None => least(program, list.item, depth - 1),
                    }
                });
                Fixed::List(items.collect())
            }
            Value::Map(entries) => {
                let Ty::Map(key, item) = *self.base(ty) else {
                    return Fixed::Other;
                };
                let entries = entries.iter().map(|(k, v)| {
                    let k = self.fixed_to(model, k, key, depth - 1);
                    (k, self.fixed_to(model, v, item, depth - 1))
                });
                Fixed::Map(entries.collect())
            }
            Value::Either(both) => {
                let value = if model.holds(&both.when) {
                    &both.then
                } else {
                    &both.otherwise
                };
                self.fixed_to(model, value, ty, depth - 1)
            }
            _ => Fixed::Other,
        }
    }
}

fn types_of_case(program: &Program, ty: &Ty, tag: u32) -> Vec<TyId> {
    match ty {
        Ty::Optional(item) if tag == 1 => vec![*item],
        Ty::Enum(id, _) => {
            let case = &program.enums[*id].cases[tag as usize];
            case.payload.iter().map(|(_, ty)| *ty).collect()
        }
        _ => Vec::new(),
    }
}

fn types_of_parts(program: &Program, ty: &Ty) -> Vec<TyId> {
    match ty {
        Ty::Struct(id, _) => program.structs[*id].fields.iter().map(|f| f.ty).collect(),
        Ty::Tuple(items) => items.to_vec(),
        _ => Vec::new(),
    }
}

fn item_of(ty: &Ty) -> Option<TyId> {
    match ty {
        Ty::List(item) | Ty::Set(item) => Some(*item),
        _ => None,
    }
}

/// A type without its conditions.
pub(super) fn base_of(program: &Program, mut ty: TyId) -> &Ty {
    loop {
        match program.types.get(ty) {
            Ty::Refined(id) => ty = program.refined[*id].base,
            base => return base,
        }
    }
}

/// The smallest value of a type.
pub(super) fn least(program: &Program, ty: TyId, depth: usize) -> Fixed {
    if depth == 0 {
        return Fixed::Other;
    }
    let all = |types: Vec<TyId>| {
        types
            .iter()
            .map(|ty| least(program, *ty, depth - 1))
            .collect()
    };
    let base = base_of(program, ty);
    match base {
        Ty::Void | Ty::Never => Fixed::Void,
        Ty::Bool => Fixed::Truth(false),
        Ty::Int(_) | Ty::Float | Ty::Float32 | Ty::Dim(_) | Ty::Char | Ty::Color => {
            Fixed::Number(Rational::ZERO)
        }
        Ty::Str => Fixed::Text(String::new()),
        Ty::Optional(_) => Fixed::Case(0, Vec::new()),
        Ty::Enum(..) => Fixed::Case(0, all(types_of_case(program, base, 0))),
        Ty::Struct(..) | Ty::Tuple(_) => Fixed::Parts(all(types_of_parts(program, base))),
        Ty::List(_) | Ty::Set(_) => Fixed::List(Vec::new()),
        Ty::Map(..) => Fixed::Map(Vec::new()),
        _ => Fixed::Other,
    }
}

impl Fixed {
    /// The same value for the interpreter. `None` if it can't be made.
    pub fn to_interp(&self, program: &Program, ty: TyId) -> Option<interp::Value> {
        use interp::Value as V;
        let base = base_of(program, ty);
        let all = |parts: &[Self], types: Vec<TyId>| -> Option<Vec<V>> {
            let parts = parts.iter().zip(types);
            parts
                .map(|(part, ty)| part.to_interp(program, ty))
                .collect()
        };
        Some(match (self, base) {
            (Self::Void, _) => V::Void,
            (Self::Truth(value), _) => V::Bool(*value),
            (Self::Number(value), Ty::Int(IntTy::U64)) => {
                V::UInt64(value.to_string().parse().ok()?)
            }
            (Self::Number(value), Ty::Int(_)) => V::Int(value.to_i64()?),
            (Self::Number(value), Ty::Char) => V::Char(char::from_u32(value.to_i64()? as u32)?),
            (Self::Number(value), Ty::Color) => V::Color(value.to_i64()? as u32),
            (Self::Number(value), _) => V::Float(value.to_f64()),
            (Self::Text(text), _) => V::str(text),
            (Self::Case(0, _), Ty::Optional(_)) => V::None,
            (Self::Case(_, parts), Ty::Optional(item)) => {
                V::some(parts.first()?.to_interp(program, *item)?)
            }
            (Self::Case(tag, parts), _) => {
                let parts = all(parts, types_of_case(program, base, *tag))?;
                V::Enum(*tag, parts.into())
            }
            (Self::Parts(parts), _) => V::Struct(all(parts, types_of_parts(program, base))?.into()),
            (Self::List(items), Ty::Set(item)) => {
                let items = all(items, vec![*item; items.len()])?;
                V::Set(items.into_iter().collect())
            }
            (Self::List(items), Ty::List(item)) => {
                if let Ty::Int(IntTy::U8) = base_of(program, *item) {
                    let bytes = items.iter().map(|item| match item {
                        Self::Number(value) => value.to_i64().map(|byte| byte as u8),
                        _ => None,
                    });
                    return Some(V::bytes(bytes.collect::<Option<_>>()?));
                }
                V::list(all(items, vec![*item; items.len()])?)
            }
            (Self::Map(entries), Ty::Map(key, item)) => {
                let entries = entries.iter().map(|(k, v)| {
                    Some((k.to_interp(program, *key)?, v.to_interp(program, *item)?))
                });
                V::Map(entries.collect::<Option<Vec<_>>>()?.into_iter().collect())
            }
            // One that hasn't come yet. It can still have any size later, which is what the model says, and nobody is told about it before.
            (Self::Other, Ty::Opaque(id)) if program.opaques[*id].name.as_str() == "image" => {
                let url = "https://example.com/picture.png".into();
                V::Image(Rc::new(interp::Image::Url(url)))
            }
            _ => return None,
        })
    }

    /// What a value of the interpreter is.
    pub fn from_interp(program: &Program, ty: TyId, value: &interp::Value) -> Self {
        use interp::Value as V;
        let base = base_of(program, ty);
        let all = |parts: &[V], types: Vec<TyId>| -> Vec<Self> {
            let parts = parts.iter().zip(types);
            parts
                .map(|(part, ty)| Self::from_interp(program, ty, part))
                .collect()
        };
        if let Ty::Optional(item) = base {
            return match value.clone().into_option() {
                None => Self::Case(0, Vec::new()),
                Some(value) => Self::Case(1, vec![Self::from_interp(program, *item, &value)]),
            };
        }
        match value {
            V::Void => Self::Void,
            V::Bool(value) => Self::Truth(*value),
            V::Int(value) => Self::Number((*value).into()),
            V::UInt64(value) => match value.to_string().parse() {
                Ok(value) => Self::Number(value),
                Err(_) => Self::Other,
            },
            V::Float(value) => Rational::from_f64(*value).map_or(Self::Other, Self::Number),
            V::Char(value) => Self::Number(i64::from(*value as u32).into()),
            V::Color(value) => Self::Number(i64::from(*value).into()),
            V::Str(text) => Self::Text(text.to_string()),
            V::Enum(tag, parts) => Self::Case(*tag, all(parts, types_of_case(program, base, *tag))),
            V::Struct(parts) => Self::Parts(all(parts, types_of_parts(program, base))),
            V::List(items) => {
                let item = item_of(base).unwrap_or(ty);
                Self::List(
                    items
                        .iter()
                        .map(|v| Self::from_interp(program, item, &v))
                        .collect(),
                )
            }
            V::Set(items) => {
                let item = item_of(base).unwrap_or(ty);
                Self::List(
                    items
                        .iter()
                        .map(|v| Self::from_interp(program, item, v))
                        .collect(),
                )
            }
            V::Map(entries) => {
                let Ty::Map(key, item) = base else {
                    return Self::Other;
                };
                let entries = entries.iter().map(|(k, v)| {
                    let k = Self::from_interp(program, *key, k);
                    (k, Self::from_interp(program, *item, v))
                });
                Self::Map(entries.collect())
            }
            _ => Self::Other,
        }
    }

    /// Whether this is what a value was expected to be. The model doesn't round, and what can't be written down isn't compared.
    pub fn is_near(&self, other: &Self) -> bool {
        let all = |a: &[Self], b: &[Self]| {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.is_near(b))
        };
        match (self, other) {
            (Self::Other, _) | (_, Self::Other) => true,
            (Self::Number(a), Self::Number(b)) => {
                let (a, b) = (a.to_f64(), b.to_f64());
                (a - b).abs() <= NEAR * a.abs().max(b.abs()).max(1.0)
            }
            (Self::Case(a, x), Self::Case(b, y)) => a == b && all(x, y),
            (Self::Parts(a), Self::Parts(b)) | (Self::List(a), Self::List(b)) => all(a, b),
            (Self::Map(a), Self::Map(b)) => {
                a.len() == b.len()
                    && (a.iter().zip(b)).all(|(a, b)| a.0.is_near(&b.0) && a.1.is_near(&b.1))
            }
            _ => self == other,
        }
    }

    /// Whether nothing is left out.
    pub fn is_whole(&self) -> bool {
        match self {
            Self::Other => false,
            Self::Case(_, parts) | Self::Parts(parts) | Self::List(parts) => {
                parts.iter().all(Self::is_whole)
            }
            Self::Map(entries) => entries.iter().all(|(k, v)| k.is_whole() && v.is_whole()),
            _ => true,
        }
    }

    /// For answers.
    pub fn shown(&self, program: &Program, ty: TyId) -> Shown {
        let base = base_of(program, ty);
        let all = |parts: &[Self], types: Vec<TyId>| -> Vec<Shown> {
            let parts = parts.iter().zip(types);
            parts.map(|(part, ty)| part.shown(program, ty)).collect()
        };
        match (self, base) {
            (Self::Void | Self::Other, _) => Shown::Nothing,
            (Self::Truth(value), _) => Shown::Truth(*value),
            (Self::Number(value), Ty::Color) => {
                Shown::Color(value.to_i64().unwrap_or_default() as u32)
            }
            (Self::Number(value), Ty::Char) => {
                let c = value.to_i64().and_then(|c| char::from_u32(c as u32));
                Shown::Text(c.map(String::from).unwrap_or_default())
            }
            (Self::Number(value), Ty::Dim(dim)) => Shown::Number(value.to_f64(), Some(*dim)),
            (Self::Number(value), _) => Shown::Number(value.to_f64(), None),
            (Self::Text(text), _) => Shown::Text(text.clone()),
            (Self::Case(0, _), Ty::Optional(_)) => Shown::Case("none".into(), Vec::new()),
            (Self::Case(_, parts), Ty::Optional(item)) => parts
                .first()
                .map_or(Shown::Nothing, |part| part.shown(program, *item)),
            (Self::Case(tag, parts), Ty::Enum(id, _)) => {
                let name = program.enums[*id].cases[*tag as usize].name.to_string();
                Shown::Case(name, all(parts, types_of_case(program, base, *tag)))
            }
            (Self::Case(..), _) => Shown::Nothing,
            (Self::Parts(parts), Ty::Struct(id, _)) => {
                let decl = &program.structs[*id];
                let fields = decl.fields.iter().zip(parts);
                let fields = fields.map(|(field, part)| Input {
                    path: field.name.to_string(),
                    value: part.shown(program, field.ty),
                });
                Shown::Struct(decl.name.to_string(), fields.collect())
            }
            (Self::Parts(parts), _) => Shown::Parts(all(parts, types_of_parts(program, base))),
            (Self::List(items), _) => {
                let item = item_of(base).unwrap_or(ty);
                Shown::List(all(items, vec![item; items.len()]))
            }
            (Self::Map(entries), Ty::Map(key, item)) => {
                let entries = entries.iter().map(|(k, v)| {
                    Shown::Parts(vec![k.shown(program, *key), v.shown(program, *item)])
                });
                Shown::List(entries.collect())
            }
            (Self::Map(_), _) => Shown::Nothing,
        }
    }

    /// The parts that have no parts themselves, by path, as an [`Example`](crate::replay::Example) names them.
    pub fn leaves(&self, program: &Program, ty: TyId, path: &str, out: &mut Leaves) {
        let base = base_of(program, ty);
        let mut add = |path: String, leaf: Leaf| drop(out.insert(path, leaf));
        match (self, base) {
            (Self::Truth(value), _) => add(path.into(), Leaf::Truth(*value)),
            (Self::Number(value), _) => add(path.into(), Leaf::Number(value.clone())),
            (Self::Text(text), _) => add(path.into(), Leaf::Text(text.clone())),
            (Self::Case(tag, parts), Ty::Optional(item)) => {
                add(optional_name(path), Leaf::Case(*tag));
                if let Some(part) = parts.first() {
                    part.leaves(program, *item, path, out);
                }
            }
            (Self::Case(tag, parts), Ty::Enum(id, _)) => {
                add(path.into(), Leaf::Case(*tag));
                let case = &program.enums[*id].cases[*tag as usize];
                for (index, (part, (name, ty))) in parts.iter().zip(&case.payload).enumerate() {
                    let name = name.map_or_else(|| index.to_string(), |name| name.to_string());
                    part.leaves(program, *ty, &format!("{path}.{}.{name}", case.name), out);
                }
            }
            (Self::Parts(parts), Ty::Struct(id, _)) => {
                for (part, field) in parts.iter().zip(&program.structs[*id].fields) {
                    part.leaves(program, field.ty, &format!("{path}.{}", field.name), out);
                }
            }
            (Self::Parts(parts), Ty::Tuple(types)) => {
                for (index, (part, ty)) in parts.iter().zip(types).enumerate() {
                    part.leaves(program, *ty, &format!("{path}.{index}"), out);
                }
            }
            (Self::List(items), _) => {
                add(path.into(), Leaf::Count(items.len() as i64));
                let item = item_of(base).unwrap_or(ty);
                for (index, part) in items.iter().enumerate() {
                    part.leaves(program, item, &format!("{path}[{index}]"), out);
                }
            }
            _ => {}
        }
    }
}
