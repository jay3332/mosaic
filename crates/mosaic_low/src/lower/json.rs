//! JSON: what the core has to know about a type to write and to read it, as data. How values look is described in chapter 4 of the
//! specification.

use mosaic_base::Symbol;
use mosaic_c::types::layout::Repr;
use mosaic_ir::json::JsonForm;
use mosaic_ir::{IntTy, RefinedId, Ty as IrTy, TyId};

use super::constant::Bytes;
use super::fun::{Dest, Fun, Val};
use super::{Low, Made, Res};
use crate::core::Core;
use crate::form::{Arg, Binary, Callee, DataId, Name, Num, Place};
use crate::layout::{Part, Parts};

/// The kinds of `mosc_json`. `direct.c` has the same.
#[derive(Clone, Copy)]
enum What {
    Bool,
    /// With the position in [`INTS`].
    Int,
    F32,
    F64,
    Str,
    Char,
    Color,
    /// An enum without payloads.
    Case,
    /// An optional whose `none` is a number of its own.
    NoNumber,
    /// One whose `none` is null, without and with a box.
    NoPointer,
    NoBox,
    /// One with a `bool`.
    NoValue,
    List,
    Set,
    Map,
    Struct,
    Tuple,
    Enum,
    Refined,
    /// `Json`, whose case is the kind of value that is there.
    Any,
    /// Structs that are texts.
    Instant,
    Date,
    Time,
}

const INTS: [IntTy; 8] = [
    IntTy::I8,
    IntTy::I16,
    IntTy::I32,
    IntTy::I64,
    IntTy::U8,
    IntTy::U16,
    IntTy::U32,
    IntTy::U64,
];

/// The size of a `mosc_json`, of a `mosc_json_part`, of a `mosc_json_object` and of a `mos_json_case`.
const TYPE: u32 = 72;
const PART: u32 = 32;
const OBJECT: u32 = 24;
const CASE: u32 = 16;

/// A part of an object.
struct Entry {
    name: Option<Symbol>,
    part: Part,
    /// What writes its default, if it has one.
    default: Option<Made>,
    /// It isn't written when it is `none`.
    leaves_out: bool,
}
type Object = Vec<Entry>;

