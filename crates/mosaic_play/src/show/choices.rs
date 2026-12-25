//! What somebody can choose above a program that is shown, and what stands in for the rest of the world.

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_ir::{Component, Dim, Program, Ty, TyId};
use mosaic_syntax::ast::ItemKind;
use mosaic_tools::Workspace;
use mosaic_tools::stage;

use super::Shown;

/// Services of the system that nobody answers here. A program that needs one shows how it waits.
const SILENT: [&str; 4] = ["http", "files", "notifications", "share"];

/// A property of the component that is shown.
pub(super) struct Property {
    pub name: String,
    ty: TyId,
    has_default: bool,
}

/// The component that is shown, or nothing for the app.
fn component(play: &stage::Play) -> Option<&Component> {
    let path = play.setup.component.as_deref()?;
    let mut comps = play.program.comps.iter();
    comps.find(|comp| comp.path.as_str() == path)
}

/// The properties of the component that is shown.
pub(super) fn properties(play: &stage::Play) -> Vec<Property> {
    let Some(comp) = component(play) else {
        return Vec::new();
    };
    let props = comp.props.iter().map(|prop| Property {
        name: comp.cells[prop.cell].name.to_string(),
        ty: comp.cells[prop.cell].ty,
        has_default: prop.default.is_some(),
    });
    props.collect()
}

/// Whether something that is shown uses a service.
fn is_used(program: &Program, service: &str) -> bool {
    let mut used = program.comps.iter().flat_map(|comp| &comp.consumes);
    used.any(|id| program.services[*id].name == service)
}

/// What can take the place of services that are used and that nothing provides, for each the first one.
pub(super) fn missing_services(play: &stage::Play) -> Vec<(String, String)> {
    let open = play.open_services().iter().filter(|(service, _)| {
        let mut provided = play.setup.services.iter();
        !provided.any(|(known, _)| known == service) && is_used(&play.program, service)
    });
    let is_provided = |service: &str| {
        let provided = play.program.app.iter().flat_map(|app| &app.provides);
        let mut names = provided.map(|(id, _)| play.program.services[*id].name);
        names.any(|name| name == service)
    };
    let first = open.filter(|(service, _)| !is_provided(service));
    let first = first.filter_map(|(service, all)| Some((service.clone(), all.first()?.clone())));
    first.collect()
}

impl Shown {
    /// The values that can be chosen: themes, languages, properties, and what plays services.
    pub(super) fn choices(&self, workspace: &Workspace) -> Json {
        obj! {
            "themes" => themes(workspace),
            "languages" => languages(workspace),
            "props" => Json::Arr(self.chosen_properties()),
            "services" => Json::Arr(self.services(workspace)),
        }
    }

    fn chosen_properties(&self) -> Vec<Json> {
        let program = &self.play.program;
        let given = &self.play.setup.props;
        let values = self.session.properties();
        let props = properties(&self.play).into_iter().zip(values);
        let props = props.map(|(prop, (_, value))| {
            let (kind, options) = kind(program, prop.ty);
            let is_given = given.iter().any(|(name, _)| *name == prop.name);
            let mut json = obj! {
                "name" => prop.name,
                "type" => mosaic_ir::print::ty(program, prop.ty),
                "kind" => kind,
                "is_given" => is_given,
                "is_made_up" => !is_given && !prop.has_default,
            };
            if let Json::Obj(fields) = &mut json {
                fields.extend(options.map(|options| ("options".into(), options.into())));
                fields.extend(value.map(|value| ("value".into(), value)));
            }
            json
        });
        props.collect()
    }

    /// Services that are used, each with those that can take their place.
    fn services(&self, workspace: &Workspace) -> Vec<Json> {
        let mut found: Vec<(String, Vec<String>)> = Vec::new();
        for (pair, _) in stage::stand_ins(workspace) {
            let Some((service, by)) = pair.split_once('=') else {
                continue;
            };
            match found.iter_mut().find(|(known, _)| known == service) {
                Some((_, all)) => all.push(by.to_owned()),
                None if is_used(&self.play.program, service) => {
                    found.push((service.to_owned(), vec![by.to_owned()]));
                }
                None => {}
            }
        }
        let json = |(name, by): (String, Vec<String>)| obj! { "name" => name, "by" => by };
        found.into_iter().map(json).collect()
    }

    /// What is played here, and by whom.
    pub(super) fn stand_ins(&self) -> Json {
        let chosen = &self.play.around.services;
        let provided = &self.play.setup.services;
        let is_silent = |service: &&str| {
            is_used(&self.play.program, service)
                && !provided.iter().any(|(known, _)| known == service)
        };
        let silent = SILENT.into_iter().filter(is_silent);
        let silent = silent.map(|service| obj! { "service" => service, "by" => Json::Null });
        let chosen = chosen
            .iter()
            .map(|(service, by)| obj! { "service" => service.as_str(), "by" => by.as_str() });
        Json::Arr(chosen.chain(silent).collect())
    }
}

/// The names of all themes, with those of the program before those of the library.
fn themes(workspace: &Workspace) -> Vec<String> {
    let project = workspace.project();
    let (library, own): (Vec<_>, Vec<_>) = project.files().partition(|file| project.is_std(*file));
    let items = own.into_iter().chain(library);
    let items = items.flat_map(|file| &project.parsed(file).module.items);
    let themes = items.filter_map(|item| match &item.kind {
        ItemKind::Theme(theme) => Some(theme.name.name.to_string()),
        _ => None,
    });
    themes.collect()
}

/// The languages that the program has texts in, first the one that they are written in.
fn languages(workspace: &Workspace) -> Vec<String> {
    let (project, package) = (workspace.project(), workspace.package().id);
    let own = project.language(package).unwrap_or("en");
    let others = project.languages(package).map(|(tag, _)| tag);
    let others = others.filter(|tag| *tag != own);
    std::iter::once(own)
        .chain(others)
        .map(str::to_owned)
        .collect()
}

/// What somebody chooses a value of a type with, and what there is to choose from.
fn kind(program: &Program, ty: TyId) -> (&'static str, Option<Vec<String>>) {
    let kind = match program.types.get(ty) {
        Ty::Bool => "bool",
        Ty::Str => "text",
        Ty::Int(_) | Ty::Float | Ty::Float32 => "number",
        Ty::Dim(Dim::Px | Dim::Deg | Dim::Fr | Dim::Ratio | Dim::Bytes) => "number",
        Ty::Refined(id) => return kind_of_base(program, *id),
        Ty::Enum(id, _) => {
            let cases = &program.enums[*id].cases;
            if cases.iter().all(|case| case.payload.is_empty()) {
                let names = cases.iter().map(|case| case.name.to_string());
                return ("case", Some(names.collect()));
            }
            "json"
        }
        _ => "json",
    };
    (kind, None)
}

fn kind_of_base(
    program: &Program,
    refined: mosaic_ir::RefinedId,
) -> (&'static str, Option<Vec<String>>) {
    kind(program, program.refined[refined].base)
}
