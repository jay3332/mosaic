//! Functions of the standard library that aren't written in Mosaic: what stands for a call of each.
//!
//! Those about views, canvases and tests of views belong to [`Gen::view_intrinsic`].

use mosaic_base::Span;
use mosaic_ir::intrinsics::normalized;
use mosaic_ir::proofs::Range;
use mosaic_ir::{Conversion, Expr, ExprKind, IntTy, Ty, TyId};

use super::expr::Held;
use super::members::PLACE;
use super::ops::fround;
use super::{Gen, Want};
use crate::Entry;
use crate::js::tree::{Binary, FuncKind, StmtKind as Js, Unary};
use crate::js::{self, Stmt, Var};

/// What is certain about a call.
#[derive(Clone, Copy)]
pub(super) struct Known {
    /// It can't stop the program.
    pub is_safe: bool,
    /// Bounds of the second and third argument.
    pub ranges: [Option<Range>; 2],
}

impl Known {
    pub(super) const NOTHING: Self = Self {
        is_safe: false,
        ranges: [None; 2],
    };

    const fn is_positive(&self, i: usize) -> bool {
        matches!(self.ranges[i], Some(range) if range.least >= 0)
    }
}

/// The greatest `int`, which stands for "up to the end".
const END: f64 = 2_147_483_647.0;

impl<'p> Gen<'p> {
    /// Who else has the result of a library function.
    #[allow(clippy::unused_self)]
    pub(super) fn intrinsic_held(&self, name: &str) -> Held {
        match normalized(name).as_str() {
            "list.at" | "list.get" | "map.get" => Held::Read,
            _ => Held::New,
        }
    }

    /// A call of a library function.
    pub(super) fn call_intrinsic(&mut self, e: &'p Expr, name: &str, args: &'p [Expr]) -> js::Expr {
        let name = normalized(name);
        // `uint8.from(n)` of an `int` needs no BigInt.
        if let ("int8.from" | "int16.from" | "uint8.from" | "uint16.from" | "uint32.from", [arg]) =
            (name.as_str(), args)
            && let ExprKind::Convert(Conversion::IntToInt, inner) = &arg.kind
            && !self.types.is_big(inner.ty)
        {
            let value = self.value(inner, Want::Read);
            let Ty::Optional(to) = self.types.get(e.ty) else {
                unreachable!("`from` gives an optional");
            };
            let to = self.types.int(*to).expect("an integer");
            let range = self.facts.range(inner);
            return self.narrowed(value, to, range);
        }
        if let Some(known) = self.read_growing(e, &name, args) {
            return known;
        }
        if let Some(piece) = name.strip_prefix(mosaic_ir::pieces::MAY) {
            return self.may_cut(piece, args, self.at);
        }
        if name == mosaic_ir::pieces::DO {
            return self.in_pieces(args, self.at);
        }
        let card = if name == "kernel.over" {
            self.on_card(args, e.ty)
        } else {
            None
        };
        let types: Vec<TyId> = args.iter().map(|arg| arg.ty).collect();
        let parts: Vec<_> = (args.iter().enumerate())
            .map(|(i, arg)| {
                let keeps = matches!(
                    (name.as_str(), i),
                    ("list.filled", 1) | ("first_of" | "list.map_async" | "func.once", 0)
                );
                (arg, if keeps { Want::Keep } else { Want::Read })
            })
            .collect();
        let values = self.values(&parts);
        if card.is_some() {
            return self.over(values, &types, e.ty, card, self.at);
        }
        let range = |i: usize| args.get(i).and_then(|arg| self.facts.range(arg));
        let known = Known {
            is_safe: self.facts.is_safe(e),
            ranges: [range(1), range(2)],
        };
        self.intrinsic(&name, values, &types, e.ty, known, self.at)
    }

    /// An integer as an optional of a smaller type.
    fn narrowed(&mut self, value: js::Expr, to: IntTy, range: Option<Range>) -> js::Expr {
        let (least, greatest) = to.range();
        if range.is_some_and(|range| range.is_within(least, greatest)) {
            return value;
        }
        let value = self.stable("n", value);
        let compare =
            |op, limit: i128| js::Expr::binary(op, value.clone(), js::Expr::int(limit as i64));
        let test = js::Expr::binary(
            Binary::And,
            compare(Binary::Ge, least),
            compare(Binary::Le, greatest),
        );
        js::Expr::cond(test, value.clone(), js::Expr::Undefined)
    }