impl Low<'_> {
    /// Whether the core can write and read a type.
    fn knows_json(&self, ty: TyId) -> bool {
        let is_odd = |repr: &Repr| match repr {
            Repr::Case { wide } | Repr::OptCase { wide } => *wide,
            Repr::Enum(id) => self.types.tag(*id) != Num::I8,
            // The core reads only entries whose names are known.
            Repr::Struct(id) => self.cx.json_forms.is_rest(*id),
            Repr::Unit | Repr::Nothing | Repr::Fn { .. } => true,
            _ => false,
        };
        !self.contains(ty, &is_odd)
    }

    fn json_form(&self, ty: TyId) -> JsonForm {
        let ty = self.cx.program.types.get(self.cx.layouts.base(ty));
        self.cx.json_forms.form(ty)
    }

    /// The `mosc_json` of a type.
    fn json(&mut self, ty: TyId) -> DataId {
        if let Some(id) = self.jsons.get(&ty) {
            return *id;
        }
        let name = format!("{}.json", self.cx.layouts.name(ty));
        // It can need itself, so it is there before what is in it.
        let id = self.add_data(&name, 8, Bytes::of(TYPE), false);
        self.jsons.insert(ty, id);
        let mut data = Bytes::of(TYPE);
        let (what, of) = if let IrTy::Refined(refined) = *self.cx.program.types.get(ty) {
            (What::Refined, Some(self.json_refined(&mut data, refined)))
        } else {
            let plain = |what| (what, None);
            match self.types.repr(ty) {
                Repr::Bool => plain(What::Bool),
                Repr::Int(int) => {
                    let i = INTS.iter().position(|known| known == int);
                    let i = i.expect("all are there");
                    data.u32(4, i as u32);
                    plain(What::Int)
                }
                Repr::F32 => plain(What::F32),
                Repr::F64 => plain(What::F64),
                Repr::Str => plain(What::Str),
                Repr::Char => plain(What::Char),
                Repr::Color => plain(What::Color),
                Repr::Case { .. } => {
                    let IrTy::Enum(id, _) = *self.cx.program.types.get(ty) else {
                        unreachable!("only enums have cases")
                    };
                    let names = self.cx.program.enums[id].cases.iter().map(|c| c.name);
                    let names: Vec<_> = names.collect();
                    data.u32(4, names.len() as u32);
                    data.address(48, Name::Data(self.c_texts(&names)));
                    plain(What::Case)
                }
                Repr::OptBool | Repr::OptCase { .. } => {
                    let IrTy::Optional(of) = *self.cx.program.types.get(ty) else {
                        unreachable!("an optional")
                    };
                    data.u32(8, self.none(ty) as u32);
                    (What::NoNumber, Some(of))
                }
                Repr::OptPointer(of) => (What::NoPointer, Some(*of)),
                Repr::OptBox(of) => {
                    let (at, size) = self.types.boxed(*of);
                    data.u32(8, at);
                    data.u32(12, size);
                    (What::NoBox, Some(*of))
                }
                Repr::Opt(of) => {
                    data.u32(8, self.types.size(*of).0);
                    (What::NoValue, Some(*of))
                }
                Repr::List(of) => {
                    data.u32(12, self.types.size(*of).0);
                    data.address(64, Name::Data(self.kind(*of)));
                    (What::List, Some(*of))
                }
                Repr::Set(of) => {
                    data.address(64, Name::Data(self.map_kind(ty)));
                    (What::Set, Some(*of))
                }
                Repr::Map(k, v) => {
                    data.address(24, Name::Data(self.json(*v)));
                    data.address(64, Name::Data(self.map_kind(ty)));
                    (What::Map, Some(*k))
                }
                Repr::Struct(id) => {
                    let Parts::All(parts) = self.types.parts(ty) else {
                        unreachable!("a struct")
                    };
                    let fields = self.cx.program.structs[*id].fields.iter().enumerate();
                    let fields = fields.zip(parts).map(|((i, f), part)| Entry {
                        name: Some(f.name),
                        part,
                        default: f.default.as_ref().map(|_| Made::Default(*id, i as u32)),
                        leaves_out: self.cx.json_forms.leaves_out_none(self.cx.program, f),
                    });
                    let fields = vec![fields.collect()];
                    let objects = self.json_objects(fields);
                    data.address(56, Name::Data(objects));
                    plain(match self.json_form(ty) {
                        JsonForm::Instant => What::Instant,
                        JsonForm::Date => What::Date,
                        JsonForm::Time => What::Time,
                        JsonForm::Any | JsonForm::Parts => What::Struct,
                        JsonForm::Rest => unreachable!("`knows_json` was asked"),
                    })
                }
                Repr::Tuple(_) => {
                    let Parts::All(parts) = self.types.parts(ty) else {
                        unreachable!("a tuple")
                    };
                    let parts = parts.into_iter().map(|part| Entry {
                        name: None,
                        part,
                        default: None,
                        leaves_out: false,
                    });
                    let objects = self.json_objects(vec![parts.collect()]);
                    data.address(56, Name::Data(objects));
                    plain(What::Tuple)
                }
                Repr::Enum(id) => {
                    let Parts::Cases(_, parts) = self.types.parts(ty) else {
                        unreachable!("an enum")
                    };
                    let cases = &self.cx.program.enums[*id].cases;
                    let mut heads = Bytes::of(CASE * cases.len() as u32);
                    let mut objects = Vec::new();
                    for (i, (case, parts)) in cases.iter().zip(parts).enumerate() {
                        let at = CASE * i as u32;
                        heads.address(at, Name::Data(self.c_text(case.name.as_str())));
                        heads.at(at + 8, &[u8::from(!parts.is_empty())]);
                        let payload = case.payload.iter().zip(parts).enumerate();
                        let payload = payload.map(|(p, ((name, _), part))| Entry {
                            name: *name,
                            part,
                            default: (case.default_of(p))
                                .map(|_| Made::PartDefault(*id, i as u32, p as u32)),
                            leaves_out: false,
                        });
                        objects.push(payload.collect());
                    }
                    data.u32(4, cases.len() as u32);
                    data.address(
                        48,
                        Name::Data(self.add_data(&format!("{name}.cases"), 8, heads, false)),
                    );
                    data.address(56, Name::Data(self.json_objects(objects)));
                    plain(if self.json_form(ty) == JsonForm::Any {
                        What::Any
                    } else {
                        What::Enum
                    })
                }
                _ => unreachable!("`knows_json` was asked"),
            }
        };
        data.u32(0, what as u32);
        if let Some(of) = of {
            data.address(16, Name::Data(self.json(of)));
        }
        if self.types.counted(ty) {
            data.address(32, Name::Func(self.make(Made::Drop(ty))));
        }
        self.fill_data(id, data);
        id
    }

    /// The condition and the name of a refinement type. Gives the type below it.
    fn json_refined(&mut self, data: &mut Bytes, id: RefinedId) -> TyId {
        let refined = &self.cx.program.refined[id];
        let func = self.target(refined.condition);
        let base = self.cx.layouts.base(refined.base);
        data.address(40, Name::Func(self.make(Made::Condition(func, base))));
        data.address(48, Name::Data(self.c_text(refined.name.as_str())));
        refined.base
    }

    /// Several texts for C in a row.
    fn c_texts(&mut self, texts: &[Symbol]) -> DataId {
        let mut data = Bytes::of(8 * texts.len() as u32);
        for (i, text) in texts.iter().enumerate() {
            data.address(8 * i as u32, Name::Data(self.c_text(text.as_str())));
        }
        self.add_data("names", 8, data, false)
    }

    /// Several `mosc_json_object` in a row.
    fn json_objects(&mut self, objects: Vec<Object>) -> DataId {
        let mut data = Bytes::of(OBJECT * objects.len() as u32);
        for (i, parts) in objects.into_iter().enumerate() {
            let at = OBJECT * i as u32;
            data.u32(at + 16, parts.len() as u32);
            let is_alone = matches!(parts.as_slice(), [Entry { name: None, .. }]);
            data.at(at + 20, &[u8::from(is_alone)]);
            if parts.is_empty() {
                continue;
            }
            let names = parts.iter().enumerate();
            let names =
                names.map(|(i, entry)| entry.name.unwrap_or_else(|| Symbol::new(&i.to_string())));
            let names: Vec<_> = names.collect();
            data.address(at, Name::Data(self.c_texts(&names)));
            let mut all = Bytes::of(PART * parts.len() as u32);
            for (i, entry) in parts.into_iter().enumerate() {
                let (at, part) = (PART * i as u32, entry.part);
                all.address(at, Name::Data(self.json(part.ty)));
                if let Some(default) = entry.default {
                    all.address(at + 8, Name::Func(self.make(default)));
                }
                all.u32(at + 16, part.at);
                if part.boxed {
                    let (value_at, size) = self.types.boxed(part.ty);
                    all.u32(at + 20, size);
                    all.u32(at + 24, value_at);
                }
                all.u32(at + 28, u32::from(entry.leaves_out));
            }
            data.address(at + 8, Name::Data(self.add_data("parts", 8, all, false)));
        }
        self.add_data("objects", 8, data, false)
    }
}

