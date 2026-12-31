//! What a program needs to be heard, and for videos and the camera.

use mosaic_ir::visit::read::{Visitor, walk_expr, walk_program, walk_provided};
use mosaic_ir::{Const, Expr, ExprKind, FuncBody, FuncId, Program, Provided, StructId, Ty};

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
    recordings(program).0
}

/// Whether a program that hasn't been optimized can play something that doesn't come with it, for which it needs the network.
pub fn plays_from_elsewhere(program: &Program) -> bool {
    recordings(program).1
}

/// Whether its sound goes on while no window is visible: `Player(background: true)` or `Sounds(background: true)`, or something that decides it later.
pub fn plays_in_background(program: &Program) -> bool {
    struct Look<'a>(&'a Program, bool);
    impl Visitor for Look<'_> {
        fn provided(&mut self, provided: &Provided) {
            let comp = &self.0.comps[provided.comp];
            let is_sound = matches!(
                comp.name.as_str(),
                "player" | "Player" | "sounds" | "Sounds"
            );
            self.1 |= is_sound
                && provided.props.iter().any(|(cell, value)| {
                    let is_never = matches!(value.expr.kind, ExprKind::Const(Const::Bool(false)));
                    comp.cells[*cell].name.as_str() == "background" && !is_never
                });
            walk_provided(self, provided);
        }
    }
    let mut look = Look(program, false);
    walk_program(&mut look, program);
    look.1
}

fn recordings(program: &Program) -> (Vec<&'static str>, bool) {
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
        is_elsewhere: false,
    };
    walk_program(&mut all, program);
    let mut kinds = std::mem::take(&mut all.kinds);
    kinds.sort_unstable();
    kinds.dedup();
    (kinds, all.is_elsewhere)
}

struct Recordings<'a> {
    program: &'a Program,
    is_media: &'a dyn Fn(&StructId) -> bool,
    kinds: Vec<&'static str>,
    is_elsewhere: bool,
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
            // Data that the program has.
            ExprKind::Call(func, ..) if self.program.funcs[*func].name == "address_of" => {
                self.add_kinds();
            }
            _ => self.add_all(),
        }
    }

    fn add_all(&mut self) {
        self.is_elsewhere = true;
        self.add_kinds();
    }

    fn add_kinds(&mut self) {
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
    let calls = |call: &str| files.iter().any(|file| file.text.contains(call));
    let mut all = Vec::new();
    if calls("mos_camera_start(") {
        all.push("camera");
    }
    if calls("mos_microphone_open(") {
        all.push("microphone");
    }
    if ["mos_tape_load(", "mos_tape_begin("].into_iter().any(calls) {
        if calls("mos_tape_films") {
            all.push("picture");
        }
        all.push("sound");
        all.extend(decoders);
    }
    all
}

#[cfg(test)]
mod tests {
    use mosaic_base::Symbol;
    use mosaic_check::{Project, check};
    use mosaic_ir::Optimize;

    use crate::context::Options;
    use crate::target::Target;
    use crate::whole::translate_for;

    /// The parts of the library for a program with these views.
    fn parts(views: &str) -> Vec<&'static str> {
        let text = format!(
            "import std.media.{{CameraView, Media, PlayerBar, Video, player}}\n\
             import std.ui.{{Button}}\n\
             app Small {{ window Main(title: \"Small\") {{ Page() }} }}\n\
             component Page {{\n  consume player\n  Column {{\n    \
             Button(\"Play\", on click => player.play(Media.url(\"https://a.org/a.mp4\")))\n    {views}\n  }}\n}}\n"
        );
        let project = Project::single("small.mos", text);
        let checked = check(&project);
        assert!(!checked.diagnostics.iter().any(|d| d.is_error()));
        let target = Target::parse("x86_64-unknown-linux-gnu").expect("a target");
        let options = Options::release(target, Optimize::Balanced);
        let system = Some(Symbol::new("linux"));
        let made = translate_for(
            checked.program,
            project.sources(),
            &options,
            None,
            system,
            true,
        );
        let made = made.expect("C");
        let mut files = made.files.iter();
        let has_films = files.any(|file| file.text.contains(".films = mos_tape_films"));
        assert_eq!(made.sound.contains(&"picture"), has_films);
        made.sound
    }

    #[test]
    fn only_what_is_seen_has_pictures() {
        let has = |views: &str| {
            let parts = parts(views);
            ["sound", "picture", "camera"].map(|part| parts.contains(&part))
        };
        assert_eq!(has("PlayerBar()"), [true, false, false]);
        let shows = "Image(player.picture, label: \"The film\")";
        assert_eq!(has(shows), [true, true, false]);
        let whole = "Video(Media.url(\"https://a.org/b.mp4\"), label: \"A film\", captions: none)";
        assert_eq!(has(whole), [true, true, false]);
        assert_eq!(has("CameraView(label: \"You\")"), [true, false, true]);
    }
}
