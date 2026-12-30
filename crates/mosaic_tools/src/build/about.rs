//! What packages say about an app: from its `app`, its `mosaic.toml` and the files of its package.

use std::fs;

use mosaic_bundle::{Category, Permission};
use mosaic_check::Checked;
use mosaic_ir::App;

use crate::answer::Failure;
use crate::files::{describe, shown};
use crate::workspace::Workspace;

pub fn about(
    workspace: &Workspace,
    checked: &Checked,
    app: &App,
) -> Result<mosaic_bundle::App, Failure> {
    let package = workspace.package();
    let version = if app.version.is_empty() {
        let own = package.version.as_ref();
        own.map_or_else(|| "0.0.0".to_owned(), ToString::to_string)
    } else {
        app.version.clone()
    };
    let mut about = mosaic_bundle::App::new(&app.title, &app.id, &version);
    if let Some(icon) = &app.icon {
        let mut all = checked.assets.iter();
        let asset = all.find(|asset| asset.name == *icon);
        let from = asset.and_then(|asset| workspace.project().place_of_asset(asset));
        if let Some(from) = from {
            about.icon = Some(fs::read(&from).map_err(|error| {
                let place = shown(&from);
                Failure::tool(format!("`{place}` can't be read: {}", describe(&error)))
            })?);
        }
    }
    about.license = fs::read_to_string(package.folder.join("LICENSE")).unwrap_or_default();
    let languages = &checked.program.languages;
    if !languages.is_empty() {
        about.languages = languages
            .iter()
            .map(|tag| tag.as_str().to_owned())
            .collect();
    }
    about.url_schemes.clone_from(&app.schemes);
    about.has_places_in_notifications =
        mosaic_ir::outside::has_messages_with_places(&checked.program);
    let kinds = app.file_types.iter().map(|kind| mosaic_bundle::FileType {
        name: kind.name.clone(),
        extensions: kind.endings.clone(),
        mime: kind.mime.clone(),
        is_own: kind.is_own,
        identifier: String::new(),
    });
    about.file_types = kinds.collect();
    let said = &package.publish;
    let text = |text: &Option<String>| text.clone().unwrap_or_default();
    about.publisher = text(&said.publisher);
    about.summary = text(&said.summary);
    about.description = text(&said.description);
    about.website = text(&said.website);
    about.copyright = text(&said.copyright);
    if let Some(name) = &said.category {
        about.category = category(name);
    }
    let permissions = said.permissions.iter();
    about.permissions = permissions
        .filter_map(|(name, reason)| Some((permission(name)?, reason.clone())))
        .collect();
    for reason in &app.reasons {
        let permission = Permission::Ask(reason.ask);
        let others = reason.others.iter();
        about.permissions.push((permission, reason.text.clone()));
        about
            .reasons
            .extend(others.map(|(tag, text)| (tag.as_str().to_owned(), permission, text.clone())));
    }
    Ok(about)
}

/// The files that go with a program.
pub fn assets(workspace: &Workspace, checked: &Checked) -> Vec<mosaic_bundle::File> {
    let files = checked.assets.iter().filter_map(|asset| {
        Some(mosaic_bundle::File {
            name: asset.name.clone(),
            path: workspace.project().place_of_asset(asset)?,
        })
    });
    files.collect()
}

/// One of [`mosaic_package::CATEGORIES`].
fn category(name: &str) -> Category {
    match name {
        "business" => Category::Business,
        "developer-tools" => Category::DeveloperTools,
        "education" => Category::Education,
        "entertainment" => Category::Entertainment,
        "finance" => Category::Finance,
        "games" => Category::Games,
        "graphics" => Category::Graphics,
        "health" => Category::Health,
        "music" => Category::Music,
        "news" => Category::News,
        "photography" => Category::Photography,
        "productivity" => Category::Productivity,
        "reference" => Category::Reference,
        "social" => Category::Social,
        "travel" => Category::Travel,
        "video" => Category::Video,
        "weather" => Category::Weather,
        _ => Category::Utilities,
    }
}

/// One of [`mosaic_package::PERMISSIONS`].
fn permission(name: &str) -> Option<Permission> {
    Some(match name {
        "bluetooth" => Permission::Bluetooth,
        "calendars" => Permission::Calendars,
        "contacts" => Permission::Contacts,
        "notifications" => Permission::Notifications,
        "photos" => Permission::Photos,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use mosaic_package::{CATEGORIES, PERMISSIONS};

    use super::{category, permission};

    #[test]
    fn every_name_means_something() {
        let categories: HashSet<_> = CATEGORIES
            .iter()
            .map(|name| format!("{:?}", category(name)))
            .collect();
        assert_eq!(categories.len(), CATEGORIES.len());
        assert!(PERMISSIONS.iter().all(|name| permission(name).is_some()));
    }
}
