//! Constants, also those with parts.

use mosaic_ir::{Const, Expr, ExprKind, Program, Ty, TypeTable};
use mosaic_scene::Str;

use super::{Compiler, Pinned};
use crate::cells::{can_be_none, underlying};
use crate::code::{N, Op, V};
use crate::value::Theme;
use crate::{List, Map, Set, Value};

/// The bits of a constant that fits in a number register.
pub(super) fn bits(c: &Const) -> Option<u64> {
    Some(match c {
        Const::Bool(v) => u64::from(*v),
        // The low bits are the same with and without a sign.
        Const::Int(v) => *v as u64,
        Const::Float(v) => v.to_bits(),
        Const::Char(v) => u64::from(u32::from(*v)),
        Const::Color(v) => u64::from(*v),
        Const::Str(_) | Const::Void | Const::Bytes(_) => return None,
    })
}

/// The value of an expression that is only made of constants.
pub(crate) fn value(program: &Program, e: &Expr) -> Option<Value> {
    let all = |parts: &[Expr]| {
        parts
            .iter()
            .map(|p| value(program, p))
            .collect::<Option<Vec<_>>>()
    };
    Some(match &e.kind {
        ExprKind::Const(c) => match c {
            Const::Bool(v) => Value::Bool(*v),
            Const::Int(v)
                if matches!(
                    program.types.get(underlying(program, e.ty)),
                    Ty::Int(mosaic_ir::IntTy::U64)
                ) =>
            {
                Value::UInt64(*v as u64)
            }
            Const::Int(v) => match program.types.get(e.ty) {
                Ty::Opaque(_) => Value::Theme(Theme {
                    id: mosaic_ir::ThemeId(*v as u32),
                    dark: None,
                }),
                _ => Value::Int(*v as i64),
            },
            Const::Float(v) => Value::Float(*v),
            Const::Char(v) => Value::Char(*v),
            Const::Color(v) => Value::Color(*v),
            Const::Str(v) => Value::Str(Str::new(v.as_str())),
            Const::Void => Value::Void,
            Const::Bytes(v) => Value::bytes(v.to_vec()),
        },
        ExprKind::None => Value::None,
        ExprKind::Some(inner) => {
            let v = value(program, inner)?;
            if can_be_none(program, inner.ty) {
                Value::some(v)
            } else {
                v
            }
        }
        ExprKind::Struct(parts) | ExprKind::Tuple(parts) => Value::Struct(all(parts)?.into()),
        ExprKind::Variant(case, parts) => Value::Enum(*case, all(parts)?.into()),
        ExprKind::List(items) => match program.types.get(underlying(program, e.ty)) {
            Ty::Set(_) => Value::Set(all(items)?.into_iter().collect::<Set>()),
            Ty::List(item) if *item == TypeTable::UINT8 => {
                Value::bytes(all(items)?.iter().map(|v| v.as_int() as u8).collect())
            }
            _ => Value::List(List::from(all(items)?)),
        },
        ExprKind::Map(entries) => {
            let mut map = Map::new();
            for (k, v) in entries {
                map.insert(value(program, k)?, value(program, v)?);
            }
            Value::Map(map)
        }
        _ => return None,
    })
}

/// More numbers than this are loaded where a loop uses them.
const MOST_PINNED: usize = 16;

impl Compiler<'_> {
    /// Makes room for the constants of a loop. What is in it turns out later.
    pub(super) fn pin(&mut self) {
        let first = self.top.numbers;
        for _ in 0..MOST_PINNED {
            self.new_number();
        }
        self.pinned = Some(Pinned {
            first,
            bits: Vec::new(),
            load: self.here(),
        });
        self.emit(Op::Int { d: first, k: 0 });
    }

    /// After the loop: loads what it turned out to need.
    pub(super) fn unpin(&mut self) {
        let Some(pinned) = self.pinned.take() else {
            return;
        };
        if pinned.bits.is_empty() {
            return;
        }
        let numbers = &mut self.chunk.numbers;
        self.chunk.ops[pinned.load as usize] = Op::Nums {
            d: pinned.first,
            n: pinned.bits.len() as u16,
            k: numbers.len() as u32,
        };
        numbers.extend(pinned.bits);
    }

    /// The register that has a constant while a loop runs.
    pub(super) fn pinned(&mut self, c: &Const) -> Option<N> {
        let pinned = self.pinned.as_mut()?;
        let bits = bits(c)?;
        let at = match pinned.bits.iter().position(|other| *other == bits) {
            Some(at) => at,
            None if pinned.bits.len() < MOST_PINNED => {
                pinned.bits.push(bits);
                pinned.bits.len() - 1
            }
            None => return None,
        };
        Some(pinned.first + at as N)
    }

    /// Remembers a constant value.
    pub(super) fn constant(&mut self, value: Value) -> u32 {
        self.chunk.values.push(value);
        self.chunk.values.len() as u32 - 1
    }

    pub(super) fn load(&mut self, d: V, value: Value) {
        let k = self.constant(value);
        self.emit(Op::Val { d, k });
    }

    pub(super) fn load_bits(&mut self, d: N, bits: u64) {
        if let Ok(k) = i32::try_from(bits as i64) {
            self.emit(Op::Int { d, k });
            return;
        }
        let k = self
            .chunk
            .numbers
            .iter()
            .position(|b| *b == bits)
            .unwrap_or_else(|| {
                self.chunk.numbers.push(bits);
                self.chunk.numbers.len() - 1
            });
        self.emit(Op::Num { d, k: k as u32 });
    }
}
