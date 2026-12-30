//! Functions of the library that the core has, or that are a few instructions.

use mosaic_c::types::layout::Repr;
use mosaic_ir::{
    Const, Conversion, Dim, Expr, ExprKind, IntTy, Place as Path, Ty as IrTy, TyId, background,
    intrinsics,
};

use super::Res;
use super::assign::End;
use super::fun::{At, Dest, Fun, Own, Val};
use crate::core::Core;
use crate::form::{Arg, Binary, Callee, Compare, Convert, Num, Op, Place, Unary};
use crate::layout::Parts;

/// What a function of the core gives.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Gives {
    /// A number, or an address with an owner. Nothing for `void`.
    Value,
    /// The same, and it has to know where it is called, because it can stop the program.
    OrStops,
    /// A value that it writes to the address in its first parameter.
    Large,
}

/// Functions of the core that get the arguments as they are, borrowed. Sorted by name.
const SAME: &[(&str, Core, Gives)] = &[
    ("char.from_code", Core::mosc_char_from_code, Gives::Large),
    ("char.is_letter", Core::mos_char_is_letter, Gives::Value),
    ("char.is_space", Core::mos_char_is_space, Gives::Value),
    ("cli.fact", Core::mos_cli_fact, Gives::Value),
    ("cli.given", Core::mos_cli_given, Gives::Value),
    ("cli.put", Core::mos_cli_put, Gives::Value),
    ("color.chroma", Core::mos_color_chroma, Gives::Value),
    ("color.contrast", Core::mos_color_contrast, Gives::Value),
    ("color.covered", Core::mos_color_covered, Gives::Value),
    (
        "color.from_channels",
        Core::mosc_color_from_channels,
        Gives::Value,
    ),
    ("color.hex", Core::mos_color_hex, Gives::Value),
    ("color.hue", Core::mos_color_hue, Gives::Value),
    ("color.lightness", Core::mos_color_lightness, Gives::Value),
    ("color.mix", Core::mos_color_mix, Gives::Value),
    ("color.parse", Core::mosc_color_parse, Gives::Large),
    ("date_iso", Core::mos_date_iso, Gives::Value),
    ("date_parse", Core::mosc_date_parse, Gives::Large),
    ("decimal", Core::mos_decimal, Gives::Value),
    ("float.ceil", Core::mosc_ceil, Gives::OrStops),
    ("float.fixed", Core::mos_str_fixed, Gives::OrStops),
    ("float.floor", Core::mosc_floor_i32, Gives::OrStops),
    ("float.from_bits", Core::mosc_f64_of_bits, Gives::Value),
    ("float.multiply_add", Core::mosc_fma, Gives::Value),
    ("float.parse", Core::mosc_f64_parse, Gives::Large),
    ("float.round", Core::mosc_round, Gives::OrStops),
    ("float.to_bits", Core::mosc_f64_bits, Gives::Value),
    ("float.truncate", Core::mosc_truncate, Gives::OrStops),
    ("float32.from_bits", Core::mosc_f32_of_bits, Gives::Value),
    ("float32.multiply_add", Core::mosc_fmaf, Gives::Value),
    ("float32.to_bits", Core::mosc_f32_bits, Gives::Value),
    ("instant_iso", Core::mos_instant_iso, Gives::Value),
    ("instant_parse", Core::mosc_instant_parse, Gives::Large),
    ("int.from", Core::mosc_i32_from, Gives::Large),
    ("int.parse", Core::mosc_i32_parse, Gives::Large),
    ("int64.from", Core::mosc_i64_from, Gives::Large),
    ("int64.parse", Core::mosc_i64_parse, Gives::Large),
    ("list.join", Core::mos_strs_join, Gives::Value),
    ("money_digits", Core::mos_money_digits, Gives::Value),
    ("oklch", Core::mos_oklch, Gives::Value),
    ("print", Core::mos_print, Gives::Value),
    ("string.cells", Core::mos_str_cells, Gives::Value),
    ("string.chars", Core::mos_str_chars, Gives::Value),
    ("string.from_bytes", Core::mos_str_from_bytes, Gives::Value),
    ("string.from_chars", Core::mos_str_from_chars, Gives::Value),
    ("string.graphemes", Core::mos_str_graphemes, Gives::Value),
    ("string.index_of", Core::mosc_str_index_of, Gives::Large),
    ("string.lower", Core::mos_str_lower, Gives::Value),
    ("string.replace", Core::mos_str_replace, Gives::Value),
    ("string.slice", Core::mos_str_slice, Gives::Value),
    ("string.split", Core::mos_str_split, Gives::Value),
    ("string.to_bytes", Core::mos_str_to_bytes, Gives::Value),
    ("string.trim", Core::mos_str_trim, Gives::Value),
    ("string.upper", Core::mos_str_upper, Gives::Value),
    ("time_iso", Core::mos_time_iso, Gives::Value),
    ("time_parse", Core::mosc_time_parse, Gives::Large),
];

