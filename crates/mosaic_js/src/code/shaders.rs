//! A `draw` with `pixel`: a shader, the function itself for browsers that can't run that, and what both read.

use mosaic_base::Span;
use mosaic_ir::{CompId, Pixel as Function, Ty, TyId};
use mosaic_shader::{OnStop, Pixel, Source, Stopped, Type};

use super::Gen;
use crate::js::tree::StmtKind as Js;
use crate::js::{self, Stmt, Var};

/// What a shader gets, in the order in which it wants it.
#[derive(Default)]
struct Read {
    pictures: Vec<js::Expr>,
    numbers: Vec<js::Expr>,
}

impl Gen<'_> {
    /// `const again = shading(el, pixel, () => [[pictures], [numbers]], "shader")`, or `effect(…)`, which runs again when something has changed that
    /// `pixel` reads.
    pub(super) fn shading(&mut self, o: Var, el: Var, comp: CompId, function: Function) {
        let is_release = self.options.is_release();
        let on_stop = if is_release {
            OnStop::Clear
        } else {
            OnStop::Magenta
        };
        let program = self.program;
        let pixel = match Pixel::new(program, function.func, on_stop) {
            Ok(pixel) => pixel,
            // The checker has found nothing, so this is what an optimization has made of it.
            Err(found) => {
                let why = found.first().map_or("", |found| &found.message);
                let made = self.missing(&format!("this `pixel` as a shader: {why}"));
                self.out.push(Stmt::expr(made));
                return;
            }
        };
        let own = self
            .member_func(function.func)
            .expect("a function of the instance");
        self.declare_functions();
        let (mut stmts, read) = self.apart(|g| g.read_by(&pixel, comp));
        stmts.push(Stmt::new(Js::Return(Some(js::Expr::Array(vec![
            js::Expr::Array(read.pictures),
            js::Expr::Array(read.numbers),
        ])))));
        let read = js::Func::arrow(Vec::new(), stmts).into();
        let mut args = vec![el.into(), own.into(), read, js::Expr::str(&pixel.glsl[1])];
        if !is_release {
            args.push(self.stops(&pixel));
        }
        let name = if function.behind { "effect" } else { "shading" };
        self.paints_again(o, name, args, function.func);
    }

    fn read_by(&mut self, pixel: &Pixel, comp: CompId) -> Read {
        let mut read = Read::default();
        for input in &pixel.inputs {
            let (value, ty) = match input.source {
                Source::Cell(_, cell) => {
                    let ty = self.program.comps[comp].cells[cell].ty;
                    (self.body.cells.read_at(cell, true), ty)
                }
                Source::Token(token) => (self.token(token), self.program.tokens[token].ty),
            };
            let value = self.stable("v", value);
            self.parts(&input.ty, value, ty, &mut read);
        }
        read
    }

    /// Adds the parts of a value, in the same order as `mosaic_shader::Pixel::values`.
    fn parts(&mut self, of: &Type, value: js::Expr, ty: TyId, read: &mut Read) {
        match of {
            Type::Void | Type::Layer | Type::Buffer { .. } => {}
            Type::Bool | Type::Float => read.numbers.push(value),
            Type::Int(_) | Type::Color | Type::Case => {
                let halves = self.call("halves", vec![value], Span::default());
                read.numbers.push(js::Expr::Spread(Box::new(halves)));
            }
            Type::Picture => read.pictures.push(value),
            Type::Struct { fields, .. } => {
                let types: Vec<TyId> = match self.types.get(ty) {
                    Ty::Struct(id, _) => {
                        let fields = &self.program.structs[*id].fields;
                        fields.iter().map(|field| field.ty).collect()
                    }
                    Ty::Tuple(types) => types.clone(),
                    _ => unreachable!("only these have fields"),
                };
                for (i, ((_, of), own)) in fields.iter().zip(types).enumerate() {
                    let part = self.part(value.clone(), ty, i as u32);
                    self.parts(of, part, own, read);
                }
            }
            Type::List { item, count, .. } => {
                let Ty::List(own) = *self.types.get(ty) else {
                    unreachable!("only a list has items");
                };
                for i in 0..*count {
                    let part = value.clone().index(js::Expr::int(i.into()));
                    self.parts(item, part, own, read);
                }
            }
        }
    }

    /// `[["main.mos:3:7", "too high"]]`: the places where a shader can stop, by the numbers that it gives, and what `panic` says there.
    fn stops(&self, pixel: &Pixel) -> js::Expr {
        let stops = (0..).map_while(|site: u32| pixel.stop(site << 3 | 1));
        let place = |stop: Stopped| {
            let sources = self
                .sources
                .filter(|_| self.options.maps && stop.span != Span::default());
            let at = sources.map_or(String::new(), |sources| sources.locate(stop.span));
            let mut parts = vec![js::Expr::str(&at)];
            parts.extend(stop.message.map(|text| js::Expr::str(text.as_str())));
            js::Expr::Array(parts)
        };
        js::Expr::Array(stops.map(place).collect())
    }
}