    /// A library function of values that are there. An async one gives its steps.
    #[allow(clippy::too_many_lines, reason = "a table")]
    pub(super) fn intrinsic(
        &mut self,
        name: &str,
        mut args: Vec<js::Expr>,
        types: &[TyId],
        ret: TyId,
        known: Known,
        at: Span,
    ) -> js::Expr {
        let name = normalized(name);
        let name = name.as_str();
        if let Entry::Parts(parts) = &self.options.entry {
            match name {
                // The page and other packages keep something under names too.
                "storage.get" | "storage.set" | "storage.remove" | "storage.changed" => {
                    let before = js::Expr::str(&format!("{}/", parts.package));
                    let key = std::mem::replace(&mut args[0], js::Expr::Undefined);
                    args[0] = js::Expr::binary(Binary::Add, before, key);
                }
                // It is the window of somebody else.
                "window.close" => return self.call("idle", args, at),
                _ => {}
            }
        }
        // Those that the runtime has with the same arguments.
        let in_test = (self.options.entry == Entry::Tests).then(|| in_test(name));
        if let Some(same) = in_test.flatten().or_else(|| direct(name)) {
            return self.call(same, args, at);
        }
        // They need nothing but the browser. A test has to know that it waits for one.
        if let Some(steps) = beside_the_page(name) {
            let steps = self.call(steps, args, at);
            return if self.options.entry == Entry::Tests {
                self.call("countSteps", vec![steps], at)
            } else {
                steps
            };
        }
        // The module that knows it is loaded first. Only `ModelData.read` calls it, which can wait.
        if name == "about_model" {
            let mut steps = self.call("aboutModel", args, at);
            if self.options.entry == Entry::Tests {
                steps = self.call("countSteps", vec![steps], at);
            }
            return js::Expr::YieldAll(Box::new(steps));
        }
        if let Some(text) = self.locale_intrinsic(name, &mut args, at) {
            return text;
        }
        let int = js::Expr::int;
        let binary = js::Expr::binary;
        let method = |of, name, args| js::Expr::method(of, name, args);
        let global = js::Expr::global;
        let mut rest = args.into_iter();
        let mut next = || rest.next().expect("the call has every argument");
        let of = |g: &Self, i: usize| match g.types.get(types[i]) {
            Ty::List(of) | Ty::Set(of) | Ty::Map(of, _) => *of,
            ty => unreachable!("{ty:?} has no items"),
        };
        match name {
            // Lists
            "list.count" => next().member("length"),
            "list.at" if known.is_safe => next().index(next()),
            "list.at" => {
                let args = vec![next(), next()];
                self.call("item", args, at)
            }
            "list.get" if self.types.is_wrapped(ret) => {
                let list = self.stable("list", next());
                let i = self.stable("i", next());
                let is_there = binary(Binary::Lt, i.clone(), list.clone().member("length"));
                let is_there = if known.is_positive(0) {
                    is_there
                } else {
                    let above = binary(Binary::Ge, i.clone(), int(0));
                    binary(Binary::And, above, is_there)
                };
                let some = self.some(list.index(i), ret);
                js::Expr::cond(is_there, some, js::Expr::Undefined)
            }
            "list.get" => next().index(next()),
            "list.slice" => {
                let (list, start, end) = (next(), next(), next());
                let to_end = matches!(end, js::Expr::Num(END));
                let item = of(self, 0);
                let sliced = if known.is_positive(0) && (to_end || known.is_positive(1)) {
                    let mut args = vec![start];
                    if !to_end {
                        args.push(end);
                    }
                    method(list, "slice", args)
                } else {
                    self.call("sliceList", vec![list, start, end], at)
                };
                self.items_shared(sliced, item)
            }
            "list.concat" => {
                let item = of(self, 0);
                if self.types.is_bytes(ret) {
                    return self.call("joinBytes", vec![next(), next()], at);
                }
                let all = method(next(), "concat", vec![next()]);
                self.items_shared(all, item)
            }
            "list.join" => method(next(), "join", vec![next()]),
            "list.filled" => {
                let args = vec![next(), next()];
                let is_bytes = self.types.is_bytes(ret);
                self.call(if is_bytes { "filledBytes" } else { "filled" }, args, at)
            }
            "list.map_async" => {
                let owner = self.owner();
                let args = vec![owner, next(), next(), next()];
                // What it gives is known by the function that changes an item.
                let gives_bytes = matches!(self.types.get(types[1]), Ty::Func { ret, .. }
                    if *self.types.get(*ret) == Ty::Int(IntTy::U8));
                self.call(if gives_bytes { "mapBytes" } else { "mapAsync" }, args, at)
            }
            "first_of" => {
                let args = vec![self.owner(), next()];
                self.call("firstOf", args, at)
            }
            "func.once" => {
                let args = vec![next()];
                self.call("once", args, at)
            }
            // Maps and sets
            "map.count" | "set.count" => next().member("size"),
            "map.get" => {
                let (map, key) = (next(), next());
                let key_ty = of(self, 0);
                let is_simple = self.types.is_simple_key(key_ty);
                let key = if is_simple {
                    key
                } else {
                    let f = self.key(key_ty);
                    js::Expr::call(f, vec![key], Span::default())
                };
                if self.types.is_wrapped(ret) {
                    let map = self.stable("map", map);
                    let key = self.stable("key", key);
                    let is_there = method(map.clone(), "has", vec![key.clone()]);
                    let found = method(map, "get", vec![key]);
                    let found = if is_simple {
                        found
                    } else {
                        found.index(int(1))
                    };
                    let some = self.some(found, ret);
                    js::Expr::cond(is_there, some, js::Expr::Undefined)
                } else if is_simple {
                    method(map, "get", vec![key])
                } else {
                    let entry = method(map, "get", vec![key]);
                    js::Expr::Index(Box::new((entry, int(1))), true)
                }
            }
            "map.keys" | "map.values" => {
                let map = next();
                let Ty::Map(key, value) = self.types.get(types[0]) else {
                    unreachable!("a map");
                };
                let (is_keys, is_simple) = (name == "map.keys", self.types.is_simple_key(*key));
                let list = match (is_keys, is_simple) {
                    (true, true) => spread(method(map, "keys", Vec::new())),
                    (false, true) => spread(method(map, "values", Vec::new())),
                    (true, false) => self.call("keysBy", vec![map], at),
                    (false, false) => self.call("valuesBy", vec![map], at),
                };
                let list = self.list_of(list, ret);
                self.items_shared(list, if is_keys { *key } else { *value })
            }
            "set.from" => {
                let item = of(self, 0);
                let items = next();
                let items = self.items_shared(items, item);
                self.set_of(items, item)
            }
            "set.to_list" => {
                let item = of(self, 0);
                let set = next();
                let items = if self.types.is_simple_key(item) {
                    set
                } else {
                    method(set, "values", Vec::new())
                };
                let items = self.list_of(spread(items), ret);
                self.items_shared(items, item)
            }
            "set.contains" => {
                let (set, item) = (next(), next());
                let item_ty = of(self, 0);
                let item = if self.types.is_simple_key(item_ty) {
                    item
                } else {
                    let key = self.key(item_ty);
                    js::Expr::call(key, vec![item], Span::default())
                };
                method(set, "has", vec![item])
            }
            // Text
            "string.upper" => method(next(), "toUpperCase", Vec::new()),
            "string.lower" => method(next(), "toLowerCase", Vec::new()),
            "string.slice" => {
                let mut args = vec![next(), next(), next()];
                if matches!(args[2], js::Expr::Num(END)) {
                    args.pop();
                }
                self.call("slice", args, at)
            }
            "string.index_of" => {
                let mut args = vec![next(), next(), next()];
                if args[2] == int(0) {
                    args.pop();
                }
                self.call("indexOf", args, at)
            }
            "char.code" => next(),
            // Numbers
            "int64.parse" | "uint64.parse" => {
                let ty = if name == "int64.parse" {
                    IntTy::I64
                } else {
                    IntTy::U64
                };
                let (least, greatest) = ty.range();
                let limits = [least, greatest].map(big);
                let [least, greatest] = limits;
                self.call("parseInteger", vec![next(), least, greatest], at)
            }
            "int64.to_float" => js::Expr::call(global("Number"), vec![next()], Span::default()),
            "int8.from" | "int16.from" | "uint8.from" | "uint16.from" | "uint32.from" => {
                let Ty::Optional(to) = self.types.get(ret) else {
                    unreachable!("`from` gives an optional");
                };
                let (least, greatest) = self.types.int(*to).expect("an integer").range();
                self.call("fromInt64", vec![next(), big(least), big(greatest)], at)
            }
            "uint64.from" => {
                let value = self.stable("n", next());
                let test = binary(Binary::Ge, value.clone(), big(0));
                js::Expr::cond(test, value, js::Expr::Undefined)
            }
            "uint64.to_int64" => {
                let value = self.stable("n", next());
                let test = binary(Binary::Le, value.clone(), big(i128::from(i64::MAX)));
                js::Expr::cond(test, value, js::Expr::Undefined)
            }
            "float.floor" | "float.ceil" if known.is_safe => {
                let value = method(global("Math"), &name["float.".len()..], vec![next()]);
                binary(Binary::BitOr, value, int(0))
            }
            "float.round" if known.is_safe => {
                let value = self.call("roundAway", vec![next()], at);
                binary(Binary::BitOr, value, int(0))
            }
            "float.truncate" if known.is_safe => binary(Binary::BitOr, next(), int(0)),
            "float.floor" => self.call("floor", vec![next()], at),
            "float.ceil" => self.call("ceil", vec![next()], at),
            "float.round" => self.call("round", vec![next()], at),
            "float.truncate" => self.call("truncate", vec![next()], at),
            "float.floored" => method(global("Math"), "floor", vec![next()]),
            "float.sqrt" => method(global("Math"), "sqrt", vec![next()]),
            "float.to_float32" => fround(next()),
            "wrapping_add" | "wrapping_sub" | "wrapping_mul" | "saturating_add"
            | "saturating_sub" => {
                let ty = self.types.int(ret).expect("only whole numbers have it");
                self.fitting(name, ty, next(), next())
            }
            "panic" => self.call("stop", vec![js::Expr::str("program.panic"), next()], at),
            // Colors
            "color.red" => binary(Binary::UShr, next(), int(24)),
            "color.green" | "color.blue" => {
                let shift = if name == "color.green" { 16 } else { 8 };
                let moved = binary(Binary::Shr, next(), int(shift));
                binary(Binary::BitAnd, moved, int(255))
            }
            "color.alpha" => binary(Binary::BitAnd, next(), int(255)),
            // JSON
            "encode" | "json.encode" => {
                let (value, pretty, names) = (next(), next(), next());
                self.encode(value, types[0], Some(pretty), Some(names), at)
            }
            "decode" | "json.decode" => {
                let (text, names) = (next(), next());
                self.decode(text, ret, Some(names), at)
            }
            "clock.now" | "zone_now" => {
                let now = self.call("turnTime", Vec::new(), at);
                self.struct_of(ret, vec![now])
            }
            // The number of the time zone only says when to ask again.
            "zone_offset" => {
                let moment = next();
                let moment = self.part(moment, types[0], 0);
                self.call("utcOffset", vec![moment], at)
            }
            "zone_offset_in" => {
                let args = vec![next(), next()];
                self.call("zoneOffset", args, at)
            }
            "notifications.show" => {
                let (title, text, to) = (next(), next(), next());
                if is_nowhere(&to) {
                    return self.call("showNotice", vec![title, text], at);
                }
                let go = self.told_from_outside(&PLACE);
                self.call("noticeTo", vec![title, text, to, go], at)
            }
            "notifications.question" => {
                let (title, text, _buttons, to, id) = (next(), next(), next(), next(), next());
                let go = self.told_from_outside(&PLACE);
                self.call("askNotice", vec![title, text, to, id, go], at)
            }
            "notifications.schedule" => {
                let (title, text, moment, id, to) = (next(), next(), next(), next(), next());
                let moment = self.part(moment, types[2], 0);
                let mut args = vec![title, text, moment, id];
                if !is_nowhere(&to) {
                    self.uses(crate::runtime::Part::LEADS);
                    args.extend([to, self.told_from_outside(&PLACE)]);
                }
                self.call("planNotice", args, at)
            }
            "testnotifications.lead" => {
                let args = vec![next(), self.told_from_outside(&PLACE)];
                self.call("leadTo", args, at)
            }
            "files.save_as" => {
                let args = vec![next(), next()];
                let saved = self.call("saveFile", args, at);
                Self::ready(saved)
            }
            // Those of `TestClock` and `TestRandom`, whose first property says where they begin.
            "testrandom.float" | "testclock.now" | "testclock.sleep" | "testclock.frame"
            | "testclock.pass" | "testclock.leap" => {
                let of = self.owner();
                let cells = self.cells();
                let comp = cells.comp().map(|id| &self.program.comps[id]);
                let first = comp.and_then(|comp| comp.props.first());
                let start = cells.read(first.expect("they have one").cell);
                if name == "testrandom.float" {
                    return self.call("testFloat", vec![of, start], at);
                }
                let mut args = vec![of, start.named(js::Name::field("ms"))];
                match name {
                    "testclock.now" => {
                        let now = self.call("testTime", args, at);
                        self.struct_of(ret, vec![now])
                    }
                    "testclock.frame" => {
                        args.extend([int(16), int(16)]);
                        self.call("testSleep", args, at)
                    }
                    name => {
                        args.push(next());
                        let function = match name {
                            "testclock.sleep" => "testSleep",
                            "testclock.leap" => "skip",
                            _ => "advance",
                        };
                        self.call(function, args, at)
                    }
                }
            }
            "testgamepad.settle"
            | "testhttp.settle"
            | "testlocation.settle"
            | "testsocket.settle"
            | "testspeech.settle" => self.call("testSettle", Vec::new(), at),
            // The last argument only says that the size depends on the fonts.
            "text_size" => {
                let args = vec![next(), next(), next(), next()];
                self.call("textSize", args, at)
            }
            // Pictures are their addresses.
            "image.url" => next(),
            "asset" | "asset_address" => match next() {
                js::Expr::Str(path) => js::Expr::str(&crate::output::asset_address(path.as_str())),
                _ => unreachable!("the checker lets only constants through"),
            },
            "system.platform" => js::Expr::str("web"),
            "kernel.over" => {
                let args: Vec<_> = rest.collect();
                self.over(args, types, ret, None, at)
            }
            _ if name.starts_with("lanes.") => {
                unreachable!("only versions of kernels have lanes, and their references run here")
            }
            _ => self.view_intrinsic(name, rest.collect()),
        }
    }

