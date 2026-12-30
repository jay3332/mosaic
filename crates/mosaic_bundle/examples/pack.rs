//! Packs the example `hello` of `mosaic_shell`, or any other program, in every way that fits.
//!
//!     cargo run -p mosaic_bundle --example pack -- out branding/logo.svg program…
//!
//! Programs may be for different systems and processors. `PACK_DEX` is a finished `classes.dex`, and `PACK_VERSION` another version than 1.2.3.
//! `PACK_CACHE` is a folder for the test key and the start of an AppImage.

use mosaic_bundle::*;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [out, icon, programs @ ..] = &arguments[..] else {
        return Err("give a folder for the result, an icon, and programs".into());
    };
    let version = std::env::var("PACK_VERSION").unwrap_or("1.2.3".into());
    let app = App {
        build: 7,
        summary: "The smallest program with a window".into(),
        description: "It shows one color.\n\nThat is all.".into(),
        publisher: "Mosaic Examples".into(),
        email: "hello@example.com".into(),
        website: "https://example.com/hello".into(),
        copyright: "© 2026 Mosaic Examples".into(),
        category: Category::DeveloperTools,
        icon: Some(std::fs::read(icon)?),
        languages: vec!["en".into(), "de".into(), "pt-BR".into()],
        file_types: vec![
            FileType {
                name: "Greeting".into(),
                extensions: vec!["hello".into()],
                mime: "application/x-mosaic-hello".into(),
                is_own: true,
                identifier: String::new(),
            },
            FileType {
                name: "Text".into(),
                extensions: vec!["txt".into()],
                mime: "text/plain".into(),
                is_own: false,
                identifier: String::new(),
            },
        ],
        url_schemes: vec!["mosaic-hello".into()],
        permissions: vec![
            (Permission::Internet, String::new()),
            (
                Permission::Ask(mosaic_base::Ask::of_service("camera").expect("it is one of them")),
                "To see who says hello.".into(),
            ),
        ],
        license: include_str!("../../../LICENSE").into(),
        notices: "Here are the notices of others.".into(),
        files: vec![File {
            name: "data/read me.txt".into(),
            path: "README.md".into(),
        }],
        ..App::new("Hellö Mosaic", "org.example.hello-mosaic", &version)
    };
    let mut options = Options {
        android_dex: std::env::var_os("PACK_DEX").map(Into::into),
        ..Options::default()
    };
    if let Some(cache) = std::env::var_os("PACK_CACHE") {
        options.signing = Signing::from_env(cache.as_ref());
        options.appimage_runtimes = cache.into();
    }
    let programs: Vec<Program> = programs
        .iter()
        .map(|p| Program::read(Path::new(p)))
        .collect::<Result<_, _>>()?;
    let mut failed = false;
    for kind in Kind::ALL {
        let mut app = app.clone();
        if kind == Kind::Exe {
            // Only an installer has files.
            app.files.clear();
        }
        match bundle(&app, &programs, kind, &options, Path::new(out)) {
            Ok(made) => {
                for package in made {
                    println!("{:>10}  {}", package.size, package.path.display());
                    if let Some((major, minor)) = package.glibc {
                        let libraries = package.libraries.join(" ");
                        println!("            needs glibc {major}.{minor} {libraries}");
                    }
                    for warning in &package.warnings {
                        println!("            {warning}");
                    }
                    for part in package.parts.iter().take(4) {
                        println!("{:>22}  {}", part.size, part.name);
                    }
                }
            }
            Err(Error::NoProgram(_)) => {}
            Err(error) => {
                println!("{kind:?}: {error}");
                failed = true;
            }
        }
    }
    if failed {
        Err("not all packages could be made".into())
    } else {
        Ok(())
    }
}
