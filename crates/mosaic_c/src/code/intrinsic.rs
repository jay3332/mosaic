//! Functions of `std/core` that the core of the runtime has, or that are a few signs of C.

use super::platform::ACTS;
use mosaic_ir::{Expr, ExprKind, FuncId, Place, PlaceRoot, Ty, TyId, intrinsics};

use super::Fun;
use super::args::Want;
use super::opened::Spot;
use super::place::part_of_list;
use super::value::{Fx, Own, Stops, Val, in_macro, prec};
use crate::items::{Item, MapPart};
use crate::types::layout::{Repr, int_suffix};
use crate::types::owners::address;

/// Functions of C that get the arguments as they are, borrowed.
const SAME: &[(&str, &str)] = &[
    ("about_model", "mos_about_model"),
    // The program finds pictures without `https:` among its own files.
    ("asset", "mos_image_url"),
    ("char.from_code", "mos_char_from_code"),
    ("char.is_letter", "mos_char_is_letter"),
    ("char.is_space", "mos_char_is_space"),
    ("color.alpha", "mos_color_alpha"),
    ("color.blue", "mos_color_blue"),
    ("color.chroma", "mos_color_chroma"),
    ("color.contrast", "mos_color_contrast"),
    ("color.covered", "mos_color_covered"),
    ("color.from_channels", "mos_color_from_channels"),
    ("color.green", "mos_color_green"),
    ("color.hex", "mos_color_hex"),
    ("color.hue", "mos_color_hue"),
    ("color.lightness", "mos_color_lightness"),
    ("color.mix", "mos_color_mix"),
    ("color.parse", "mos_color_parse"),
    ("color.red", "mos_color_red"),
    ("date_iso", "mos_date_iso"),
    ("date_parse", "mos_date_parse"),
    ("float.floored", "mos_floor"),
    ("float.from_bits", "mos_f64_of_bits"),
    ("float.multiply_add", "mos_fma"),
    ("float.parse", "mos_f64_parse"),
    ("float.sqrt", "mos_sqrt"),
    ("float.to_bits", "mos_f64_bits"),
    ("float32.from_bits", "mos_f32_of_bits"),
    ("float32.multiply_add", "mos_fmaf"),
    ("float32.to_bits", "mos_f32_bits"),
    ("image.bytes", "mos_image_bytes"),
    ("image.pixels", "mos_image_pixels"),
    ("image.url", "mos_image_url"),
    ("instant_iso", "mos_instant_iso"),
    ("instant_parse", "mos_instant_parse"),
    ("int.from", "mos_i32_from"),
    ("int.parse", "mos_i32_parse"),
    ("int16.from", "mos_i16_from"),
    ("int64.from", "mos_i64_from"),
    ("int64.parse", "mos_i64_parse"),
    ("int64.to_int", "mos_i64_to_i32"),
    ("int8.from", "mos_i8_from"),
    ("list.join", "mos_strs_join"),
    ("oklch", "mos_oklch"),
    ("string.cells", "mos_str_cells"),
    ("string.chars", "mos_str_chars"),
    ("string.count", "mos_str_count"),
    ("string.from_bytes", "mos_str_from_bytes"),
    ("string.from_chars", "mos_str_from_chars"),
    ("string.graphemes", "mos_str_graphemes"),
    ("string.index_of", "mos_str_index_of"),
    ("string.lower", "mos_str_lower"),
    ("string.replace", "mos_str_replace"),
    ("string.slice", "mos_str_slice"),
    ("string.split", "mos_str_split"),
    ("string.to_bytes", "mos_str_to_bytes"),
    ("string.trim", "mos_str_trim"),
    ("string.upper", "mos_str_upper"),
    ("time_iso", "mos_time_iso"),
    ("time_parse", "mos_time_parse"),
    ("uint16.from", "mos_u16_from"),
    ("uint32.from", "mos_u32_from"),
    ("uint64.from", "mos_u64_from"),
    ("uint64.to_int64", "mos_u64_to_i64"),
    ("uint8.clamped", "mos_clamped_u8"),
    ("uint8.from", "mos_u8_from"),
];