    /// A new list whose items another one has too.
    fn items_shared(&mut self, list: js::Expr, item: TyId) -> js::Expr {
        if self.types.owns(item) {
            self.call("shareAll", vec![list], Span::default())
        } else {
            list
        }
    }

    /// `kernel.over(…)`: the reference for each set of values, in a loop.
    /// `card` is what a graphics card needs to know of the kernel, if it can do this.
    fn over(
        &mut self,
        args: Vec<js::Expr>,
        types: &[TyId],
        ret: TyId,
        card: Option<Var>,
        at: Span,
    ) -> js::Expr {
        let mut args = args.into_iter();
        let mut kernel = args.next().expect("the kernel");
        if card.is_some() {
            kernel = self.stable("kernel", kernel);
        }
        let Ty::Func { params, .. } = self.types.get(types[0]) else {
            unreachable!("the first argument is the kernel");
        };
        let of = |ty| self.types.base(ty);
        let is_list: Vec<bool> = (params.iter().zip(&types[1..]))
            .map(|(param, given)| of(*param) != of(*given))
            .collect();
        let columns: Vec<_> = args.map(|arg| self.stable("list", arg)).collect();
        let lists: Vec<_> = (columns.iter().zip(&is_list))
            .filter(|(_, is_list)| **is_list)
            .map(|(column, _)| column.clone())
            .collect();
        let Some(first) = lists.first().cloned() else {
            return self.list_of(js::Expr::Array(Vec::new()), ret);
        };
        if lists.len() > 1 {
            let check = self.call("sameCounts", lists, at);
            self.out.push(Stmt::expr(check));
        }
        let count = first.member("length");
        let call = |i: Var| {
            let values = (columns.iter().zip(&is_list))
                .map(|(column, is_list)| {
                    let column = column.clone();
                    if *is_list {
                        column.index(i.into())
                    } else {
                        column
                    }
                })
                .collect();
            js::Expr::call(kernel.clone(), values, at)
        };
        let none = js::Expr::Array(Vec::new());
        let result = if card.is_some() {
            let var = self.changing_var("result");
            self.out.push(Stmt::variable(var, Some(none)));
            var.into()
        } else {
            self.save("result", none)
        };
        let i = self.var("i");
        let one = call(i);
        let body = vec![Stmt::expr(js::Expr::method(
            result.clone(),
            "push",
            vec![one],
        ))];
        let whole = Stmt::new(Js::For(Box::new(js::tree::For {
            first: Some(Stmt::variable(i, Some(js::Expr::int(0)))),
            test: Some(js::Expr::binary(Binary::Lt, i.into(), count.clone())),
            next: Some(js::Expr::Update {
                up: true,
                prefix: false,
                of: Box::new(i.into()),
            }),
            body,
        })));
        if let Some(card) = card {
            let i = self.var("i");
            let one = js::Func::giving(vec![i], call(i)).into();
            let args = vec![card.into(), js::Expr::Array(columns), count.clone(), one];
            let list = self.call("onCard", args, at);
            let list = js::Expr::Assign(None, Box::new((result.clone(), list)));
            let may = self.call("mayCard", vec![count], at);
            // The page only keeps the loop, see `apart::uncut`.
            let on_card = Js::If(may, vec![Stmt::expr(list)], vec![whole]);
            self.out.push(Stmt::new(on_card));
        } else {
            self.out.push(whole);
        }
        self.list_of(result, ret)
    }