/// Those that get the tables with languages as a last argument.
const LANGUAGES: [(&str, Core); 23] = [
    ("ago_text", Core::mos_ago_text),
    ("compact_text", Core::mos_compact_text),
    ("date_text", Core::mos_date_text),
    ("dates_text", Core::mos_dates_text),
    ("days_ago_text", Core::mos_days_ago_text),
    ("duration_text", Core::mos_duration_text),
    ("list_text", Core::mos_list_text),
    ("locale_first_weekday", Core::mos_locale_first_weekday),
    ("locale_has_24_hours", Core::mos_locale_has_24_hours),
    ("locale_is_weekend", Core::mos_locale_is_weekend),
    ("locale_name", Core::mos_locale_name),
    ("locale_right_to_left", Core::mos_locale_right_to_left),
    ("locale_tag", Core::mos_locale_tag),
    ("moment_text", Core::mos_moment_text),
    ("money_text", Core::mos_money_text),
    ("month_text", Core::mos_month_text),
    ("number_text", Core::mos_number_text),
    ("percent_text", Core::mos_percent_text),
    ("read_number", Core::mos_read_number),
    ("time_text", Core::mos_time_text),
    ("times_text", Core::mos_times_text),
    ("unit_text", Core::mos_unit_text),
    ("weekday_text", Core::mos_weekday_text),
];

/// The kinds of a `mos_part` in the core.
#[derive(Clone, Copy)]
enum Kind {
    Str,
    Int,
    Uint,
    Float,
    Ratio,
    Char,
    Bool,
    Px,
    Fr,
    Deg,
    Ms,
    Bytes,
    Float32,
}

/// Whether the first argument of a function is taken over.
fn takes_first(name: &str) -> bool {
    matches!(name, "list.slice" | "list.concat")
}

/// Whether an argument of a function that changes something is taken over.
fn takes(name: &str, param: usize) -> bool {
    matches!((name, param), ("list.push" | "list.insert", 0))
}

