//! From the IR to the [dialect](crate::dialect).
//!
//! [`Lower`] has what a whole shader has in common, and [`Body`](body::Body) is the function that is being translated. A function is translated for each combination of
//! list counts that it is called with, since types of shaders contain these.

mod body;
mod call;
mod expr;
mod ops;
mod pattern;
mod place;
mod stmt;

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use mosaic_base::{Diagnostic, IndexVec, Span, Symbol};
use mosaic_ir::{
    CompId, Dim, Expr, FuncBody, FuncId, GlobalId, IntTy, Local, LocalId, Program, Ty, TyId,
};

use crate::dialect::indented;
use crate::shape::{Shape, Shapes, plain};
use crate::{Function, Input, Language, Site, Source, branches, library};
use body::Body;
pub(crate) use expr::known_float;

/// Something that becomes a function.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum What {
    Func(FuncId),
    Global(GlobalId),
}

/// What a translated function depends on: the shapes of its arguments, and whether it is made for calls from outside, where that is something else.
type Key = (What, Vec<Shape>, bool);

/// What is known about the loops of a function, or of one round of a loop.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct Loops {
    /// How many rounds they take at most, all together. The greatest number if that isn't known.
    pub most: u32,
    /// Rounds that take place every time. All of them are added to the count at the start.
    pub always: u32,
    /// What can keep the next statement from being reached: every condition around it, and whatever may have ended all this before.
    pub doubts: u32,
    /// How many rounds there can have been since the count was last compared with the limit.
    pub unseen: u32,
    /// Whether how often one of them runs depends on something that is computed.
    pub vary: bool,
    /// Whether something leaves the loop around it early.
    pub left: bool,
}

/// A translated function.
#[derive(Debug)]
pub(super) struct Instance {
    pub name: String,
    pub params: Vec<Shape>,
    /// What it gives.
    pub ret: Shape,
    /// What the function in the shader gives: also the last value of a first parameter that it changes.
    pub whole: Shape,
    pub uses_run: bool,
    pub loops: Loops,
}

/// The code of a function or constant.
#[derive(Clone, Copy)]
struct Origin<'a> {
    name: Symbol,
    locals: &'a IndexVec<LocalId, Local>,
    body: &'a Expr,
    owner: Option<CompId>,
    changes_self: bool,
    is_constant: bool,
}

/// For everything that is computed and its inputs: more members of `mo_Run`, and functions such as `mo_behind`, both in the language.
pub(crate) type Sight<'a> = &'a dyn Fn(&str, &[Input]) -> [String; 2];

/// Something can't be on a graphics card. `what` names it, and `why` is a sentence.
pub(crate) fn unsupported(span: Span, what: &str, why: &str) -> Diagnostic {
    let message = format!("{what} can't be used on a graphics card");
    Diagnostic::error("gpu.unsupported", span, message).note(why)
}

pub(crate) struct Lower<'a> {
    pub(super) program: &'a Program,
    pub(super) shapes: Shapes,
    pub(crate) problems: Vec<Diagnostic>,
    reported: HashSet<(Span, String)>,
    /// Nothing while it is being made, or if it can't be.
    made: HashMap<Key, Option<Rc<Instance>>>,
    /// Functions around the one being translated, and where each calls the next one.
    pub(super) active: Vec<(What, Span)>,
    functions: String,
    /// Functions that compare structures.
    pub(super) ops: String,
    pub(super) ops_made: HashSet<String>,
    pub(crate) sites: Vec<Site>,
    inputs: Vec<(Source, String, Shape)>,
    /// Whether there can be something behind, and pictures.
    has_sight: bool,
    /// Whether parameters of what is called from outside can be lists of any length.
    pub(crate) has_buffers: bool,
    /// Whether helpers can be CUDA's own, and more functions those of the card.
    pub(crate) has_own: bool,
    /// Whether a compiler reads it that loses products: see `Body::factors`.
    pub(crate) hides_factors: bool,
    /// Whether a variable with a list in it changes.
    pub(super) lists_change: bool,
    /// Whether loops are counted.
    pub(crate) counts: bool,
    /// How many rounds the loops of anything that is called from outside can take. The greatest number if that isn't known.
    pub(crate) most: u32,
}

impl<'a> Lower<'a> {
    pub fn new(program: &'a Program, has_sight: bool) -> Self {
        Self {
            has_sight,
            has_buffers: false,
            has_own: false,
            hides_factors: false,
            lists_change: false,
            counts: false,
            most: 0,
            program,
            shapes: Shapes::default(),
            problems: Vec::new(),
            reported: HashSet::new(),
            made: HashMap::new(),
            active: Vec::new(),
            functions: String::new(),
            ops: String::new(),
            ops_made: HashSet::new(),
            sites: Vec::new(),
            inputs: Vec::new(),
        }
    }