    /// `function* () { return value }()`: steps for something that is ready at once.
    pub(super) fn ready(value: js::Expr) -> js::Expr {
        let func = js::Func {
            kind: FuncKind::Generator,
            ..js::Func::giving(Vec::new(), value)
        };
        js::Expr::call(func.into(), Vec::new(), Span::default())
    }
}

/// `[...items]`
fn spread(items: js::Expr) -> js::Expr {
    js::Expr::Array(vec![js::Expr::Spread(Box::new(items))])
}

/// A BigInt.
pub(super) fn big(value: i128) -> js::Expr {
    let digits = js::Expr::Big(mosaic_base::Symbol::new(&value.unsigned_abs().to_string()));
    if value < 0 {
        js::Expr::Unary(Unary::Neg, Box::new(digits))
    } else {
        digits
    }
}

/// Whether the place that a message leads to is known to be none.
fn is_nowhere(to: &js::Expr) -> bool {
    matches!(to, js::Expr::Str(to) if to.as_str().is_empty())
}

/// What the outside is in tests: nothing but memory.
fn in_test(name: &str) -> Option<&'static str> {
    Some(match name {
        "http.exchange" => "testSend",
        "http.open" => "testOpen",
        "http.hear" => "testNever",
        "http.hang_up" => "idle",
        "storage.get" => "testGet",
        "storage.set" => "testSet",
        "storage.remove" => "testRemove",
        "files.read" => "testRead",
        "files.read_bytes" => "testReadBytes",
        "files.write" | "files.write_bytes" => "testWrite",
        "files.remove" => "testRemoveFile",
        "files.read_part" => "testReadPart",
        "files.append" => "testAppend",
        "files.entry" => "testEntry",
        "files.entries" => "testEntries",
        "files.alter" => "testAlter",
        "files.differs" => "testDiffers",
        "files.choose" | "files.pick" => "testChoose",
        "files.save_as" | "notifications.request" | "notifications.show" => "testRefuse",
        "notifications.question" => "testAsk",
        "share.send" | "notifications.schedule" => "testShare",
        "notifications.withdraw" => "idle",
        "speech.utter" => "testSpeak",
        "storage.changed" | "window.keep_awake" => "testNever",
        "location.allowed" | "location.measured" => "testPlace",
        "next_turn" => "testNextTurn",
        "window.announce" => "testSay",
        "window.closing" => "testClosing",
        "window.menu_choice" => "noMenus",
        "window.set_full_screen" => "testFill",
        "clipboard.read_text" => "testPaste",
        "clipboard.write_text" => "testCopy",
        "clipboard.read_picture" => "testPastePicture",
        "clipboard.write_picture" => "testCopyPicture",
        "window.close" | "window.open_url" | "haptics.tap" => "idle",
        "system.language" => "testLanguage",
        "doorway.open" => "testDoor",
        "doorway.hear" => "testNever",
        "doorway.close" => "idle",
        "camera.sight" | "tape.picture" => "clearPicture",
        "still_picture" => "grayPicture",
        "tape.has_volume" => "testVolume",
        "tape.load" => "testLoad",
        "tape.news" => "testNews",
        "tape.place" => "testTapePlace",
        "camera.start" | "camera.stop" | "microphone.open" | "microphone.close" | "tape.hold"
        | "tape.show" | "tape.show_nothing" => "idle",
        "camera.news" => "testCamera",
        // Only an open camera takes one, and in a test none is.
        "camera.shoot" => "testNever",
        "microphone.news" => "testMicrophone",
        "tape.follow" | "tape.run" | "tape.move" | "tape.adjust" | "tape.close" | "tape.begin"
        | "tape.end" | "tape.loudness" => "idle",
        "vault.get" => "testSecret",
        "vault.set" => "testKeepSecret",
        "vault.remove" => "testForgetSecret",
        "wire.open" => "testSocket",
        "wire.close" => "idle",
        "wire.receive" | "wire.send" | "wire.send_bytes" | "wire.online" => "testNever",
        "pad_port.next" => "testNever",
        "pad_port.axes" => "padAxes",
        "pad_port.rumble" => "idle",
        "pad_port.type" => "testPadKey",
        _ => return None,
    })
}

