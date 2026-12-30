//! `asset("logo.png")`, `asset.text("notes.md")`, `asset.bytes("form.pdf")`, `asset.names("chapters")` and `asset.value<Menu>("menu.toml")`, and the
//! folder of `markdown.files<Post>("posts")`. `asset("chair.glb")` is in `model.rs`, and `asset("song.mp3")` in `media.rs`.

use mosaic_base::{Diagnostic, FixStatus, Span, Symbol};
use mosaic_ir::json::{JsonForm, JsonForms};
use mosaic_ir::{Const, Expr, ExprKind, FuncId, Ty, TyId, TypeTable};
use mosaic_syntax::ast;

use super::infer::{Called, Given};
use super::{Body, Ret};
use crate::assets::data::{self, Format};
use crate::assets::{Wanted, Written, is_media, is_model, path_in, shipped};
use crate::checker::{Checker, Mention};
use crate::decl::{ModuleId, Structural, TypeParams};
use crate::members::Env;
use crate::paths::Computed;

impl<'a> Body<'_, 'a> {
    /// What the path of a function is for, if it is one of those that take the path of an asset.
    pub(super) fn takes_asset(&self, func: FuncId) -> Option<Wanted> {
        let lang = &self.c.lang;
        match Some(func) {
            of if of == lang.asset => Some(Wanted::Picture),
            of if of == lang.asset_text => Some(Wanted::Text),
            of if of == lang.asset_names => Some(Wanted::Names),
            of if of == lang.asset_bytes => Some(Wanted::Bytes),
            of if of == lang.asset_value => Some(Wanted::Value),
            of if of == lang.markdown_files => Some(Wanted::Texts),
            _ => None,
        }
    }

    /// Something of the package. A path that is written out is known at once, and another one in [`Checker::open_files`].
    ///
    /// [`Checker::open_files`]: crate::checker::Checker::open_files
    pub(super) fn asset(
        &mut self,
        func: FuncId,
        mut wanted: Wanted,
        mut called: Called,
        given: Given<'a>,
    ) -> Expr {
        let span = given.span;
        let mut wrong = Expr::new(ExprKind::Error, called.ret, span);
        let [value] = &called.values[..] else {
            return wrong;
        };
        if value.ty != TypeTable::STR || super::has_errors(value) {
            return wrong;
        }
        let Some(mut written) = super::texts::path_argument(given.args) else {
            return wrong;
        };
        while let ast::ExprKind::Paren(inner) | ast::ExprKind::Raw(inner) = &written.kind {
            written = inner;
        }
        // What it ends with says what it is, also if the rest is computed.
        let last = match &written.kind {
            ast::ExprKind::Str(parts) => parts.last(),
            _ => None,
        };
        if wanted == Wanted::Picture
            && let Some(ast::StrPart::Text(last)) = last
        {
            let path = format!("a{last}");
            let kind = if is_model(&path) {
                self.model_type().map(|ty| (Wanted::Model, ty))
            } else if is_media(&path) {
                self.media_type().map(|ty| (Wanted::Media, ty))
            } else {
                None
            };
            if let Some((kind, ty)) = kind {
                (wanted, called.ret, wrong.ty) = (kind, ty, ty);
            }
        }
        let path = match &written.kind {
            ast::ExprKind::Str(parts) => match &parts[..] {
                [] => Some(""),
                [ast::StrPart::Text(text)] => Some(text.as_str()),
                _ => None,
            },
            _ => None,
        };
        let Some(path) = path else {
            if matches!(wanted, Wanted::Value | Wanted::Texts)
                && !self.can_be_in_a_file(called.type_args[0], given.head())
            {
                return wrong;
            }
            return self.computed_asset(func, wanted, called, given.span, written.span);
        };
        let package = self.c.modules[self.env.module].package;
        let place = Written {
            project: self.c.project,
            package,
            path,
            literal: written.span,
            wanted,
            seen_from: None,
        };
        self.depends_on(place);
        if wanted.has_type() {
            let value = self.typed_asset(place, called.ret, given.head());
            return value.unwrap_or(wrong);
        }
        match crate::paths::read(func, place, &mut self.c.assets) {
            Ok(made) => Expr::new(made, called.ret, span),
            Err(problem) => {
                self.report(*problem);
                wrong
            }
        }
    }

    /// What a file or folder gives as the type `ty`, which says how it is read. Nothing if something is wrong, which is reported.
    ///
    /// `call` is what asks for it in the program.
    pub(super) fn typed_asset(&mut self, place: Written<'_>, ty: TyId, call: Span) -> Option<Expr> {
        match place.wanted {
            Wanted::Texts => self.texts_in(place, ty, call),
            Wanted::Model => self.model_of_file(place, ty, call),
            Wanted::Media => self.media_of_file(place, ty, call),
            _ => self.value_of_file(place, ty, call),
        }
    }

    /// Whether a file can have values of a type that is known here. Otherwise it is reported.
    pub(super) fn can_be_in_a_file(&mut self, ty: TyId, call: Span) -> bool {
        if self.c.has_error(ty) {
            return false;
        }
        if self.c.has_params(ty) {
            let message = format!(
                "what a file is read as has to be known here, and `{}` depends on who calls this",
                self.show(ty)
            );
            self.report(Diagnostic::error("asset.type", call, message));
            return false;
        }
        if let Some(part) = self.unreadable_part(ty, &mut Vec::new()) {
            let part = (part != ty).then_some(part);
            self.not_codable(ty, part, call, "read from a file");
            return false;
        }
        self.must_have_one_rest(ty, call)
    }

    /// The value of a file with data, as a constant.
    fn value_of_file(&mut self, file: Written<'_>, ty: TyId, call: Span) -> Option<Expr> {
        if !self.can_be_in_a_file(ty, call) {
            return None;
        }
        let id = match file.read_data() {
            Ok(id) => id,
            Err(problem) => {
                self.report(*problem);
                return None;
            }
        };
        let format = Format::of(file.path)?;
        if format == Format::Toml && !self.can_be_a_table(ty) {
            let shown = self.show(ty);
            let message = format!("a TOML file is a table with names, and never a `{shown}`");
            let error = Diagnostic::error("asset.type", file.literal, message);
            self.report(match self.c.kind(ty) {
                Ty::List(_) => error.note(format!("write `[[items]]` before each item in the file, and read it as a struct with a field `items: {shown}`; or take a JSON file, which can be a list")),
                _ => error.note("read it as a struct, with a field for each name in the file"),
            });
            return None;
        }
        let project = self.c.project;
        let text = &project.sources().file(id).text;
        match data::read(format, id, text) {
            Ok(data) => self.read_content(file, format, &data, ty, call),
            Err(problems) => {
                self.report_content(problems, 0, ty, call);
                None
            }
        }
    }

    /// The innermost part of a type that a file can't have. It can have what JSON can have, and pictures.
    fn unreadable_part(&mut self, ty: TyId, open: &mut Vec<TyId>) -> Option<TyId> {
        // A case without anything holds `void`.
        if ty == TypeTable::VOID || open.contains(&ty) || self.c.is_picture(ty) {
            return None;
        }
        open.push(ty);
        if self.c.has(ty, Structural::Codable, &self.env) {
            return None;
        }
        let has_parts = match *self.c.kind(ty) {
            Ty::Struct(id, _) => self.c.says_codable(id),
            Ty::Map(key, _) => self.c.has(key, Structural::Codable, &self.env),
            Ty::Enum(..) | Ty::Optional(_) | Ty::List(_) | Ty::Tuple(_) | Ty::Refined(_) => true,
            _ => false,
        };
        let parts = self.c.parts_of(ty);
        if !has_parts || parts.is_empty() {
            return Some(ty);
        }
        let mut is_picture = false;
        for part in parts {
            let wrong = self.unreadable_part(part, open);
            if wrong.is_some() {
                return wrong;
            }
            is_picture |=
                part != TypeTable::VOID && !self.c.has(part, Structural::Codable, &self.env);
        }
        // Something else than its parts is the reason, such as the keys of a map.
        (!is_picture).then_some(ty)
    }

    /// Whether an object in JSON can be a value of this type.
    pub(super) fn can_be_a_table(&self, ty: TyId) -> bool {
        match self.c.kind(ty) {
            Ty::Struct(..) => {
                let form = JsonForms::of(&self.c.program).form(self.c.kind(ty));
                matches!(form, JsonForm::Parts | JsonForm::Rest)
            }
            Ty::Enum(..) | Ty::Map(..) => true,
            Ty::Optional(inner) => self.can_be_a_table(*inner),
            Ty::Refined(id) => self.can_be_a_table(self.c.program.refined[*id].base),
            _ => false,
        }
    }

    /// The picture that a file with data names. A whole address, and one that begins with `/`, is one of the web. Everything else is the path
    /// of a picture of the package, seen from the file. `ty` is `image`.
    pub(super) fn picture_of_file(
        &mut self,
        file: Written<'_>,
        address: &str,
        place: Span,
        ty: TyId,
        call: Span,
    ) -> Result<Expr, Box<Diagnostic>> {
        let is_whole = address.contains("://") || address.starts_with("data:");
        let (func, name) = if is_whole || address.starts_with('/') {
            (self.c.image_url(), Symbol::new(address))
        } else {
            (self.c.lang.asset, self.packed(file, address, place)?)
        };
        let Some(func) = func else {
            return Ok(Expr::new(ExprKind::Error, ty, call));
        };
        let kind = ExprKind::Call(func, Vec::new(), vec![constant(name, call)]);
        Ok(Expr::new(kind, ty, call))
    }

    /// Lets a picture come with the program that a file calls `path`, and gives its name there.
    pub(super) fn packed(
        &mut self,
        file: Written<'_>,
        path: &str,
        place: Span,
    ) -> Result<Symbol, Box<Diagnostic>> {
        let folder = file.path.rsplit_once('/').map_or("", |(folder, _)| folder);
        // A folder outside of the package is one by itself.
        let least = usize::from(file.project.elsewhere(file.package, folder).is_some());
        let path = match path {
            "" => String::new(),
            _ => path_in(folder, least, path),
        };
        let picture = Written {
            path: &path,
            literal: place,
            wanted: Wanted::Picture,
            seen_from: Some(folder),
            ..file
        };
        self.depends_on(picture);
        if let Some(problem) = picture.problem() {
            return Err(Box::new(problem));
        }
        let project = self.c.project;
        Ok(shipped(project, file.package, &path, &mut self.c.assets))
    }

    /// Notes that the program is another one when this file changes, or is there one day.
    pub(super) fn depends_on(&mut self, file: Written<'_>) {
        if let Some(seen) = file.see()
            && !self.c.seen.contains(&seen)
        {
            self.c.seen.push(seen);
        }
    }

    /// The path is found out when all code is there.
    fn computed_asset(
        &mut self,
        func: FuncId,
        wanted: Wanted,
        called: Called,
        call: Span,
        path: Span,
    ) -> Expr {
        let ty = called.ret;
        let is_choice = |path: &Expr| matches!(path.kind, ExprKind::If(..) | ExprKind::Match(..));
        let computed = Computed {
            func,
            wanted,
            ty,
            path,
            is_choice: called.values.first().is_some_and(is_choice),
        };
        self.c.opener.add(call, computed);
        if let Some(lookup) = self.c.lang.asset_opened {
            self.c.uses(Mention::Func(lookup));
        }
        let expr = Expr::new(ExprKind::Call(func, Vec::new(), called.values), ty, call);
        super::call::after(called.before, expr)
    }
}