/// The same with the place in the source behind the arguments, because they can stop the program.
const STOPPING: &[(&str, &str)] = &[
    ("float.ceil", "mos_ceil"),
    ("float.fixed", "mos_str_fixed"),
    ("float.floor", "mos_floor_i32"),
    ("float.round", "mos_round"),
    ("float.truncate", "mos_truncate"),
];

/// The C function of one of these.
pub(crate) fn function_of(name: &str) -> Option<&'static str> {
    find(SAME, name).or_else(|| find(STOPPING, name))
}

fn find(table: &[(&str, &'static str)], name: &str) -> Option<&'static str> {
    table
        .binary_search_by_key(&name, |entry| entry.0)
        .ok()
        .map(|i| table[i].1)
}

/// Stops in a way that depends on values.
pub(crate) const STOPS: Fx = Fx {
    stops: Stops::Any,
    ..Fx::NONE
};

impl<'p> Fun<'_, 'p> {
    /// Evaluates arguments that are only looked at.
    pub(crate) fn looked(&mut self, args: &'p [Expr]) -> Vec<Val> {
        let wants: Vec<_> = args.iter().map(|a| (a, Want::Lent)).collect();
        self.operands(&wants)
    }

    /// Asks whether several threads should do a loop: `pieces.may.7(first, last, is_exclusive)`.
    fn may_split(&mut self, piece: FuncId, args: &'p [Expr], e: &'p Expr) -> Val {
        if !self.cx.pieces.contains(&piece) {
            return Val::constant("false", Own::Plain);
        }
        let vals = self.looked(&args[..2]);
        self.need(Item::Pieces(piece));
        let more = if is_true(&args[2]) { "" } else { " + 1" };
        let text = format!(
            "mos_may_split(&{}_pieces, (int64_t){} - {}{more})",
            self.cx.funcs[piece],
            vals[1].at(prec::UNARY),
            vals[0].at(prec::UNARY),
        );
        let fx = vals.iter().fold(ACTS, |fx, v| v.fx.and(fx));
        self.called(text, e.ty, fx)
    }

    /// `pieces.do(first, last, is_exclusive, piece)`
    fn in_pieces(&mut self, args: &'p [Expr], e: &'p Expr) -> Val {
        let ExprKind::Closure(piece, _) = &args[3].kind else {
            unreachable!("the pass wrote it");
        };
        if !self.cx.pieces.contains(piece) {
            // Behind a `false`.
            let ty = self.cx.ty(&mut self.needs, e.ty).to_owned();
            return Val::constant(format!("({ty})&mos_no_items"), Own::Plain);
        }
        let vals = self.operands(&[
            (&args[0], Want::Lent),
            (&args[1], Want::Lent),
            (&args[3], Want::Own),
        ]);
        self.need(Item::Pieces(*piece));
        let ty = self.cx.ty(&mut self.needs, e.ty).to_owned();
        let less = if is_true(&args[2]) { " - 1" } else { "" };
        let text = format!(
            "({ty})mos_in_pieces(&{}_pieces, {}, (int64_t){}{less}, (mos_fn *){})",
            self.cx.funcs[*piece],
            vals[0].text,
            vals[1].at(prec::UNARY),
            vals[2].at(prec::UNARY),
        );
        let fx = (vals.iter().fold(
            self.cx.value_fx(self.cx.layouts.base(args[3].ty)),
            |fx, v| v.fx.and(fx),
        ))
        .and(STOPS)
        .and(ACTS);
        self.called(text, e.ty, fx)
    }

    pub(crate) fn call_of(
        &mut self,
        function: &str,
        vals: &[Val],
        more: &str,
        ty: TyId,
        fx: Fx,
    ) -> Val {
        let texts: Vec<&str> = vals.iter().map(|v| v.text.as_str()).collect();
        let fx = vals.iter().fold(fx, |fx, v| v.fx.and(fx));
        self.called(format!("{function}({}{more})", texts.join(", ")), ty, fx)
    }

    /// A call of a function of the library.
    pub(crate) fn intrinsic(&mut self, name: &str, args: &'p [Expr], e: &'p Expr) -> Val {
        let name = &*intrinsics::normalized(name);
        if let Some(function) = find(SAME, name) {
            if matches!(name, "string.from_chars" | "string.from_bytes")
                && let Some(val) = self.text_of_part(function, args, e)
            {
                return val;
            }
            let vals = self.looked(args);
            return self.call_of(function, &vals, "", e.ty, Fx::NONE);
        }
        if let Some(function) = find(STOPPING, name) {
            let vals = self.looked(args);
            let at = format!(", {}", self.cx.at(e.span));
            return self.call_of(function, &vals, &at, e.ty, STOPS);
        }
        // Finding a value out again is slower, but right.
        if name == mosaic_ir::background::ONCE {
            return self.wanted(&args[0], Want::Own);
        }
        if let Some(val) = self.locale_intrinsic(name, args, e) {
            return val;
        }
        match name {
            "wrapping_add" | "wrapping_sub" | "wrapping_mul" | "saturating_add"
            | "saturating_sub" => {
                let vals = self.looked(args);
                let Ty::Int(ty) = *self.cx.program.types.get(e.ty) else {
                    unreachable!("only whole numbers have it");
                };
                let function = format!("mos_{name}_{}", int_suffix(ty));
                self.call_of(&function, &vals, "", e.ty, Fx::NONE)
            }
            "image.values" => {
                let mut vals = self.looked(args);
                vals[0].text = format!("(const mos_list *){}", vals[0].at(prec::UNARY));
                self.call_of("mos_image_values", &vals, "", e.ty, Fx::NONE)
            }
            // The program finds pictures by their names, as `mos_image_url` does.
            "asset_address" => self.wanted(&args[0], Want::Lent),
            "char.code" => self.cast("int32_t", &args[0]),
            "int64.to_float" => self.cast("double", &args[0]),
            "float.to_float32" => self.cast("float", &args[0]),
            "list.count" | "map.count" | "set.count" => {
                if let Some((_, count)) = self.held(&args[0]).and_then(|ty| self.held_items(ty)) {
                    return self.held_count(&args[0], count);
                }
                if let Some(part) = self.lent_part(&args[0]) {
                    return Val::new(format!("(int32_t){}", part.count), prec::UNARY, Fx::NONE);
                }
                let val = self.wanted(&args[0], Want::Lent);
                let count = self.open_count(&args[0]).map_or_else(
                    || format!("{}->head.count", val.at(prec::ONE)),
                    str::to_owned,
                );
                Val::new(format!("(int32_t){count}"), prec::UNARY, val.fx)
            }
            "list.at" => self.list_at(args, e),
            "list.get" => self.list_get(args, e),
            "list.filled" => self.list_filled(args, e),
            "list.slice" | "list.concat" => {
                let mut wants: Vec<_> = args.iter().map(|a| (a, Want::Lent)).collect();
                wants[0].1 = Want::Own;
                let vals = self.operands(&wants);
                let list = self.cx.ty(&mut self.needs, e.ty).to_owned();
                self.call_of(&format!("{list}_{}", &name[5..]), &vals, "", e.ty, Fx::NONE)
            }
            "map.get" => self.map_get(args, e),
            "map.keys" | "map.values" | "set.to_list" => {
                let part = if name == "map.values" {
                    MapPart::Values
                } else {
                    MapPart::Keys
                };
                let (map, list) = (self.cx.layouts.base(args[0].ty), self.cx.layouts.base(e.ty));
                self.need(Item::MapList(map, part, list));
                let vals = self.looked(args);
                let function = format!(
                    "{}_{}",
                    self.cx.layouts.name(map),
                    if name == "set.to_list" {
                        "list"
                    } else {
                        &name[4..]
                    }
                );
                self.call_of(&function, &vals, "", e.ty, Fx::NONE)
            }
            "set.contains" => {
                let vals = self.looked(args);
                let set = self.cx.ty(&mut self.needs, args[0].ty).to_owned();
                self.call_of(&format!("{set}_contains"), &vals, "", e.ty, Fx::NONE)
            }
            "set.from" => self.set_from(args, e),
            "encode" | "json.encode" => {
                let vals = self.operands(&[
                    (&args[0], Want::Pass),
                    (&args[1], Want::Lent),
                    (&args[2], Want::Lent),
                ]);
                let mut vals = vals.into_iter();
                match (vals.next(), vals.next(), vals.next()) {
                    (Some(value), Some(pretty), Some(names)) => {
                        self.encode_val(value, args[0].ty, &pretty.text, Some(&names.text))
                    }
                    _ => Val::constant("MOS_EMPTY", Own::Static),
                }
            }
            "decode" | "json.decode" => self.decode(&args[0], Some(&args[1]), e.ty),
            "panic" => {
                let val = self.wanted(&args[0], Want::Lent);
                if !self.is_dead {
                    self.panic(&val, e);
                }
                Val::constant("0", Own::Plain)
            }
            "print" => {
                let vals = self.looked(args);
                self.call_of(
                    if self.cx.apart.is_empty() {
                        "mos_print"
                    } else {
                        "mos_say"
                    },
                    &vals,
                    "",
                    e.ty,
                    Fx {
                        acts: true,
                        ..Fx::NONE
                    },
                )
            }
            "kernel.over" => self.over(args, e),
            mosaic_ir::pieces::DO => self.in_pieces(args, e),
            crate::sorts::SORT => {
                let vals = self.operands(&[(&args[0], Want::Own), (&args[1], Want::Lent)]);
                let cx = self.cx;
                let (list, order) = (cx.layouts.base(args[0].ty), cx.layouts.base(args[1].ty));
                let func = match args[1].kind {
                    ExprKind::Closure(func, _) if cx.analysis.is_lambda(cx.program, func) => {
                        Some(func)
                    }
                    _ => None,
                };
                self.need(Item::Sort(list, order, func));
                let text = format!(
                    "{}({}, {})",
                    cx.sort_name(list, order, func),
                    vals[0].text,
                    vals[1].text
                );
                let fx = (vals.iter())
                    .fold(cx.order_fx(order, func), |fx, v| v.fx.and(fx))
                    .and(STOPS);
                self.called(text, e.ty, fx)
            }
            _ if let Some(number) = name.strip_prefix(mosaic_ir::pieces::MAY) => {
                let piece = FuncId(number.parse().expect("the pass wrote it"));
                self.may_split(piece, args, e)
            }
            "text_size" => self.text_size(args, e),
            _ if name.starts_with("lanes.") => self.lanes(&name[6..], args, e),
            _ => {
                let host = self.host;
                match host.intrinsic(self, name, args, e) {
                    Some(val) => val,
                    None => self.platform(name, args, e),
                }
            }
        }
    }

    pub(crate) fn cast(&mut self, ty: &str, of: &'p Expr) -> Val {
        let val = self.wanted(of, Want::Lent);
        Val::new(
            format!("({ty}){}", val.at(prec::UNARY)),
            prec::UNARY,
            val.fx,
        )
    }

    /// Who owns a part of a collection.
    fn part_own(&self, whole: &Val, ty: TyId) -> Own {
        match whole.own {
            _ if !self.cx.layouts.get(ty).counted => Own::Plain,
            Own::Static => Own::Static,
            _ => Own::Lent,
        }
    }

    /// `xs[i]`
    fn list_at(&mut self, args: &'p [Expr], e: &'p Expr) -> Val {
        if self.held(&args[0]).is_some() {
            let item = self.held_at(args, e);
            return match self.held(e) {
                Some(ty) => self.listed(&item, ty),
                None => item,
            };
        }
        if let Some(part) = self.lent_part(&args[0])
            && let Some(spot) = Spot::of(&args[0])
        {
            let index = self.wanted(&args[1], Want::Lent);
            let at = (!self.cx.proofs.is_safe(e)).then(|| self.cx.at(e.span));
            let (item, fx) = (self.open_item(&spot, &index.text, at, e))
                .expect("a part knows its items and their number");
            return Val::place(item, part.from.own, part.from.fx.and(index.fx).and(fx));
        }
        let vals = self.looked(args);
        let [list, index] = vals.as_slice() else {
            return Val::constant("0", Own::Plain);
        };
        let own = self.part_own(list, e.ty);
        let fx = list.fx.and(index.fx);
        let name = self.cx.ty(&mut self.needs, args[0].ty).to_owned();
        let is_safe = self.cx.proofs.is_safe(e);
        if let Some(spot) = Spot::of(&args[0])
            && let Some((item, item_fx)) = self.open_item(
                &spot,
                &index.text,
                (!is_safe).then(|| self.cx.at(e.span)),
                e,
            )
        {
            return Val::place(item, own, fx.and(item_fx));
        }
        if is_safe {
            return Val::place(
                part_of_list(&list.at(prec::ONE), &format!("at[{}]", index.text)),
                own,
                fx.and(Fx::RELIES),
            );
        }
        let at = self.cx.at(e.span);
        Val::place(
            format!("*{name}_at({}, {}, {at})", list.text, index.text),
            own,
            fx.and(STOPS),
        )
    }

    /// A value that is behind a pointer, or `none` when the pointer is null.
    fn behind(&mut self, pointer: String, whole: &Val, of: TyId, ty: TyId, fx: Fx) -> Val {
        let c_type = self.cx.ty(&mut self.needs, of).to_owned();
        let (name, key) = self.temp();
        let (place, head) = self.declare(&name, key, &format!("const {c_type} *"));
        self.stmt(&format!("{head}{place} = {pointer}"), fx);
        let own = self.part_own(whole, ty);
        // What it points to can still change.
        let fx = Fx {
            reads: fx.reads,
            sees: fx.sees,
            ..Fx::NONE
        };
        let none = self.cx.none(ty);
        let some = match self.cx.layouts.get(ty).repr {
            Repr::Opt(_) => {
                let opt = self.cx.ty(&mut self.needs, ty).to_owned();
                format!("({opt}){{*{place}, true}}")
            }
            Repr::OptBox(_) => {
                // The box is a new one, so this value has an owner.
                self.need(Item::Box(self.cx.layouts.base(of)));
                let value = self.cx.copy(&mut self.needs, of, &format!("*{place}"));
                let name = self.cx.layouts.box_name(of).to_owned();
                let text = format!("{place} ? {name}_new(&({c_type}[]){{{value}}}[0]) : NULL");
                return Val {
                    pointer: Some(place),
                    ..Val::new(text, prec::COND, fx).owned_by(Own::Given)
                };
            }
            _ => format!("*{place}"),
        };
        Val {
            pointer: Some(place.clone()),
            ..Val::new(format!("{place} ? {some} : {none}"), prec::COND, fx).owned_by(own)
        }
    }

    /// `xs.get(i)`
    fn list_get(&mut self, args: &'p [Expr], e: &'p Expr) -> Val {
        let Repr::List(of) = self.cx.layouts.get(args[0].ty).repr else {
            return Val::constant("0", Own::Plain);
        };
        if let Some(ty) = self.held_flat(&args[0]) {
            let (pointer, list, fx) = self.held_get(args, ty);
            return self.behind(pointer, &list, of, e.ty, fx);
        }
        let is_simple = |val: &Val| {
            val.text
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
                && !val.fx.is_active()
        };
        if let Some(part) = self.lent_part(&args[0]) {
            let mut index = self.wanted(&args[1], Want::Lent);
            if !is_simple(&index) {
                index = self.spill(index, args[1].ty);
            }
            let pointer = format!(
                "(uint32_t){0} < {1} ? &{2}[(uint32_t){0}] : NULL",
                index.text, part.count, part.first
            );
            let fx = part.from.fx.and(index.fx);
            return self.behind(pointer, &part.from, of, e.ty, fx);
        }
        let vals = self.looked(args);
        let [list, index] = vals.as_slice() else {
            return Val::constant("0", Own::Plain);
        };
        let index_val = if is_simple(index) {
            index.clone()
        } else {
            self.spill(index.clone(), args[1].ty)
        };
        let list_val = if is_simple(list) || (list.is_place && !list.fx.is_active()) {
            list.clone()
        } else {
            self.spill(list.clone(), args[0].ty)
        };
        let xs = list_val.at(prec::ONE);
        // The same number in both places, or GCC warns about the one that is far below 0.
        let index = format!("(uint32_t){}", index_val.at(prec::UNARY));
        let count = part_of_list(&xs, "head.count");
        let item = part_of_list(&xs, &format!("at[{index}]"));
        let pointer = format!("{index} < {count} ? &{item} : NULL");
        self.behind(pointer, list, of, e.ty, list_val.fx.and(index_val.fx))
    }

    /// `m[key]`
    fn map_get(&mut self, args: &'p [Expr], e: &'p Expr) -> Val {
        let vals = self.looked(args);
        let [map, key] = vals.as_slice() else {
            return Val::constant("0", Own::Plain);
        };
        let Repr::Map(_, of) = self.cx.layouts.get(args[0].ty).repr else {
            return Val::constant("0", Own::Plain);
        };
        let name = self.cx.ty(&mut self.needs, args[0].ty).to_owned();
        self.behind(
            format!("{name}_get({}, {})", map.text, key.text),
            map,
            of,
            e.ty,
            map.fx.and(key.fx),
        )
    }

    /// `List.filled(n, value)`
    fn list_filled(&mut self, args: &'p [Expr], e: &'p Expr) -> Val {
        let vals = self.operands(&[(&args[0], Want::Lent), (&args[1], Want::Lent)]);
        let [count, value] = vals.as_slice() else {
            return Val::constant("0", Own::Plain);
        };
        let (count, value) = (count.clone(), value.clone());
        let value = if value.is_place {
            value
        } else {
            self.spill(value, args[1].ty)
        };
        let name = self.cx.ty(&mut self.needs, e.ty).to_owned();
        let kind = self.cx.kind(&mut self.needs, args[1].ty);
        let text = format!(
            "({name})mos_list_repeat({}, {}, &{kind})",
            address(&value.text),
            count.text
        );
        self.called(text, e.ty, count.fx.and(value.fx).and(STOPS))
    }

    /// `Set.from(xs)`
    fn set_from(&mut self, args: &'p [Expr], e: &'p Expr) -> Val {
        let list = self.wanted(&args[0], Want::Lent);
        if self.is_dead {
            return list;
        }
        let list = if list.is_place && !list.fx.is_active() {
            list
        } else {
            self.spill(list, args[0].ty)
        };
        let Repr::Set(of) = self.cx.layouts.get(e.ty).repr else {
            return list;
        };
        let name = self.cx.ty(&mut self.needs, e.ty).to_owned();
        let item = self.cx.ty(&mut self.needs, of).to_owned();
        let xs = list.at(prec::ONE);
        let set = self.spill(
            Val::given(format!("{name}_new({xs}->head.count)"), list.fx),
            e.ty,
        );
        let (each, _) = self.temp();
        self.stmt(
            &format!(
                "MOS_EACH({item}, {each}, {}) {name}_insert(&{}, *{each})",
                in_macro(&xs),
                set.text
            ),
            Fx::NONE,
        );
        set
    }

    /// A call of a function of the library that changes something in its place.
    pub(crate) fn intrinsic_mut(
        &mut self,
        name: &str,
        place: &'p Place,
        args: &'p [Expr],
        e: &'p Expr,
    ) -> Val {
        let name = &*intrinsics::normalized(name);
        let wants: Vec<_> = args
            .iter()
            .enumerate()
            .map(|(i, a)| {
                (
                    a,
                    if crate::analysis::takes_over(name, i + 1) {
                        Want::Own
                    } else {
                        Want::Lent
                    },
                )
            })
            .collect();
        let (to, vals) = self.target(place, &wants);
        if self.cx.layouts.is_held(to.ty) {
            // All of these change how many items there are, which the type doesn't allow.
            self.problem(e.span, format!("`{name}` on a list with a fixed count"));
            return Val::constant("0", Own::Plain);
        }
        if self.is_dead {
            return Val::constant("0", Own::Plain);
        }
        let root = Self::root_fx(place.root);
        let (at, way) = self.follow(&to, true);
        let mut texts = Vec::new();
        let mut fx = to.fx.and(way).and(root);
        for (val, (arg, want)) in vals.into_iter().zip(&wants) {
            let val = if *want == Want::Lent {
                self.kept_from(val, arg.ty, root)
            } else {
                val
            };
            let val = self.before_way(val, arg.ty, &to, way);
            fx = val.fx.and(fx);
            texts.push(val.text);
        }
        let ty = self.cx.ty(&mut self.needs, place.ty).to_owned();
        let slot = address(&at);
        let line = self.cx.at(e.span);
        let is_safe = self.cx.proofs.is_safe(e);
        let result = match name {
            "list.push" => self.called(format!("{ty}_push({slot}, {})", texts[0]), e.ty, fx),
            // Not a function of the library: see `appended`.
            "list.append" => {
                let text = format!("{at} = {ty}_concat({at}, {})", texts[0]);
                self.called(text, e.ty, fx)
            }
            "list.insert" => self.called(
                format!("{ty}_insert({slot}, {}, {}, {line})", texts[0], texts[1]),
                e.ty,
                fx.and(STOPS),
            ),
            "list.remove" => {
                let fx = fx.and(if is_safe { Fx::RELIES } else { STOPS });
                self.called(
                    format!("{ty}_remove({slot}, {}, {line})", texts[0]),
                    e.ty,
                    fx,
                )
            }
            "set.insert" | "set.remove" => self.called(
                format!("{ty}_{}({slot}, {})", &name[4..], texts[0]),
                e.ty,
                fx,
            ),
            "map.remove" => self.map_remove((&ty, "remove"), place.ty, &slot, &texts[0], e.ty, fx),
            mosaic_ir::entries::TAKE => {
                self.map_remove((&ty, "take"), place.ty, &slot, &texts[0], e.ty, fx)
            }
            _ => {
                self.problem(
                    e.span,
                    format!("`{name}` isn't there in a compiled program"),
                );
                return Val::constant("0", Own::Plain);
            }
        };
        if !matches!(place.root, PlaceRoot::Cell(_)) || self.is_dead {
            return result;
        }
        let result = if self.gives_nothing(e.ty) {
            result
        } else {
            self.spill(result, e.ty)
        };
        self.changed(place.root, &to);
        result
    }

    /// `m.remove(key)`, and the same for a value whose entry stays.
    fn map_remove(
        &mut self,
        (name, what): (&str, &str),
        map: TyId,
        slot: &str,
        key: &str,
        ty: TyId,
        fx: Fx,
    ) -> Val {
        let Repr::Map(_, of) = self.cx.layouts.get(map).repr else {
            return Val::constant("0", Own::Plain);
        };
        let c_type = self.cx.ty(&mut self.needs, ty).to_owned();
        // What stays in the entry.
        let left = match (what, &self.cx.layouts.get(of).repr) {
            ("remove", _) => String::new(),
            (_, Repr::Str) => ", MOS_EMPTY".to_owned(),
            _ => format!(", {}", self.cx.empty(&mut self.needs, of)),
        };
        let own = if self.cx.layouts.get(ty).counted {
            Own::Given
        } else {
            Own::Plain
        };
        let (result, _) = self.temp();
        self.declared += 1;
        match self.cx.layouts.get(ty).repr {
            Repr::Opt(_) => {
                self.line(&format!("{c_type} {result} = {{0}};"));
                self.stmt(
                    &format!("{result}.has = {name}_{what}({slot}, {key}, &{result}.value{left})"),
                    fx,
                );
            }
            Repr::OptPointer(_) | Repr::OptCase { .. } => {
                let none = self.cx.none(ty);
                self.line(&format!("{c_type} {result} = {none};"));
                self.stmt(
                    &format!("(void){name}_{what}({slot}, {key}, &{result}{left})"),
                    fx,
                );
            }
            _ => {
                let inner = self.cx.ty(&mut self.needs, of).to_owned();
                let (value, _) = self.temp();
                self.line(&format!("{inner} {value};"));
                let none = self.cx.none(ty);
                let val = Val::place(
                    value.clone(),
                    if self.cx.layouts.get(of).counted {
                        Own::Given
                    } else {
                        Own::Plain
                    },
                    Fx::NONE,
                );
                let some = self.some_of(val, of, ty);
                self.stmt(
                    &format!(
                        "{c_type} {result} = {name}_{what}({slot}, {key}, &{value}{left}) ? {} : {none}",
                        some.text
                    ),
                    fx,
                );
            }
        }
        Val::place(result, own, Fx::NONE)
    }
}

fn is_true(e: &Expr) -> bool {
    matches!(e.kind, ExprKind::Const(mosaic_ir::Const::Bool(true)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tables_are_sorted() {
        for table in [SAME, STOPPING] {
            assert!(table.windows(2).all(|w| w[0].0 < w[1].0));
        }
    }

    #[test]
    fn every_function_of_std_that_stops_is_known_to() {
        for (name, _) in SAME {
            assert!(!intrinsics::info(name).stops, "{name}");
        }
        for (name, _) in STOPPING {
            assert!(intrinsics::info(name).stops, "{name}");
        }
    }
}
