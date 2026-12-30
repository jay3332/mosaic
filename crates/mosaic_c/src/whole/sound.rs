//! What a program needs to be heard.

use mosaic_ir::visit::read::{Visitor, walk_expr, walk_program};
use mosaic_ir::{Const, Expr, ExprKind, FuncBody, FuncId, Program, StructId, Ty};

use crate::file::File;

/// The kinds of files that the library decodes itself, with its feature for each. The system decodes all others.
const KINDS: &[(&str, &str)] = &[
    ("flac", "flac"),
    ("mp3", "mp3"),
    ("ogg", "vorbis"),
    ("wav", "wav"),
];

/// Whatever else there is, and what has none of the usual endings.
const SYSTEM: &str = "system-sound";

/// The features of the library for the recordings of a program that hasn't been optimized: the decoders for the files that come with it, and all of
/// them if it has a recording from somewhere else.
pub(super) fn decoders(program: &Program) -> Vec<&'static str> {
    let is_media = |id: &StructId| {
        let def = &program.structs[*id];
        def.name.as_str() == "Media"
            && def
                .fields
                .first()
                .is_some_and(|f| f.name.as_str() == "address")
    };
    let mut all = Recordings {
        program,
        is_media: &is_media,
        kinds: Vec::new(),
    };
    walk_program(&mut all, program);
    let mut kinds = all.kinds;
    kinds.sort_unstable();
    kinds.dedup();
    kinds
}

struct Recordings<'a> {
    program: &'a Program,
    is_media: &'a dyn Fn(&StructId) -> bool,
    kinds: Vec<&'static str>,
}

impl Recordings<'_> {
    fn add(&mut self, address: &Expr) {
        match &address.kind {
            // Another one with a different title.
            ExprKind::Field(..) => {}
            ExprKind::Call(func, _, args) if self.is_file(*func) => {
                let [
                    Expr {
                        kind: ExprKind::Const(Const::Str(name)),
                        ..
                    },
                ] = &args[..]
                else {
                    return self.add_all();
                };
                let ending = name.as_str().rsplit('.').next().unwrap_or_default();
                let ending = ending.to_ascii_lowercase();
                let known = KINDS.iter().find(|(kind, _)| *kind == ending);
                self.kinds
                    .push(known.map_or(SYSTEM, |(_, feature)| feature));
                // Ogg can have something else than Vorbis inside.
                if ending == "ogg" {
                    self.kinds.push(SYSTEM);
                }
            }
            // What the microphone has given.
            ExprKind::Call(func, ..) if self.program.funcs[*func].name == "wave_address" => {
                self.kinds.push("wav");
            }
            _ => self.add_all(),
        }
    }

    fn add_all(&mut self) {
        self.kinds.extend(KINDS.iter().map(|(_, feature)| feature));
        self.kinds.push(SYSTEM);
    }

    fn is_file(&self, func: FuncId) -> bool {
        matches!(&self.program.funcs[func].body, FuncBody::Intrinsic(name) if name.as_str() == "asset_address")
    }
}

impl Visitor for Recordings<'_> {
    fn expr(&mut self, e: &Expr) {
        if let ExprKind::Struct(fields) = &e.kind
            && let Ty::Struct(id, _) = self.program.types.get(e.ty)
            && (self.is_media)(id)
            && let Some(address) = fields.first()
        {
            self.add(address);
        }
        walk_expr(self, e);
    }
}

/// The features for this C, which has `decoders` if it plays something at all.
pub(super) fn features(files: &[File], decoders: Vec<&'static str>) -> Vec<&'static str> {
    let plays = |file: &File| {
        ["mos_tape_load(", "mos_tape_begin("]
            .iter()
            .any(|call| file.text.contains(call))
    };
    let records = |file: &File| file.text.contains("mos_microphone_open(");
    let mut all = Vec::new();
    if files.iter().any(records) {
        all.push("microphone");
    }
    if files.iter().any(plays) {
        all.push("sound");
        all.extend(decoders);
    }
    all
}
