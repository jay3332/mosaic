//! What intrinsics and operators do.

use mosaic_base::Span;
use mosaic_ir::*;

use super::{Exit, Machine, Result, V};

impl Machine<'_> {
    pub(super) fn intrinsic(
        &mut self,
        name: &str,
        mut args: Vec<V>,
        at: Span,
    ) -> Result<(V, Option<V>)> {
        let index = |list: &V, i: &V| {
            usize::try_from(i.int())
                .ok()
                .filter(|i| *i < list.items().len())
        };
        let value = match name {
            "print" => {
                self.trace.push(args[0].text().to_string());
                V::Void
            }
            "list.count" => V::Int(args[0].items().len() as i64),
            "list.at" => match index(&args[0], &args[1]) {
                Some(i) => args[0].items()[i].clone(),
                None => return Err(Exit::Trap(at)),
            },
            "list.get" => match index(&args[0], &args[1]) {
                Some(i) => V::Some(Box::new(args[0].items()[i].clone())),
                None => V::None,
            },
            "list.push" => {
                let item = args.remove(1);
                if let V::List(items) = &mut args[0] {
                    items.push(item);
                }
                return Ok((V::Void, Some(args.remove(0))));
            }
            "list.remove" => {
                let Some(i) = index(&args[0], &args[1]) else {
                    return Err(Exit::Trap(at));
                };
                let mut list = args.remove(0);
                let V::List(items) = &mut list else {
                    unreachable!()
                };
                let removed = items.remove(i);
                return Ok((removed, Some(list)));
            }
            "string.count" => V::Int(args[0].text().chars().count() as i64),
            "string.slice" => {
                let chars: Vec<char> = args[0].text().chars().collect();
                let clamp = |v: &V| v.int().clamp(0, chars.len() as i64) as usize;
                let (from, to) = (clamp(&args[1]), clamp(&args[2]));
                V::Str(chars.get(from..to).unwrap_or(&[]).iter().collect())
            }
            "list.slice" => {
                let items = args[0].items();
                let clamp = |v: &V| v.int().clamp(0, items.len() as i64) as usize;
                let (from, to) = (clamp(&args[1]), clamp(&args[2]));
                V::List(items.get(from..to).unwrap_or(&[]).to_vec())
            }
            "list.concat" => {
                let (a, b) = (args[0].items(), args[1].items());
                V::List(a.iter().chain(b).cloned().collect())
            }
            "list.insert" => {
                let (item, at_index) = (args[1].clone(), args[2].int());
                let mut list = args.remove(0);
                if let V::List(items) = &mut list {
                    if !(0..=items.len() as i64).contains(&at_index) {
                        return Err(Exit::Trap(at));
                    }
                    items.insert(at_index as usize, item);
                }
                return Ok((V::Void, Some(list)));
            }
            "string.index_of" => {
                let chars: Vec<char> = args[0].text().chars().collect();
                let part: Vec<char> = args[1].text().chars().collect();
                let mut at = args[2].int().max(0) as usize..=chars.len();
                let found = at.find(|at| chars.get(*at..at + part.len()) == Some(&part));
                found.map_or(V::None, |i| V::Some(Box::new(V::Int(i as i64))))
            }
            "uint8.from" => match args[0].int() {
                i @ 0..=255 => V::Some(Box::new(V::Int(i))),
                _ => V::None,
            },
            "uint8.clamped" => V::Int(args[0].int().clamp(0, 255)),
            "wrapping_mul" => V::Int(i64::from(
                (args[0].int() as i32).wrapping_mul(args[1].int() as i32),
            )),
            "saturating_add" => {
                V::Int((args[0].int() + args[1].int()).clamp(i32::MIN.into(), i32::MAX.into()))
            }
            "float.floor" => {
                let floor = args[0].float().floor();
                if !(-2_147_483_648.0..=2_147_483_647.0).contains(&floor) {
                    return Err(Exit::Trap(at));
                }
                V::Int(floor as i64)
            }
            other => panic!("no intrinsic {other}"),
        };
        Ok((value, None))
    }

    pub(super) fn binary(&self, op: BinaryOp, ty: TyId, a: &V, b: &V, at: Span) -> Result {
        use BinaryOp::*;
        let order = match (a, b) {
            (V::Int(a), V::Int(b)) => a.partial_cmp(b),
            (V::Float(a), V::Float(b)) => a.partial_cmp(b),
            (V::Str(a), V::Str(b)) => a.partial_cmp(b),
            _ => None,
        };
        match op {
            Eq => return Ok(V::Bool(a.equals(b))),
            Ne => return Ok(V::Bool(!a.equals(b))),
            Lt => return Ok(V::Bool(order.is_some_and(|o| o.is_lt()))),
            Le => return Ok(V::Bool(order.is_some_and(|o| o.is_le()))),
            Gt => return Ok(V::Bool(order.is_some_and(|o| o.is_gt()))),
            Ge => return Ok(V::Bool(order.is_some_and(|o| o.is_ge()))),
            _ => {}
        }
        if let (V::Float(a), V::Float(b)) = (a, b) {
            return Ok(V::Float(match op {
                Add => a + b,
                Sub => a - b,
                Mul => a * b,
                Div => a / b,
                Rem => a % b,
                _ => panic!("{op:?} on floats"),
            }));
        }
        let (a, b) = (i128::from(a.int()), i128::from(b.int()));
        let (least, greatest) = self.range(ty).expect("an integer type");
        let (least, greatest) = (i128::from(least), i128::from(greatest));
        let bits = 128 - (greatest - least).leading_zeros();
        let value = match op {
            Add => a + b,
            Sub => a - b,
            Mul => a * b,
            Div if b != 0 => a / b,
            Rem if b != 0 => a % b,
            BitAnd => a & b,
            BitOr => a | b,
            BitXor => a ^ b,
            Shr if (0..bits.into()).contains(&b) => a >> b,
            Shl if (0..bits.into()).contains(&b) => {
                // Bits that leave the type are gone.
                let value = (a << b) & ((1 << bits) - 1);
                if value > greatest {
                    value - (1 << bits)
                } else {
                    value
                }
            }
            _ => return Err(Exit::Trap(at)),
        };
        if (least..=greatest).contains(&value) {
            Ok(V::Int(value as i64))
        } else {
            Err(Exit::Trap(at))
        }
    }
}