impl<'p> Fun<'_, 'p> {
    /// A value as text in JSON. `how` is whether it is pretty, and how names are written.
    pub fn encode(&mut self, val: Val, ty: TyId, how: [Arg; 2], result: TyId) -> Res<Val> {
        if !self.low.knows_json(ty) {
            return self.missing("JSON of this type");
        }
        let value = self.pointer(val, ty);
        let args = vec![value, Self::data(self.low.json(ty)), how[0], how[1]];
        Ok(self.called(Callee::Core(Core::mosc_json_encode), args, result))
    }

    /// A `Result` with what a text in JSON says, or with a `JsonError`. `names` is how names are written in it.
    pub fn decode(&mut self, text: Val, names: Arg, ty: TyId) -> Res<Val> {
        let Parts::Cases(tag, cases) = self.low.types.parts(ty) else {
            return self.missing("this `Result`");
        };
        let (value, error) = (cases[0][0], cases[1][0]);
        if value.boxed || !self.low.knows_json(value.ty) {
            return self.missing("JSON of this type");
        }
        let text = self.lent_arg(text);
        let kind = Self::data(self.low.json(value.ty));
        let piece = self.piece(ty);
        let place = Place::new(Arg::Var(piece), 0);
        let [value, error] = [value, error].map(|part| self.address(place.plus(part.at)));
        let is_ok = self.ask(
            Core::mosc_json_decode,
            vec![text, kind, names, value, error],
        );
        let case = self.binary(Binary::Xor, Num::I8, is_ok, Arg::Int(1));
        self.store(tag, place, case);
        self.full(piece);
        Ok(self.fresh(piece))
    }

    /// Writes the default of a field or of a part of a case, or a computed value, to an address.
    pub fn make_default(&mut self, made: Made) -> Res<()> {
        let code = self.low.default_of(made);
        let [place] = self.addresses();
        self.locals = Some(&code.locals);
        self.go_to(code.expr.span);
        self.scoped(|f| f.eval_to(&code.expr, Dest::Place(Place::new(place, 0))))?;
        if !self.is_dead {
            self.give_back(None)?;
        }
        Ok(())
    }
}
