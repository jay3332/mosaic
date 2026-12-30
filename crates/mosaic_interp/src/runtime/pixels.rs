//! Drawings with a function `pixel`: what the scene gets for them, and running the function where there is no graphics card.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use mosaic_ir::{BlockId, FuncId, TokenId};
use mosaic_paint::{Backdrop, Color, Point};
use mosaic_scene::{PixelFunction, Pixels, ShaderTexts, Size};
use mosaic_shader::{Number, OnStop, Pixel, Source, Type};

use super::{Options, Runtime, Warning};
use crate::code::Chunk;
use crate::context::Outside;
use crate::instance::{GIVEN, Inst, Level, Scope};
use crate::platform::Memory;
use crate::value::{Handle, Image};
use crate::{Code, Look, Trap, Value};

/// What nobody takes for a part of a picture: the color of a pixel whose function stopped.
const STOPPED: Color = Color::rgb(255, 0, 255);

/// So many colors of a drawing are kept, those of a large window.
const MOST_COLORS: usize = 1_800_000;

/// The functions for pixels that were needed so far.
#[derive(Default)]
pub(super) struct Shaders {
    all: HashMap<FuncId, Option<Rc<Shader>>>,
    /// Another runtime of the same program that computes pixels while the scene paints, when this one may be in the middle of something.
    painter: Option<Rc<RefCell<Painter>>>,
}

struct Shader {
    pixel: Pixel,
    /// Made of the texts, so that the same function keeps its shader when the program is loaded again.
    key: u64,
    texts: Option<Rc<ShaderTexts>>,
}

struct Painter {
    runtime: Runtime,
    /// Where functions have stopped.
    stops: Vec<Warning>,
}

/// A drawing with everything that its function reads, as it was when it was drawn.
struct Drawn {
    chunk: Rc<Chunk>,
    scope: Rc<Scope>,
    tokens: Rc<[(TokenId, Value)]>,
    size: Value,
    pictures: Rc<[Rc<Image>]>,
    is_effect: bool,
    /// The colors by position. Whoever measures contrasts paints the same window several times. `None` if what is behind the drawing or a
    /// picture that comes later can change them.
    known: Option<RefCell<HashMap<[u32; 2], Color>>>,
}

impl Runtime {
    /// What a drawing with `pixel` looks like. Nothing if it has none, or if no shader can be made of it, which the checker would have said.
    pub(super) fn pixels(&mut self, scope: &Rc<Scope>, size: Size) -> Result<Option<Pixels>, Trap> {
        let Some(func) = self.program.comps[scope.plan.comp].pixel else {
            return Ok(None);
        };
        let Some(shader) = self.shader(func.func) else {
            return Ok(None);
        };
        scope.inst().looked.set(self.now.now());
        let (mut numbers, mut tokens) = (Some(Vec::new()), Vec::new());
        let mut pictures = Vec::new();
        for input in &shader.pixel.inputs {
            let value = match input.source {
                Source::Cell(_, cell) => self.read_cell(scope, cell)?,
                Source::Token(token) => {
                    let value = self.token_at(Some(scope), token)?;
                    tokens.push((token, value.clone()));
                    value
                }
            };
            numbers = numbers
                .and_then(|mut all| put(&input.ty, &value, &mut all, &mut pictures).map(|()| all));
        }
        let values = numbers.and_then(|numbers| shader.pixel.values(&numbers));

        let shown = pictures.iter().map(|image| self.images.of(image)).collect();
        let given = self.as_drawn(scope)?;
        let painter = self.painter();
        let side = |side: f32| Value::Float(f64::from(side));
        let drawn = Drawn {
            chunk: painter.borrow_mut().runtime.compiled(func.func)?,
            scope: given,
            tokens: tokens.into(),
            size: Value::structure([side(size.width), side(size.height)]),
            known: (!func.behind && pictures.is_empty()).then(RefCell::default),
            pictures: pictures.into(),
            is_effect: func.behind,
        };
        let takes_too_long = |most: u64| {
            painter
                .borrow_mut()
                .steps_for(&drawn, size)
                .inspect(|steps| eprintln!("PIXELS {steps} {size:?}"))
                .is_none_or(|steps| steps > most)
        };
        let reference = match self.pixel_limit.is_some_and(takes_too_long) {
            true => PixelFunction::Unseen,
            false => PixelFunction::Own(Rc::new(move |at: Point, behind: &Backdrop| {
                drawn.color(at, || painter.borrow_mut().color(&drawn, at, behind))
            })),
        };
        Ok(Some(Pixels {
            key: match values {
                Some(_) => shader.key,
                // Without its values nobody can say whether it looks the same.
                None => unlike_any(),
            },
            shader: shader.texts.clone().filter(|_| values.is_some()),
            values: values.unwrap_or_default().into(),
            pictures: shown,
            reference,
            is_effect: func.behind,
        }))
    }

