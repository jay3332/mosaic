//! The WebAssembly modules that paint the scenes of pages: `scene.wasm` with WebGL, and `soft.wasm` with the processor, where there is none.
//!
//! An installed `mosaic` has them finished, all four: with and without what reads models. Otherwise Cargo builds them from the source, once.

use std::env;
use std::path::Path;

use mosaic_c::whole;
use mosaic_ir::Scenes;

use super::native::{FROM_SOURCE, Ready, wrong};
use crate::answer::Failure;
use crate::files::{describe, shown};

/// The target of Rust, and the folder for the finished ones.
const TARGET: &str = "wasm32-unknown-unknown";
/// The crates that they are made of.
const CRATES: &[&str] = &[
    "3d", "abi", "base", "gpu", "image", "motion", "paint", "space", "stage",
];

/// The modules that a page needs, with their paths on it.
pub fn modules(scenes: Scenes, cache: &Path) -> Result<Vec<(String, Vec<u8>)>, Failure> {
    let models = if scenes.models { "_models" } else { "" };
    let mut found = Vec::new();
    for (name, card) in [("scene", true), ("soft", false)] {
        let path = match Ready::folder(TARGET).map(|folder| folder.join(format!("{name}{models}.wasm"))) {
            Some(ready) if ready.is_file() => ready,
            _ => built(card, scenes.models, cache)?,
        };
        let bytes = std::fs::read(&path).map_err(|error| {
            let place = shown(&path);
            Failure::tool(format!("`{place}` can't be read: {}", describe(&error)))
        })?;
        found.push((format!("{name}.wasm"), bytes));
    }
    Ok(found)
}

/// One from the source of Mosaic.
fn built(card: bool, models: bool, cache: &Path) -> Result<std::path::PathBuf, Failure> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let script = root.join("crates/mosaic_stage/tools/build.py");
    if !script.is_file() {
        let missing = "what paints scenes on pages isn't installed";
        let how = format!("With Rust, `{FROM_SOURCE}` builds it from the source.");
        return Err(Failure::tool(missing).hint(how));
    }
    let features = [(card, "card"), (models, "models")];
    let features = features.into_iter().filter(|(has, _)| *has);
    let features = features.map(|(_, name)| name).collect::<Vec<_>>().join(",");
    let mut parts = vec![features.clone()];
    whole::stamps(&root, CRATES, &mut parts);
    whole::stamps_in(root.join("crates/mosaic_stage/tools"), &mut parts);
    whole::made(&script, ["--features", &features], &parts, "wasm", cache).map_err(|error| {
        // It says itself what is missing.
        let text = error.to_string();
        match text.contains("rustup target add") {
            true => Failure::tool("Rust can't build what paints scenes on pages yet")
                .hint(format!("`rustup target add {TARGET}`")),
            false => match wrong(whole::Error::Build(error)) {
                Err(failure) => failure,
                Ok(_) => Failure::tool(text),
            },
        }
    })
}