    /// Reports that something can't be on a graphics card. `what` names it, and `why` is a sentence.
    pub(super) fn problem(&mut self, span: Span, what: &str, why: &str) {
        let mut diagnostic = unsupported(span, what, why);
        if !self.reported.insert((span, diagnostic.message.to_string())) {
            return;
        }
        for (_, call) in self.active.iter().skip(1).rev() {
            if *call != span {
                diagnostic = diagnostic.label(*call, "called from here");
            }
        }
        self.problems.push(diagnostic);
    }

    /// The shape of every value of a type, or an error if it has none.
    pub(super) fn shape(&mut self, ty: TyId, span: Span) -> Shape {
        self.shape_inside(ty, span, &mut Vec::new())
    }

    fn shape_inside(&mut self, ty: TyId, span: Span, around: &mut Vec<TyId>) -> Shape {
        const SMALL: &str = "It has integers with at most 32 bits.";
        let program = self.program;
        let (what, why) = match program.types.get(ty) {
            Ty::Error => return Shape::Error,
            Ty::Never => return Shape::Never,
            Ty::Void => return Shape::Void,
            Ty::Bool => return Shape::Bool,
            Ty::Color => return Shape::Color,
            Ty::Int(IntTy::I64) => ("`int64`", SMALL),
            Ty::Int(IntTy::U64) => ("`uint64`", SMALL),
            Ty::Int(int) => return Shape::Int(*int),
            Ty::Dim(Dim::Bytes) => (
                "`ByteSize`",
                "It is a number with 64 bits, and a graphics card has 32.",
            ),
            Ty::Float | Ty::Float32 | Ty::Dim(_) => return Shape::Float,
            Ty::Refined(id) => return self.shape_inside(program.refined[*id].base, span, around),
            Ty::Tuple(parts) => {
                let parts: Vec<_> = parts
                    .iter()
                    .map(|part| self.shape_inside(*part, span, around))
                    .collect();
                if parts.iter().any(|part| self.is_no_part(*part, span)) {
                    return Shape::Error;
                }
                return self.shapes.tuple(parts);
            }
            Ty::Struct(id, _) => {
                if around.contains(&ty) {
                    self.problem(
                        span,
                        &format!("`{}`", program.structs[*id].name),
                        "It contains itself, so its size isn't known.",
                    );
                    return Shape::Error;
                }
                around.push(ty);
                let strukt = &program.structs[*id];
                let fields: Vec<_> = strukt
                    .fields
                    .iter()
                    .map(|f| (f.name.as_str(), self.shape_inside(f.ty, span, around)))
                    .collect();
                around.pop();
                if fields
                    .iter()
                    .any(|(_, shape)| self.is_no_part(*shape, span))
                {
                    return Shape::Error;
                }
                return self.shapes.strukt(*id, strukt.name.as_str(), fields);
            }
            Ty::Enum(id, _) => {
                let decl = &program.enums[*id];
                if decl.cases.iter().all(|case| case.payload.is_empty()) {
                    return Shape::Case;
                }
                self.problem(
                    span,
                    &format!("the enum `{}`", decl.name),
                    "Its cases hold values. Enums whose cases hold nothing can be used.",
                );
                return Shape::Error;
            }
            Ty::List(_) => (
                "a list of unknown length",
                "It has no memory that grows. A list can be used where its number of items is known when the program is built, as in `[0.25, 0.5, 0.25]`.",
            ),
            Ty::Optional(_) => (
                "an optional",
                "Shaders have numbers, `bool`, `Color`, structs and tuples of these, and lists of a fixed length.",
            ),
            Ty::Str | Ty::Char => (
                "text",
                "It has no memory for texts, and nothing that could show them.",
            ),
            Ty::Map(..) => ("a `Map`", "It has no memory that grows."),
            Ty::Set(_) => ("a `Set`", "It has no memory that grows."),
            Ty::Func { .. } => (
                "a function value",
                "Every call has to be known when the program is built.",
            ),
            Ty::Task(_) => ("a task", "It can't wait for anything."),
            Ty::View => ("a `View`", "Views belong to the processor."),
            Ty::Service(..) => ("a service", "It can only compute."),
            Ty::Opaque(id) if program.opaques[*id].name.as_str() == "Layer" => {
                if self.has_sight {
                    return Shape::Layer;
                }
                ("`Layer`", "Only an effect has something behind it.")
            }
            Ty::Opaque(id) if program.opaques[*id].name.as_str() == "image" => {
                if self.has_sight {
                    return Shape::Picture;
                }
                ("a picture", "Only `pixel` can read one.")
            }
            Ty::Opaque(id) => {
                let what = format!("`{}`", program.opaques[*id].name);
                self.problem(span, &what, "Only the processor can use it.");
                return Shape::Error;
            }
            Ty::Rendered(_)
            | Ty::ScenePart
            | Ty::ViewRef
            | Ty::StateRef(_)
            | Ty::TransitionRef(_)
            | Ty::Param(..)
            | Ty::SelfTy
            | Ty::Infer(_) => ("this type", "It isn't part of finished programs."),
        };
        self.problem(span, what, why);
        Shape::Error
    }