impl<'p> Fun<'_, 'p> {
    /// A call of a function of the library.
    pub fn intrinsic(&mut self, name: &str, args: &'p [Expr], e: &'p Expr) -> Res<Val> {
        let name = &*intrinsics::normalized(name);
        if name == "panic" {
            return self.panic(&args[0]);
        }
        let known = SAME.binary_search_by_key(&name, |entry| entry.0);
        let wants: Vec<_> = (args.iter().enumerate())
            .map(|(i, a)| (a, i == 0 && takes_first(name)))
            .collect();
        let vals = self.operands(&wants)?;
        if self.is_dead {
            return Ok(Val::num(Arg::Int(0)));
        }
        if let Ok(i) = known {
            let (_, core, gives) = SAME[i];
            let mut passed: Vec<_> = vals.into_iter().map(|v| self.lent_arg(v)).collect();
            if gives == Gives::OrStops {
                passed.push(Arg::Here);
            }
            return Ok(self.called(Callee::Core(core), passed, e.ty));
        }
        if let Ok(i) = LANGUAGES.binary_search_by_key(&name, |entry| entry.0) {
            let (name, core) = LANGUAGES[i];
            let mut passed: Vec<_> = vals.into_iter().map(|v| self.lent_arg(v)).collect();
            passed.push(Self::data(self.low.languages(name)));
            return Ok(self.called(Callee::Core(core), passed, e.ty));
        }
        let num = |i: usize| Self::number(vals[i]);
        Ok(Val::num(match name {
            "char.code" => num(0),
            "color.red" => self.channel(num(0), 24),
            "color.green" => self.channel(num(0), 16),
            "color.blue" => self.channel(num(0), 8),
            "color.alpha" => self.channel(num(0), 0),
            "float.floored" => self.get(Num::F64, Op::Unary(Unary::Floor, Num::F64, num(0))),
            "float.sqrt" => self.get(Num::F64, Op::Unary(Unary::Sqrt, Num::F64, num(0))),
            "float.to_float32" => self.convert(Convert::Float, Num::F64, Num::F32, num(0)),
            "int64.to_float" => self.float_of(num(0), IntTy::I64, Num::F64),
            "wrapping_add" | "wrapping_sub" | "wrapping_mul" | "saturating_add"
            | "saturating_sub" => {
                let Repr::Int(int) = *self.low.types.repr(e.ty) else {
                    return self.missing("this type of whole numbers");
                };
                let how = match &name[name.len() - 3..] {
                    "add" => Binary::Add,
                    "sub" => Binary::Sub,
                    _ => Binary::Mul,
                };
                if name.starts_with("wrapping") {
                    self.binary(how, Num::of(int), num(0), num(1))
                } else {
                    self.saturating(how, int, num(0), num(1))
                }
            }
            "uint8.clamped" => {
                let fits = self.between(Num::I32, num(0), 0, 255);
                self.convert(Convert::Cut, Num::I32, Num::I8, fits)
            }
            "list.count" | "map.count" | "set.count" => self.load(Num::I32, Place::new(num(0), 4)),
            "string.count" => self.load(Num::I32, Place::new(num(0), 8)),
            "int64.to_int" => return self.narrow(num(0), IntTy::I64, IntTy::I32, e.ty),
            "int8.from" => return self.narrow(num(0), IntTy::I64, IntTy::I8, e.ty),
            "int16.from" => return self.narrow(num(0), IntTy::I64, IntTy::I16, e.ty),
            "uint8.from" => return self.narrow(num(0), IntTy::I64, IntTy::U8, e.ty),
            "uint16.from" => return self.narrow(num(0), IntTy::I64, IntTy::U16, e.ty),
            "uint32.from" => return self.narrow(num(0), IntTy::I64, IntTy::U32, e.ty),
            "uint64.from" => return self.narrow(num(0), IntTy::I64, IntTy::U64, e.ty),
            "uint64.to_int64" => return self.narrow(num(0), IntTy::U64, IntTy::I64, e.ty),
            "list.at" => return self.list_at(&vals, args[0].ty),
            "list.get" => return self.list_get(&vals, args[0].ty, e.ty),
            "map.get" => return self.map_get(&vals, args, e.ty),
            "list.filled" => {
                let value = self.pointer(vals[1], args[1].ty);
                let kind = Self::data(self.low.kind(args[1].ty));
                let passed = vec![value, num(0), kind];
                return Ok(self.called(Callee::Core(Core::mos_list_repeat), passed, e.ty));
            }
            "list.slice" | "list.concat" => {
                let Repr::List(of) = *self.low.types.repr(args[0].ty) else {
                    return self.missing("this list");
                };
                let kind = Self::data(self.low.kind(of));
                let mut passed = vec![self.take(vals[0], args[0].ty)];
                passed.extend((1..args.len()).map(num));
                passed.push(kind);
                let core = if name == "list.slice" {
                    Core::mos_list_slice
                } else {
                    Core::mos_list_concat
                };
                return Ok(self.called(Callee::Core(core), passed, e.ty));
            }
            "map.keys" | "map.values" | "set.to_list" => {
                let kind = Self::data(self.low.map_kind(args[0].ty));
                let has_values = Arg::Int(i64::from(name == "map.values"));
                let passed = vec![num(0), has_values, kind];
                return Ok(self.called(Callee::Core(Core::mosc_map_list), passed, e.ty));
            }
            "set.contains" => {
                let key = self.pointer(vals[1], args[1].ty);
                let kind = Self::data(self.low.map_kind(args[0].ty));
                let found = self.ask(Core::mosc_map_get, vec![num(0), key, kind]);
                self.is_there(found)
            }
            // Working it out again gives the same, and is only slower.
            background::ONCE => return Ok(vals[0]),
            "set.from" => return self.set_from(num(0), args[0].ty, e.ty),
            "encode" | "json.encode" => {
                return self.encode(vals[0], args[0].ty, [num(1), num(2)], e.ty);
            }
            "decode" | "json.decode" => return self.decode(vals[0], num(1), e.ty),
            _ => return self.missing(format!("the function `{name}` of the library")),
        }))
    }

    /// One of the four numbers of a color.
    fn channel(&mut self, color: Arg, by: i64) -> Arg {
        let color = self.binary(Binary::ShiftRightUnsigned, Num::I32, color, Arg::Int(by));
        self.binary(Binary::And, Num::I32, color, Arg::Int(255))
    }

    /// The nearest number that isn't less than `least` or greater than `greatest`.
    fn between(&mut self, num: Num, x: Arg, least: i64, greatest: i64) -> Arg {
        let (least, greatest) = (Arg::Int(least), Arg::Int(greatest));
        let is_less = self.compare(Compare::Less, num, x, least);
        let x = self.get(num, Op::Choose(is_less, least, x));
        let is_more = self.compare(Compare::Less, num, greatest, x);
        self.get(num, Op::Choose(is_more, greatest, x))
    }

    /// `a + b` or `a - b`, or the nearest number that the type has.
    fn saturating(&mut self, how: Binary, int: IntTy, a: Arg, b: Arg) -> Arg {
        if int.bits() == 64 {
            let core = match (how, int.signed()) {
                (Binary::Add, true) => Core::mosc_saturating_add_i64,
                (Binary::Add, false) => Core::mosc_saturating_add_u64,
                (_, true) => Core::mosc_saturating_sub_i64,
                (_, false) => Core::mosc_saturating_sub_u64,
            };
            return self.ask(core, vec![a, b]);
        }
        let [a, b] = [a, b].map(|x| self.resize(x, int, IntTy::I64));
        let x = self.binary(how, Num::I64, a, b);
        let (least, greatest) = int.range();
        let x = self.between(Num::I64, x, least as i64, greatest as i64);
        self.convert(Convert::Cut, Num::I64, Num::of(int), x)
    }

    /// An integer as an optional of a smaller type.
    fn narrow(&mut self, x: Arg, from: IntTy, to: IntTy, ty: TyId) -> Res<Val> {
        let small = self.resize(x, from, to);
        // It fits if nothing got lost on the way. Between types of 64 bits, the sign must be the same.
        let fits = if to.bits() == 64 {
            self.compare(Compare::AtMost, Num::I64, Arg::Int(0), x)
        } else {
            let back = self.resize(small, to, from);
            self.compare(Compare::Equal, Num::I64, back, x)
        };
        let Parts::If(part, has) = self.low.types.parts(ty) else {
            return self.missing("this optional");
        };
        let piece = self.piece(ty);
        let place = Place::new(Arg::Var(piece), 0);
        self.store(Num::of(to), place.plus(part.at), small);
        self.store(Num::I8, place.plus(has), fits);
        Ok(self.fresh(piece))
    }

    /// `xs[i]`
    fn list_at(&mut self, vals: &[Val], ty: TyId) -> Res<Val> {
        let Repr::List(of) = *self.low.types.repr(ty) else {
            return self.missing("this list");
        };
        let (block, index) = (Self::number(vals[0]), Self::number(vals[1]));
        let count = self.load(Num::I32, Place::new(block, 4));
        let is_in = self.compare(Compare::LessUnsigned, Num::I32, index, count);
        let is_out = self.not(is_in);
        self.stop(
            Some(is_out),
            Core::mos_stop_index,
            vec![index, count, Arg::Here],
        );
        let item = self.item(block, index, of);
        Ok(Val {
            root: vals[0].root,
            ..self.read(item, of, Own::Lent)
        })
    }

    fn item(&mut self, block: Arg, index: Arg, of: TyId) -> Place {
        let place = Place {
            base: block,
            at: 16,
            index: Some((index, self.low.types.size(of).0)),
        };
        Place::new(self.address(place), 0)
    }

    /// `xs.get(i)`
    fn list_get(&mut self, vals: &[Val], list: TyId, ty: TyId) -> Res<Val> {
        let Repr::List(of) = *self.low.types.repr(list) else {
            return self.missing("this list");
        };
        let (block, index) = (Self::number(vals[0]), Self::number(vals[1]));
        let count = self.load(Num::I32, Place::new(block, 4));
        let is_in = self.compare(Compare::LessUnsigned, Num::I32, index, count);
        self.optional(is_in, ty, |f| {
            let item = f.item(block, index, of);
            let item = f.read(item, of, Own::Lent);
            f.some(item, of, ty)
        })
    }

    /// `m[key]`
    fn map_get(&mut self, vals: &[Val], args: &[Expr], ty: TyId) -> Res<Val> {
        let Repr::Map(_, of) = *self.low.types.repr(args[0].ty) else {
            return self.missing("this map");
        };
        let key = self.pointer(vals[1], args[1].ty);
        let kind = Self::data(self.low.map_kind(args[0].ty));
        let map = Self::number(vals[0]);
        let found = self.ask(Core::mosc_map_get, vec![map, key, kind]);
        let is_there = self.is_there(found);
        self.optional(is_there, ty, |f| {
            let value = f.read(Place::new(found, 0), of, Own::Lent);
            f.some(value, of, ty)
        })
    }

    /// The optional that `go` gives if `test` holds, or else `none`.
    fn optional(
        &mut self,
        test: Arg,
        ty: TyId,
        go: impl FnOnce(&mut Self) -> Res<Val>,
    ) -> Res<Val> {
        let result = self.new_var(ty);
        self.if_else(
            test,
            |f| {
                f.scoped(|f| {
                    let some = go(f)?;
                    f.deliver(some, ty, Dest::Var(result));
                    Ok(())
                })
            },
            |f| {
                f.scoped(|f| {
                    let none = f.none_of(ty);
                    f.deliver(none, ty, Dest::Var(result));
                    Ok(())
                })
            },
        )?;
        Ok(self.fresh(result))
    }

    /// `Set.from(xs)`
    fn set_from(&mut self, list: Arg, ty: TyId, set: TyId) -> Res<Val> {
        let Repr::List(of) = *self.low.types.repr(ty) else {
            return self.missing("this list");
        };
        let count = self.load(Num::I32, Place::new(list, 4));
        let slot = self.new_table(count, set);
        self.count_to(count, |f, i| {
            let item = f.item(list, i, of);
            let item = f.read(item, of, Own::Lent);
            f.scoped(|f| {
                f.insert(slot, item, of, set);
                Ok(())
            })
        })?;
        let set = self.owned(set, Op::Load(Num::Ptr, Place::new(slot, 0)));
        Ok(self.fresh(set))
    }

    /// A call of a function of the library that changes something in its place.
    pub fn intrinsic_mut(
        &mut self,
        name: &str,
        place: &'p Path,
        args: &'p [Expr],
        e: &'p Expr,
    ) -> Res<Val> {
        let name = &*intrinsics::normalized(name);
        let wants: Vec<_> = (args.iter().enumerate())
            .map(|(i, a)| (a, takes(name, i)))
            .collect();
        let (target, vals) = self.target(place, &wants)?;
        if self.is_dead {
            return Ok(Val::num(Arg::Int(0)));
        }
        let vals = self.all_apart(vals, args, target.root);
        if let ("list.push" | "list.remove", &Repr::List(of)) =
            (name, self.low.types.repr(place.ty))
        {
            let (xs, ty) = self.end_of(&target)?;
            return match name {
                "list.push" => self.push_item(xs, vals[0], ty, of),
                _ => self.remove_item(xs, Self::number(vals[0]), ty, of),
            };
        }
        self.changing(&target, |f, slot, ty| match (name, f.low.types.repr(ty)) {
            ("list.insert", &Repr::List(of)) => {
                let kind = Self::data(f.low.kind(of));
                let index = Self::number(vals[1]);
                let gap = f.ask(Core::mos_list_open, vec![slot, index, kind, Arg::Here]);
                f.put(Place::new(gap, 0), vals[0], of);
                Ok(Val::num(Arg::Int(0)))
            }
            ("set.insert", &Repr::Set(of)) => {
                let found = f.insert(slot, vals[0], of, ty);
                Ok(Val::num(f.not(found)))
            }
            ("set.remove", &Repr::Set(of)) => {
                let key = f.pointer(vals[0], of);
                let kind = Self::data(f.low.map_kind(ty));
                let found = f.ask(Core::mosc_map_remove, vec![slot, key, Arg::Int(0), kind]);
                Ok(Val::num(found))
            }
            ("map.remove", &Repr::Map(k, v)) => {
                let key = f.pointer(vals[0], k);
                let kind = Self::data(f.low.map_kind(ty));
                let value = f.new_room(v);
                let args = vec![slot, key, Arg::Var(value), kind];
                let found = f.ask(Core::mosc_map_remove, args);
                f.optional(found, e.ty, |f| {
                    let value = f.moved_out(Place::new(Arg::Var(value), 0), v);
                    f.some(value, v, e.ty)
                })
            }
            _ => f.missing(format!("the function `{name}` of the library")),
        })
    }

    /// Room on the stack for a value whose owners the variable doesn't have.
    pub fn new_room(&mut self, ty: TyId) -> crate::form::VarId {
        let layout = self.low.types.of(ty);
        self.piece_of(layout, 1, false, ty)
    }

    /// The value in memory that nobody ends, in a variable that does.
    pub fn moved_out(&mut self, place: Place, ty: TyId) -> Val {
        let var = match self.low.types.num(ty) {
            Some(num) if self.low.types.counted(ty) => self.owned(ty, Op::Load(num, place)),
            Some(num) => return Val::num(self.load(num, place)),
            None => {
                let piece = self.piece(ty);
                let of = self.low.types.of(ty);
                let to = Place::new(Arg::Var(piece), 0);
                self.push(crate::form::StmtKind::Copy {
                    to,
                    from: place,
                    of,
                });
                self.full(piece);
                piece
            }
        };
        self.fresh(var)
    }

    /// `xs.push(x)`
    fn push_item(&mut self, xs: End, item: Val, ty: TyId, of: TyId) -> Res<Val> {
        let block = self.block_at(xs);
        let owners = self.load(Num::I32, Place::new(block, 0));
        let count = self.load(Num::I32, Place::new(block, 4));
        let room = self.load(Num::I32, Place::new(block, 8));
        let is_shared = self.compare(Compare::NotEqual, Num::I32, owners, Arg::Int(1));
        let is_full = self.compare(Compare::Equal, Num::I32, count, room);
        let is_moving = self.binary(Binary::Or, Num::I8, is_shared, is_full);
        self.when(is_moving, |f| {
            f.own_list(xs, ty, of, 1);
            Ok(())
        })?;
        let block = self.block_at(xs);
        let item_at = self.item(block, count, of);
        self.put(item_at, item, of);
        let more = self.binary(Binary::Add, Num::I32, count, Arg::Int(1));
        self.store(Num::I32, Place::new(block, 4), more);
        Ok(Val::num(Arg::Int(0)))
    }

    /// `xs.remove(i)`
    fn remove_item(&mut self, xs: End, index: Arg, ty: TyId, of: TyId) -> Res<Val> {
        let block = self.block_at(xs);
        let count = self.load(Num::I32, Place::new(block, 4));
        let is_in = self.compare(Compare::LessUnsigned, Num::I32, index, count);
        let is_out = self.not(is_in);
        let args = vec![index, count, Arg::Here];
        self.stop(Some(is_out), Core::mos_stop_index, args);
        let block = self.make_own(xs, ty, of)?;
        let item = self.item(block, index, of);
        let item = self.moved_out(item, of);
        let size = Arg::Int(self.low.types.size(of).0.into());
        self.run(Core::mos_list_close, vec![block, index, size]);
        Ok(item)
    }

    // Texts --------------------------------------------------------------------------------------------------------------

    /// The kind of a part that is a value of a primitive type.
    fn part_kind(&self, ty: TyId) -> Option<Kind> {
        let base = self.low.cx.layouts.base(ty);
        Some(match self.low.cx.program.types.get(base) {
            IrTy::Str => Kind::Str,
            IrTy::Int(IntTy::U64) => Kind::Uint,
            IrTy::Int(_) => Kind::Int,
            IrTy::Float => Kind::Float,
            IrTy::Float32 => Kind::Float32,
            IrTy::Bool => Kind::Bool,
            IrTy::Char => Kind::Char,
            IrTy::Dim(dim) => match dim {
                Dim::Px => Kind::Px,
                Dim::Fr => Kind::Fr,
                Dim::Deg => Kind::Deg,
                Dim::Duration => Kind::Ms,
                Dim::Ratio => Kind::Ratio,
                Dim::Bytes => Kind::Bytes,
            },
            _ => return None,
        })
    }

    /// `"$a"` for one value.
    pub fn text_of(&mut self, a: &'p Expr) -> Res<Val> {
        let val = self.expr(a)?;
        if self.is_dead {
            return Ok(val);
        }
        let base = self.low.cx.layouts.base(a.ty);
        let (core, args) = match self.low.cx.program.types.get(base) {
            IrTy::Str => return Ok(val),
            IrTy::Color => (Core::mos_color_hex, vec![Self::number(val)]),
            IrTy::Char => (Core::mos_str_of_char, vec![Self::number(val)]),
            IrTy::Int(int) if *int != IntTy::U64 => {
                let wide = self.resize(Self::number(val), *int, IntTy::I64);
                (Core::mos_str_of_i64, vec![wide])
            }
            _ => {
                let table = self.table_of(1);
                self.write_part(table, val, a.ty)?;
                (Core::mos_str_from, vec![table.base, Arg::Int(1)])
            }
        };
        Ok(self.new_text(core, args))
    }

    fn new_text(&mut self, core: Core, args: Vec<Arg>) -> Val {
        let to = Callee::Core(core);
        self.called(to, args, mosaic_ir::TypeTable::STR)
    }

    /// The parts of a text, without conversions that the core does itself, and without empty ones.
    pub fn text_parts(&self, parts: &'p [Expr]) -> Vec<&'p Expr> {
        let mut out = Vec::new();
        for part in parts {
            match &part.kind {
                ExprKind::Const(Const::Str(text)) if text.as_str().is_empty() => {}
                ExprKind::Concat(inner) => out.extend(self.text_parts(inner)),
                ExprKind::Convert(Conversion::ToString, of) if self.part_kind(of.ty).is_some() => {
                    out.push(of);
                }
                _ => out.push(part),
            }
        }
        out
    }

    /// Room for the parts of a text.
    fn table_of(&mut self, count: usize) -> Place {
        let layout = self.low.types.of_text();
        let void = mosaic_ir::TypeTable::VOID;
        let piece = self.piece_of(layout, count as u32, false, void);
        Place::new(Arg::Var(piece), 0)
    }

    /// Evaluates the parts of a text. Gives the address of a table with them, and their number.
    pub fn part_table(&mut self, parts: &[&'p Expr]) -> Res<(Arg, Arg)> {
        let wants: Vec<_> = (parts.iter())
            .filter(|p| single(p).is_none())
            .map(|p| (*p, false))
            .collect();
        let mut vals = self.operands(&wants)?.into_iter();
        let table = self.table_of(parts.len());
        for (i, part) in parts.iter().enumerate() {
            let place = table.plus(i as u32 * 16);
            if let Some(char) = single(part) {
                let char = Val::num(Arg::Int(u32::from(char).into()));
                self.write_part(place, char, mosaic_ir::TypeTable::CHAR)?;
            } else {
                let val = vals.next().expect("one for each part");
                self.write_part(place, val, part.ty)?;
            }
        }
        Ok((table.base, Arg::Int(parts.len() as i64)))
    }

    /// Writes a `mos_part`.
    fn write_part(&mut self, place: Place, val: Val, ty: TyId) -> Res<()> {
        let (Some(kind), Some(num), At::Num(arg)) =
            (self.part_kind(ty), self.low.types.num(ty), val.at)
        else {
            return self.missing("this type in a text");
        };
        let how = if self.low.types.signed(ty) {
            Convert::Signed
        } else {
            Convert::Unsigned
        };
        let (num, arg) = match num {
            Num::F32 | Num::F64 => (Num::F64, self.widen_float(num, arg)),
            Num::Ptr | Num::I64 => (num, arg),
            _ => (Num::I64, self.convert(how, num, Num::I64, arg)),
        };
        self.store(Num::I32, place, Arg::Int(kind as i64));
        self.store(num, place.plus(8), arg);
        Ok(())
    }

    /// A text made of parts.
    pub fn concat(&mut self, parts: &'p [Expr], ty: TyId) -> Res<Val> {
        let parts = self.text_parts(parts);
        match parts.as_slice() {
            [] => Ok(self.constant(ty, &Const::Str(mosaic_base::Symbol::EMPTY))),
            [one] => self.text_of(one),
            _ => {
                let (table, count) = self.part_table(&parts)?;
                if self.is_dead {
                    return Ok(Val::num(Arg::Int(0)));
                }
                Ok(self.new_text(Core::mos_str_from, vec![table, count]))
            }
        }
    }
}

/// The character that a constant text has, if it is exactly one.
fn single(e: &Expr) -> Option<char> {
    let ExprKind::Const(Const::Str(text)) = &e.kind else {
        return None;
    };
    let mut chars = text.as_str().chars();
    chars.next().filter(|_| chars.next().is_none())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_are_sorted() {
        assert!(SAME.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(LANGUAGES.windows(2).all(|w| w[0].0 < w[1].0));
    }

    #[test]
    fn what_stops_knows_where_it_is() {
        for (name, _, gives) in SAME {
            let info = intrinsics::info(name);
            // `print` has an effect, and nobody has to know more about it.
            assert_eq!(info.stops && info.pure, *gives == Gives::OrStops, "{name}");
        }
    }
}