    /// An instance with the values of now, for the runtime that computes pixels.
    fn as_drawn(&mut self, scope: &Rc<Scope>) -> Result<Rc<Scope>, Trap> {
        let plan = scope.plan.clone();
        let (cells, _) = self.facts.sizes[plan.comp];
        let level = Level::new(None, Vec::new(), None);
        let inst = Some(Box::new(Inst::new(0)));
        let given = Scope::new(plan.clone(), BlockId(0), cells, None, level, inst);
        for &cell in &plan.pixel_cells {
            let slot = &given.cells[self.facts.places[plan.comp][cell].index as usize];
            slot.value.replace(self.read_cell(scope, cell)?);
            slot.seen.set(GIVEN);
        }
        Ok(given)
    }

    fn shader(&mut self, func: FuncId) -> Option<Rc<Shader>> {
        if let Some(shader) = self.shaders.all.get(&func) {
            return shader.clone();
        }
        let made = Pixel::new(&self.program, func, OnStop::Magenta).ok();
        let shader = made.map(|pixel| {
            let mut hasher = DefaultHasher::new();
            (&pixel.glsl, &pixel.metal).hash(&mut hasher);
            let [vertex, fragment] = &pixel.glsl;
            // Without them, whoever needs them has these pixels computed by the processor.
            let words = self.spirv.and_then(|make| make([vertex, fragment]).ok());
            let words = words.unwrap_or_default();
            let texts = self.shader_runner.map(|runner| {
                Rc::new(ShaderTexts {
                    glsl: pixel.glsl.clone().map(Into::into),
                    metal: pixel.metal.clone().into(),
                    spirv: words.map(Into::into),
                    runner,
                })
            });
            Rc::new(Shader {
                key: hasher.finish(),
                pixel,
                texts,
            })
        });
        self.shaders.all.insert(func, shader.clone());
        shader
    }

    fn painter(&mut self) -> Rc<RefCell<Painter>> {
        let make = || {
            // All of them, because the usual ones would put all fonts into programs that don't need them.
            let options = Options {
                fonts: self.fonts.clone(),
                step_limit: None,
                pixel_limit: None,
                counts: None,
                traces: false,
                cancel: self.cancel.clone(),
                most_calls: self.most_calls,
                stack_limit: self.stack_limit,
                is_live: self.is_live,
                look: Look::default(),
                shaders: None,
                checks_proofs: self.facts.checks_proofs,
                spirv: None,
                places: None,
            };
            let platform = Box::new(Memory::default());
            let mut runtime = Self::new(self.program.clone(), platform, options);
            runtime.facts.quick_math = true;
            Rc::new(RefCell::new(Painter {
                runtime,
                stops: Vec::new(),
            }))
        };
        self.shaders.painter.get_or_insert_with(make).clone()
    }

    /// Notes where functions for pixels have stopped since the last time.
    pub(super) fn take_pixel_stops(&mut self) {
        let Some(painter) = &self.shaders.painter else {
            return;
        };
        let stops = std::mem::take(&mut painter.borrow_mut().stops);
        for stop in stops {
            self.pixel_stopped(stop);
        }
    }

    fn pixel_stopped(&mut self, stop: Warning) {
        if !self.warnings.contains(&stop) {
            self.warn(stop);
        }
    }

    /// A graphics card says that a shader has stopped: what `mosaic_gpu` gives with `stops`.
    pub fn shader_stopped(&mut self, key: u64, number: u32) {
        let mut shaders = self.shaders.all.values().flatten();
        let Some(stop) = shaders
            .find(|shader| shader.key == key)
            .and_then(|shader| shader.pixel.stop(number))
        else {
            return;
        };
        let message = stop.message.map(|message| message.to_string());
        self.pixel_stopped(Warning {
            message: stop_message(stop.reason.name(), message.as_deref()),
            span: stop.span,
        });
    }
}