/// Works that the browser does while the program goes on.
fn beside_the_page(name: &str) -> Option<&'static str> {
    Some(match name {
        "decode_picture" => "decodePicture",
        "encode_picture" => "encodePicture",
        _ => return None,
    })
}

/// Functions of the runtime that take the same arguments and give the same result.
fn direct(name: &str) -> Option<&'static str> {
    Some(match name {
        "string.count" => "count",
        "string.cells" => "cellsOfText",
        "string.chars" => "chars",
        "string.from_chars" => "fromChars",
        "string.graphemes" => "graphemes",
        "string.to_bytes" => "toBytes",
        "string.from_bytes" => "fromBytes",
        "string.replace" => "replace",
        "string.split" => "split",
        "string.trim" => "trim",
        "char.from_code" => "fromCode",
        "char.is_letter" => "isLetter",
        "char.is_space" => "isSpace",
        "instant_iso" => "isoInstant",
        "open_window" => "noWindows",
        "page_is_on_apple" => "isApple",
        "instant_parse" => "parseInstant",
        "date_iso" => "isoDate",
        "date_parse" => "parseDay",
        "time_iso" => "isoTime",
        "time_parse" => "parseSeconds",
        "int.parse" => "parseInt32",
        "int.from" => "intFrom",
        "int64.to_int" => "toInt",
        "int64.from" => "int64From",
        "uint8.clamped" => "byte",
        "float.parse" => "parseFloat64",
        "float.to_bits" => "floatBits",
        "float.from_bits" => "floatOfBits",
        "float32.to_bits" => "float32Bits",
        "float32.from_bits" => "float32OfBits",
        "float.fixed" => "fixed",
        "decimal" => "decimal",
        "print" => "print",
        "advise" => "advise",
        "oklch" => "oklch",
        "color.from_channels" => "rgba",
        "color.lightness" => "lightness",
        "color.chroma" => "chroma",
        "color.hue" => "hue",
        "color.covered" => "covered",
        "color.mix" => "mix",
        "color.contrast" => "contrast",
        "color.hex" => "hex",
        "color.parse" => "parseColor",
        "image.bytes" => "imageFrom",
        "image.pixels" => "pixelsOf",
        "image.values" => "valuesOf",
        "image.at" => "pictureAt",
        "image.value" => "pictureValue",
        "layer.at" => "layerAt",
        "cli.chunk" => "noInput",
        "cli.fact" => "notInLine",
        "cli.finish" => "noEnd",
        "cli.given" => "noWords",
        "cli.leave" => "noEnd",
        "cli.put" => "writeLine",
        "cli.screen" => "noInput",
        "clock.sleep" => "sleep",
        "until_holds" => "untilHolds",
        "location.allowed" => "mayLocate",
        "location.measured" => "locateDevice",
        "next_turn" => "nextTurn",
        "clock.frame" => "frame",
        "random.float" => "randomFloat",
        "random.fresh" => "randomSecret",
        "http.exchange" => "send",
        "http.new_line" => "newAnswer",
        "http.open" => "openAnswer",
        "http.is_there" => "hasAnswer",
        "http.hear" => "hearAnswer",
        "http.left" => "leftOf",
        "http.hang_up" => "closeAnswer",
        "storage.get" => "getKept",
        "storage.set" => "setKept",
        "storage.remove" => "removeKept",
        "storage.changed" => "keptChanged",
        "files.read" => "readText",
        "files.read_bytes" => "readBytes",
        "files.write" | "files.write_bytes" => "writeFile",
        "files.remove" => "removeFile",
        "files.read_part" => "readPartOf",
        "files.append" => "appendFile",
        "files.entry" => "fileEntry",
        "files.entries" => "fileEntries",
        "files.alter" => "alterFiles",
        "files.differs" => "fileDiffers",
        "files.choose" => "openFiles",
        "files.pick" => "pickPlace",
        "notifications.request" => "askToNotify",
        "notifications.withdraw" => "withdrawNotice",
        "share.send" => "shareWith",
        "clipboard.read_text" => "readClipboard",
        "clipboard.write_text" => "writeClipboard",
        "camera.news" => "newsOfCamera",
        "camera.shoot" => "takePhoto",
        "camera.sight" => "cameraPicture",
        "camera.start" => "openCamera",
        "camera.stop" => "closeCamera",
        "still_picture" => "clearPicture",
        "tape.picture" => "pictureOfTape",
        "tape.has_volume" => "hasVolume",
        "tape.load" => "loadTape",
        // An element plays one thing, and the next one begins when it is over.
        "tape.follow" => "idle",
        "tape.run" => "runTape",
        "tape.move" => "moveTape",
        "tape.adjust" => "adjustTape",
        "tape.close" => "closeTape",
        "tape.news" => "newsOfTape",
        "tape.place" => "placeOfTape",
        "tape.begin" => "beginSound",
        "tape.hold" => "holdRecording",
        "tape.show" => "showTape",
        "tape.show_nothing" => "showNoTape",
        "microphone.open" => "openMicrophone",
        "microphone.close" => "closeMicrophone",
        "microphone.news" => "newsOfMicrophone",
        "tape.end" => "endSound",
        "tape.loudness" => "soundVolume",
        "clipboard.read_picture" => "readPicture",
        "clipboard.write_picture" => "writePicture",
        "vault.get" | "vault.set" | "vault.remove" => "noVault",
        "doorway.open" => "noDoor",
        "doorway.hear" => "noInput",
        "doorway.close" => "noEnd",
        "window.announce" => "sayText",
        "wire.open" => "openLine",
        "wire.receive" => "receiveLine",
        "wire.send" | "wire.send_bytes" => "sendLine",
        "wire.close" => "closeLine",
        "wire.online" => "online",
        "pad_port.next" => "nextPad",
        "pad_port.axes" => "padAxes",
        "pad_port.rumble" => "shakePad",
        "pad_port.type" => "typeForPad",
        "window.close" => "closeWindow",
        "window.closing" => "stayOpen",
        "window.keep_awake" => "keepAwake",
        "window.menu_choice" => "noMenus",
        "window.set_full_screen" => "fillScreen",
        "window.open_url" => "openUrl",
        "haptics.tap" => "tapDevice",
        "speech.utter" => "readAloud",
        "focus.clear" => "clearFocus",
        "system.language" => "language",
        _ => return None,
    })
}
