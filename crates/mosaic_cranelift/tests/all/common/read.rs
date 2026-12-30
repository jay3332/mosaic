//! Writes values that machine code made in the same way as `show.rs` writes those of the interpreter.

use std::fmt::Write;

use mosaic_c::types::layout::Repr;
use mosaic_ir::const_intrinsics::float_to_string;
use mosaic_ir::{IntTy, TyId};
use mosaic_low::form::Num;
use mosaic_low::layout::{Part, Parts, Types};

/// The text of the value at an address.
///
/// # Safety
/// There has to be a value of that type.
pub unsafe fn read(types: &Types, ty: TyId, at: *const u8) -> String {
    let mut reader = Reader {
        types,
        out: String::new(),
    };
    // SAFETY: as the caller says.
    unsafe { reader.put(ty, at) };
    reader.out
}

struct Reader<'a> {
    types: &'a Types<'a>,
    out: String,
}

/// Reads a number.
///
/// # Safety
/// It has to be there.
unsafe fn at<T: Copy>(address: *const u8, offset: u32) -> T {
    // SAFETY: as the caller says.
    unsafe { address.add(offset as usize).cast::<T>().read_unaligned() }
}

impl Reader<'_> {
    fn say(&mut self, what: impl std::fmt::Display) {
        _ = write!(self.out, "{what}");
    }

    fn float(&mut self, x: f64) {
        if x == 0.0 && x.is_sign_negative() {
            self.say("-0");
        } else {
            self.say(float_to_string(x));
        }
    }

    unsafe fn text(&mut self, text: *const u8) {
        // SAFETY: a text has its length and then its bytes.
        let bytes =
            unsafe { std::slice::from_raw_parts(text.add(12), at::<u32>(text, 4) as usize) };
        self.say(format_args!("\"{}\"", String::from_utf8_lossy(bytes)));
    }

    unsafe fn part(&mut self, part: &Part, value: *const u8) {
        // SAFETY: as the caller says.
        unsafe {
            if part.boxed {
                let block: *const u8 = at(value, part.at);
                self.put(part.ty, block.add(self.types.boxed(part.ty).0 as usize));
            } else {
                self.put(part.ty, value.add(part.at as usize));
            }
        }
    }

    unsafe fn put(&mut self, ty: TyId, value: *const u8) {
        // SAFETY: the types say what is where, as for the machine code.
        unsafe {
            match self.types.repr(ty) {
                Repr::Unit | Repr::Nothing => self.say('_'),
                Repr::Bool => self.say(at::<u8>(value, 0) != 0),
                Repr::Int(int) => match int {
                    IntTy::I8 => self.say(at::<i8>(value, 0)),
                    IntTy::I16 => self.say(at::<i16>(value, 0)),
                    IntTy::I32 => self.say(at::<i32>(value, 0)),
                    IntTy::I64 => self.say(at::<i64>(value, 0)),
                    IntTy::U8 => self.say(at::<u8>(value, 0)),
                    IntTy::U16 => self.say(at::<u16>(value, 0)),
                    IntTy::U32 => self.say(at::<u32>(value, 0)),
                    IntTy::U64 => self.say(at::<u64>(value, 0)),
                },
                Repr::F32 => self.float(at::<f32>(value, 0).into()),
                Repr::F64 => self.float(at(value, 0)),
                Repr::Char | Repr::Color => {
                    let x: u32 = at(value, 0);
                    self.say(format_args!("#{x}"));
                }
                Repr::Case { wide } => {
                    let case: u32 = if *wide {
                        at::<u16>(value, 0).into()
                    } else {
                        at::<u8>(value, 0).into()
                    };
                    self.say(case);
                }
                Repr::OptBool => match at::<u8>(value, 0) {
                    2 => self.say('~'),
                    x => self.say(format_args!("!{}", x != 0)),
                },
                Repr::OptCase { wide } => {
                    let (case, none): (u32, u32) = if *wide {
                        (at::<u16>(value, 0).into(), 0xffff)
                    } else {
                        (at::<u8>(value, 0).into(), 0xff)
                    };
                    if case == none {
                        self.say('~');
                    } else {
                        self.say(format_args!("!{case}"));
                    }
                }
                Repr::OptPointer(of) | Repr::OptBox(of) => {
                    let block: *const u8 = at(value, 0);
                    if block.is_null() {
                        return self.say('~');
                    }
                    self.say('!');
                    if matches!(self.types.repr(ty), Repr::OptPointer(_)) {
                        self.put(*of, value);
                    } else {
                        self.put(*of, block.add(self.types.boxed(*of).0 as usize));
                    }
                }
                Repr::Str => self.text(at(value, 0)),
                Repr::List(of) => {
                    let list: *const u8 = at(value, 0);
                    self.say('[');
                    for i in 0..at::<u32>(list, 4) {
                        self.put(*of, list.add(16 + (i * self.types.size(*of).0) as usize));
                        self.say(',');
                    }
                    self.say(']');
                }
                Repr::Map(k, v) => self.entries(at(value, 0), *k, Some(*v)),
                Repr::Set(k) => self.entries(at(value, 0), *k, None),
                Repr::Struct(_) | Repr::Tuple(_) | Repr::Opt(_) | Repr::Enum(_) => {
                    self.parts(ty, value)
                }
                _ => self.say('?'),
            }
        }
    }

    unsafe fn parts(&mut self, ty: TyId, value: *const u8) {
        // SAFETY: as above.
        unsafe {
            match self.types.parts(ty) {
                Parts::All(parts) => {
                    self.say('(');
                    for part in &parts {
                        self.part(part, value);
                        self.say(',');
                    }
                    self.say(')');
                }
                Parts::If(part, has) if at::<u8>(value, has) != 0 => {
                    self.say('!');
                    self.part(&part, value);
                }
                Parts::If(..) => self.say('~'),
                Parts::Cases(tag, cases) => {
                    let case: usize = if tag == Num::I16 {
                        at::<u16>(value, 0).into()
                    } else {
                        at::<u8>(value, 0).into()
                    };
                    self.say(format_args!(".{case}"));
                    for part in &cases[case] {
                        self.say('(');
                        self.part(part, value);
                        self.say(')');
                    }
                }
            }
        }
    }

    unsafe fn entries(&mut self, map: *const u8, key: TyId, value: Option<TyId>) {
        let (key_at, value_at, size) = self.types.entry(key, value);
        self.say('{');
        // SAFETY: as above.
        unsafe {
            for i in 0..at::<u32>(map, 8) {
                let entry = map.add((24 + i * size) as usize);
                if at::<u32>(entry, 0) == 0 {
                    continue;
                }
                self.put(key, entry.add(key_at as usize));
                if let Some(value) = value {
                    self.say(':');
                    self.put(value, entry.add(value_at as usize));
                }
                self.say(',');
            }
        }
        self.say('}');
    }
}
