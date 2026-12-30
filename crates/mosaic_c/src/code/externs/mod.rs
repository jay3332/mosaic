//! Functions of libraries in other languages. See chapter 18 of the specification.
//!
//! [`c`] calls C as C does. [`packed`] is for Rust, Swift and JavaScript, which get their arguments in a block of bytes; what Rust and Swift do with
//! it is made by [`rust`] and [`swift`]. [`later`] is for async functions of all of them, [`callback`] for function values that a library can call,
//! and [`called`] for what C needs for that.

pub(crate) mod c;
mod callback;
pub(crate) mod called;
mod later;
mod packed;
mod rust;
mod swift;

use std::collections::{BTreeMap, BTreeSet};

use mosaic_ir::{Expr, ExternId, FuncBody, FuncId};

use super::Fun;
use super::args::Want;
use super::value::{Fx, Own, Stops, Val};
use crate::context::Cx;
use crate::file::{File, Pieces};
use crate::items::Item;

/// A foreign library that a program needs.
#[derive(Clone, Debug)]
pub struct Library {
    /// `c`, `rust`, `swift` or `js`.
    pub lang: String,
    /// The header, the crate, the module or the package.
    pub source: String,
    /// Where it is, when it is a file of the program: `./` is replaced by the folder of the module.
    pub local: Option<String>,
    /// `link`, `version` and other options.
    pub options: Vec<(String, String)>,
    /// The file that calls it, in C, Rust or Swift. Without text for JavaScript, where an engine does it.
    pub file: File,
    /// Whether one of its functions that are called is `async`.
    pub has_async: bool,
    /// Where it is declared.
    pub span: mosaic_base::Span,
}

impl Cx<'_> {
    /// The path of the module that declares a library.
    fn extern_file(&self, id: ExternId) -> Option<String> {
        let span = self.program.externs[id].span;
        self.sources
            .iter()
            .find(|(file, _)| *file == span.file)
            .map(|(_, f)| f.path.to_owned())
    }

    /// Where a library that starts with `./` is.
    fn local_path(&self, id: ExternId) -> Option<String> {
        let rest = self.program.externs[id].source.strip_prefix("./")?;
        let path = self.extern_file(id).unwrap_or_default();
        Some(
            path.rfind(['/', '\\'])
                .map_or_else(|| rest.to_owned(), |at| format!("{}{rest}", &path[..=at])),
        )
    }

    fn library_with(&self, id: ExternId, funcs: &BTreeSet<u32>, file: File) -> Library {
        let library = &self.program.externs[id];
        let has_async = funcs.iter().any(|index| {
            let func = library.funcs[*index as usize].func;
            self.program.funcs[func].is_async
        });
        let options = library
            .options
            .iter()
            .map(|(name, value)| (name.as_str().to_owned(), value.clone()))
            .collect();
        Library {
            lang: library.lang.as_str().to_owned(),
            source: library.source.clone(),
            local: self.local_path(id),
            options,
            file,
            has_async,
            span: library.span,
        }
    }

    /// The libraries that a program calls, with these of their functions.
    pub(crate) fn libraries(&self, used: &BTreeMap<ExternId, BTreeSet<u32>>) -> Vec<Library> {
        let made = |(id, funcs): (&ExternId, &BTreeSet<u32>)| match self.program.externs[*id]
            .lang
            .as_str()
        {
            "c" => self.c_library(*id, funcs),
            "rust" => self.rust_library(*id, funcs),
            "swift" => self.swift_library(*id, funcs),
            _ => self.library_with(
                *id,
                funcs,
                File {
                    name: String::new(),
                    text: String::new(),
                },
            ),
        };
        used.iter().map(made).collect()
    }

    /// The function that the program calls in place of a foreign one.
    pub(crate) fn define_extern(&self, out: &mut Pieces, func: FuncId) {
        let FuncBody::Extern(library, index) = self.program.funcs[func].body else {
            return;
        };
        if self.program.externs[library].lang.as_str() == "c" {
            self.define_c(out, func, library, index);
        } else if self.program.funcs[func].is_async {
            self.define_packed_later(out, func, library, index);
        } else {
            self.define_packed(out, func, library, index);
        }
    }
}

impl<'p> Fun<'_, 'p> {
    /// `sqlite3_open(path)`
    pub(crate) fn call_extern(
        &mut self,
        library: ExternId,
        index: u32,
        args: &'p [Expr],
        e: &'p Expr,
    ) -> Val {
        match self.extern_text(library, index, args, e) {
            Some((text, fx)) => self.called(text, e.ty, fx),
            None => Val::constant("0", Own::Plain),
        }
    }

    /// Starts an async foreign function: gives its `mos_task *`. The result always comes later.
    pub(crate) fn start_extern(
        &mut self,
        library: ExternId,
        index: u32,
        args: &'p [Expr],
        e: &'p Expr,
    ) -> Option<(String, Fx)> {
        self.extern_text(library, index, args, e)
    }

    /// The call of the function that stands in for a foreign one.
    fn extern_text(
        &mut self,
        library: ExternId,
        index: u32,
        args: &'p [Expr],
        e: &'p Expr,
    ) -> Option<(String, Fx)> {
        let func = self.cx.program.externs[library].funcs[index as usize].func;
        if !self.can_call(library, index, func, e) {
            return None;
        }
        let wants: Vec<_> = args.iter().map(|a| (a, Want::Pass)).collect();
        let vals = self.operands(&wants);
        if self.is_dead {
            return None;
        }
        let mut fx = self.fx_of(func).and(Fx {
            stops: Stops::Any,
            ..Fx::NONE
        });
        let mut texts = Vec::new();
        for (val, arg) in vals.iter().zip(args) {
            texts.push(self.passed(val, arg.ty));
            fx = val.fx.and(fx);
        }
        texts.push(self.cx.at(e.span));
        self.need(Item::Extern(func));
        Some((format!("{}({})", self.cx.funcs[func], texts.join(", ")), fx))
    }

    /// Reports a function that a native program can't call.
    fn can_call(&mut self, library: ExternId, index: u32, func: FuncId, e: &'p Expr) -> bool {
        let of = &self.cx.program.externs[library];
        let name = self.cx.program.funcs[func].name.as_str();
        let (lang, fits) = match of.lang.as_str() {
            "c" => ("C", self.cx.fits_c(library, index)),
            "rust" => ("Rust", self.cx.fits_packed(library, index)),
            "swift" => ("Swift", self.cx.fits_packed(library, index)),
            "js" => ("JavaScript", self.cx.fits_packed(library, index)),
            other => {
                let other = match other {
                    "kotlin" => "Kotlin",
                    "wasm" => "WebAssembly",
                    other => other,
                };
                self.problem(e.span, format!("`{name}` is a {other} function of {:?}. Programs in C can call C, Rust, Swift and JavaScript", of.source));
                return false;
            }
        };
        if !fits {
            self.problem(
                e.span,
                format!(
                    "the signature of `{name}` has a type that can't be given to {lang}, or not yet"
                ),
            );
        }
        fits
    }
}