impl Checker<'_> {
    /// What a file or folder gives as the type `ty`, for a call whose path was computed. `module` is where the call is.
    pub(crate) fn read_typed(
        &mut self,
        module: ModuleId,
        file: Written<'_>,
        ty: TyId,
        call: Span,
    ) -> Option<Expr> {
        let mut body = Body::new(self, Env::module(module), TypeParams::from([]), None);
        body.enter(Ret::Nothing, false);
        let found = body.typed_asset(file, ty, call);
        body.leave();
        found
    }
}

pub(super) fn constant(text: Symbol, span: Span) -> Expr {
    Expr::new(ExprKind::Const(Const::Str(text)), TypeTable::STR, span)
}

/// For one of the functions without a path. Where something else says that a function is expected, one with a path helps.
pub(super) fn not_called(wanted: Wanted, is_expected: bool, span: Span) -> Diagnostic {
    let name = crate::paths::called(wanted);
    let message = format!("`{name}` is called with a path, and can't be a value itself");
    let problem = Diagnostic::error("asset.constant", span, message);
    if wanted.has_type() || !is_expected {
        return problem;
    }
    let lambda = format!("name => {name}(name)");
    let title = format!("write `{lambda}`");
    problem.fix(FixStatus::Likely, title, span, lambda)
}