impl Drawn {
    /// The color that was computed for a position before, or else the one that `compute` gives.
    fn color(&self, at: Point, compute: impl FnOnce() -> Color) -> Color {
        let Some(known) = &self.known else {
            return compute();
        };
        let key = [at.x.to_bits(), at.y.to_bits()];
        if let Some(color) = known.borrow().get(&key) {
            return *color;
        }
        let color = compute();
        let mut known = known.borrow_mut();
        if color != STOPPED && known.len() < MOST_COLORS {
            known.insert(key, color);
        }
        color
    }
}

/// So many places in each direction say how much work a drawing is.
const PROBES: u16 = 5;

impl Painter {
    /// About how many steps all pixels of a drawing take, with one pixel for each px. Nothing if that is no number.
    fn steps_for(&mut self, drawn: &Drawn, size: Size) -> Option<u64> {
        let before = self.runtime.steps();
        let place = |n: u16, side: f32| side * (f32::from(n) + 0.5) / f32::from(PROBES);
        for y in 0..PROBES {
            for x in 0..PROBES {
                let at = Point::new(place(x, size.width), place(y, size.height));
                self.color(drawn, at, &Backdrop::NONE);
            }
        }
        let steps = (self.runtime.steps() - before) as f64;
        let all =
            steps / f64::from(PROBES * PROBES) * f64::from(size.width) * f64::from(size.height);
        all.is_finite().then_some(all as u64)
    }

    fn color(&mut self, drawn: &Drawn, at: Point, behind: &Backdrop) -> Color {
        let runtime = &mut self.runtime;
        runtime.enter();
        runtime.given_tokens = drawn.tokens.clone();
        let side = |side: f32| Value::Float(f64::from(side));
        let at = Value::structure([side(at.x), side(at.y)]);
        let mut args = [
            at,
            drawn.size.clone(),
            Value::Handle(Rc::new(Handle::Behind)),
        ];
        // Only an effect has the last one.
        let count = if drawn.is_effect { 3 } else { 2 };
        let result = runtime.call_chunk(
            drawn.chunk.clone(),
            Some(drawn.scope.clone()),
            &[],
            &mut args[..count],
            &mut Outside::Pixel(behind, &drawn.pictures),
        );
        match result {
            Ok(color) => Color::hex(color.as_color()),
            Err(trap) => {
                self.stopped(&trap);
                STOPPED
            }
        }
    }

    #[cold]
    fn stopped(&mut self, trap: &Trap) {
        if trap.code() == Code::Interrupted {
            return;
        }
        let message = (trap.code() == Code::Panic).then(|| trap.message());
        let stop = Warning {
            message: stop_message(trap.code().name(), message),
            span: trap.span().unwrap_or_default(),
        };
        if !self.stops.contains(&stop) {
            self.stops.push(stop);
        }
    }
}

fn stop_message(code: &str, message: Option<&str>) -> String {
    let message = message.map_or(String::new(), |message| format!(", \"{message}\""));
    format!("`pixel` stops here for some pixels, which are magenta: {code}{message}")
}

/// A number that stands for no other drawing.
fn unlike_any() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Adds the parts of a value in the order in which a shader wants them.
fn put(
    ty: &Type,
    value: &Value,
    all: &mut Vec<Number>,
    pictures: &mut Vec<Rc<Image>>,
) -> Option<()> {
    all.push(match ty {
        Type::Void => return Some(()),
        Type::Bool => Number::Bool(value.as_bool()),
        Type::Int(_) => match value {
            Value::UInt64(value) => Number::Int(i64::try_from(*value).ok()?),
            value => Number::Int(value.as_int()),
        },
        Type::Float => Number::Float(value.as_float() as f32),
        Type::Color => Number::Color(value.as_color()),
        Type::Case => Number::Case(value.as_case()),
        Type::Picture => {
            let Value::Image(image) = value else {
                return None;
            };
            pictures.push(image.clone());
            return Some(());
        }
        Type::Layer | Type::Buffer { .. } => return None,
        Type::Struct { fields, .. } => {
            let parts = value.as_struct();
            return fields
                .iter()
                .enumerate()
                .try_for_each(|(i, (_, ty))| put(ty, parts.get(i)?, all, pictures));
        }
        Type::List { item, count, .. } => {
            let items = value.as_list();
            if items.len() != *count as usize {
                return None;
            }
            return items
                .iter()
                .try_for_each(|value| put(item, &value, all, pictures));
        }
    });
    Some(())
}