    /// Whether something with this part can't be made.
    pub(super) fn is_no_part(&mut self, shape: Shape, span: Span) -> bool {
        if matches!(shape, Shape::Void | Shape::Never) {
            self.problem(
                span,
                "a part without a value",
                "Every part of a value needs a size.",
            );
        }
        matches!(shape, Shape::Error | Shape::Void | Shape::Never)
    }

    fn origin(&self, what: What) -> Option<Origin<'a>> {
        match what {
            What::Global(id) => {
                let global = &self.program.globals[id];
                Some(Origin {
                    name: global.name,
                    locals: &global.value.locals,
                    body: &global.value.expr,
                    owner: None,
                    changes_self: false,
                    is_constant: true,
                })
            }
            What::Func(id) => {
                let func = &self.program.funcs[id];
                match &func.body {
                    FuncBody::Expr(body) => Some(Origin {
                        name: func.name,
                        locals: &func.locals,
                        body,
                        owner: func.owner.map(|(comp, _)| comp),
                        changes_self: func.inout_self,
                        is_constant: false,
                    }),
                    _ => None,
                }
            }
        }
    }

    /// Translates a function for arguments of these shapes, unless that has been done.
    pub(super) fn instance(
        &mut self,
        what: What,
        params: Vec<Shape>,
        span: Span,
    ) -> Option<Rc<Instance>> {
        if params.contains(&Shape::Error) {
            return None;
        }
        // Whatever the lists are, it doesn't end.
        if self.active.iter().any(|(active, _)| *active == what) {
            let name = self.origin(what)?.name;
            self.problem(
                span,
                &format!("a call of `{name}` inside of itself"),
                "It has no room to remember calls that aren't finished. A loop may do the same.",
            );
            return None;
        }
        // Only what is called from outside gets its arguments as they were read, and only its loops can be too many for the first time.
        let is_entry = self.active.is_empty();
        let (gets_data, counts) = (self.hides_factors && is_entry, self.counts && is_entry);
        let key = (what, params, gets_data || counts);
        if let Some(made) = self.made.get(&key) {
            return made.clone();
        }
        let origin = self.origin(what)?;
        self.active.push((what, span));
        let params = key.1.clone();
        let number = self.made.len();
        self.made.insert(key.clone(), None);
        let mut body = Body::new(self, origin.locals, origin.owner);
        body.is_entry = counts;
        let made = body.function(origin, params, number, gets_data);
        self.active.pop();
        let made = made.map(|(instance, text)| {
            self.functions += &text;
            Rc::new(instance)
        });
        self.made.insert(key, made.clone());
        made
    }

    /// Translates a function that is called from outside.
    pub fn entry(&mut self, func: FuncId) -> Option<Function> {
        let decl = &self.program.funcs[func];
        let func = match decl.body {
            FuncBody::Kernel(kernel) => self.program.kernels[kernel].reference,
            _ => func,
        };
        let decl = &self.program.funcs[func];
        // Calls aren't labels here.
        self.active.clear();
        if !Body::can_call(self, func, decl.span) {
            return None;
        }
        let params: Vec<_> = decl.locals.raw[..decl.params as usize]
            .iter()
            .map(|local| {
                let span = if local.span == Span::default() {
                    decl.span
                } else {
                    local.span
                };
                match self.program.types.get(local.ty) {
                    Ty::List(item) if self.has_buffers => {
                        let item = self.shape(*item, span);
                        if self.is_no_part(item, span) {
                            return Shape::Error;
                        }
                        self.shapes.buffer(item)
                    }
                    _ => self.shape(local.ty, span),
                }
            })
            .collect();
        let Some(instance) = self.instance(What::Func(func), params, decl.span) else {
            if self.problems.is_empty() {
                self.problem(
                    decl.span,
                    &format!("`{}`", decl.name),
                    "It isn't what the checker makes.",
                );
            }
            return None;
        };
        self.most = self.most.max(instance.loops.most);
        Some(Function {
            name: instance.name.clone(),
            takes_run: instance.uses_run,
            params: instance
                .params
                .iter()
                .map(|s| self.shapes.public(*s))
                .collect(),
            result: self.shapes.public(instance.whole),
        })
    }

    /// The member of `run` for something that isn't an argument.
    pub(super) fn input(&mut self, source: Source, span: Span) -> (String, Shape) {
        if let Some((_, name, shape)) = self.inputs.iter().find(|(s, ..)| *s == source) {
            return (name.clone(), *shape);
        }
        let (name, ty) = match source {
            Source::Cell(comp, cell) => {
                let cell = &self.program.comps[comp].cells[cell];
                (cell.name, cell.ty)
            }
            Source::Token(token) => {
                let token = &self.program.tokens[token];
                (token.name, token.ty)
            }
        };
        let shape = self.shape(ty, span);
        let name = format!("{}_i{}", plain(name.as_str()), self.inputs.len());
        if shape != Shape::Error {
            self.inputs.push((source, name.clone(), shape));
        }
        (name, shape)
    }

    pub fn inputs(&self) -> Vec<Input> {
        self.inputs
            .iter()
            .map(|(source, name, shape)| Input {
                name: name.clone(),
                ty: self.shapes.public(*shape),
                source: *source,
            })
            .collect()
    }

    /// The function that reads an item of a list in the memory of the card.
    fn reader(&self, number: usize, language: Language) -> String {
        let item = self.shapes.buffers[number];
        let ty = self.shapes.public(item);
        let run = if language.passes_run() { "run." } else { "" };
        let mut words = 0;
        let value = crate::kernel::get(&ty, &mut || {
            words += 1;
            format!("{run}mo_w{number}[at + {}u]", words - 1)
        });
        format!(
            "{} mo_item_{number}(RUN, int i, uint site) {{\nif ((i < 0) || (uint(i) >= run.mo_n{number})) {{\nmo_stop(RUN, site + 5u);\nreturn {};\n}}\nuint at = uint(i) * {words}u;\nreturn {value};\n}}\n",
            self.shapes.name(item),
            self.shapes.zero(item)
        )
    }

    /// Everything, in a language. Loops may take so many rounds together.
    ///
    /// `sight` gives what the functions need that see what is behind, or pictures.
    pub fn text(&self, language: Language, rounds: u32, sight: Option<Sight>) -> String {
        let buffers = 0..self.shapes.buffers.len();
        let readers: String = buffers.map(|n| self.reader(n, language)).collect();
        let mut functions = self.shapes.makers() + &readers + &self.ops + &self.functions;
        let apart = language == Language::Glsl && self.lists_change;
        if !apart {
            functions = without_apart(&functions);
        }
        let mut types = self.shapes.types(apart) + "struct mo_Run {\nuint stop;\nuint rounds;\n";
        for (_, name, shape) in &self.inputs {
            types += &format!("{} {name};\n", self.shapes.name(*shape));
        }
        for number in 0..self.shapes.buffers.len() {
            types += &format!("uint mo_n{number};\n");
        }
        let types = types + "};\n";
        let mut rest = library::needed(&functions, language, rounds, self.has_own) + &functions;
        if language == Language::Glsl && functions.contains("mo_zero()") {
            // Who gives the text to Vulkan defines it before.
            rest.insert_str(0, "#ifndef mo_zero\n#define mo_zero() 0u\n#endif\n");
        }
        if language.can_mix_up() {
            rest = branches::keep(&rest, &types);
        }
        let spell = |text: &str| language.spell(&indented(text));
        let sight = match sight {
            Some(sight) => sight(&rest, &self.inputs()),
            None => Default::default(),
        };
        // The last structure is that of `run`, where the rest of its members go before the end.
        let types = spell(&types);
        let (types, end) = types.split_at(types.rfind('}').expect("it is there"));
        let buffers = 0..self.shapes.buffers.len();
        let buffers: String = match language {
            Language::Metal => buffers
                .map(|number| format!("  device const uint* mo_w{number};\n"))
                .collect(),
            Language::Cuda => buffers
                .map(|number| format!("  const uint* mo_w{number};\n"))
                .collect(),
            _ => String::new(),
        };
        let own = if self.has_own {
            library::own(&rest)
        } else {
            String::new()
        };
        [
            language.head(),
            types,
            &sight[0],
            &buffers,
            end,
            language.run(),
            &own,
            &sight[1],
            &spell(&rest),
        ]
        .concat()
    }
}

/// Takes `mo_apart(…)` away. What was inside has no parentheses.
fn without_apart(text: &str) -> String {
    let mut parts = text.split("mo_apart(");
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |out, part| out + &part.replacen(')', "", 1))
}
