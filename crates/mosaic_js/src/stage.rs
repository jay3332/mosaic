//! What a page with scenes in space loads besides its script, when the first one comes into sight: `scene.js` and two WebAssembly modules of the crate
//! `mosaic_stage`. `scene.wasm` paints with WebGL and needs `scene.js` for that, and `soft.wasm` with the processor, where there is no WebGL.

use mosaic_base::{Span, Symbol};

use crate::js::write::{Style, write};
use crate::js::{Item, Script, read, scope};
use crate::small::make_small;

/// The file that connects the module with WebGL.
pub(crate) const CONNECTS: &str = "scene.js";
/// Stands in the script for what is in these files, as `EDITION` in `runtime/src/scene.js`.
const VERSION: &str = "stage-xxxxxx";

/// The text of [`CONNECTS`].
pub(crate) fn connects(is_small: bool) -> String {
    let text = include_str!("../../mosaic_gpu/web/gl.js");
    if !is_small {
        return text.to_owned();
    }
    let mut script = Script::default();
    let found = read::module(text, &mut script.vars).unwrap_or_else(|(at, why)| {
        panic!("gl.js can't be read at {at}: {why}");
    });
    let mut all = std::collections::HashMap::new();
    for item in &found {
        all.insert(item.name, script.vars.add(item.name));
    }
    for item in found {
        let mut value = item.value;
        scope::resolve(&mut value, &all, &script.vars);
        script.items.push(Item {
            var: all[&item.name],
            value,
            at: Span::default(),
            pure: true,
        });
    }
    let name = Symbol::new("connect");
    script.exports.push((all[&name], name));
    make_small(&mut script);
    let style = Style {
        is_readable: false,
        shortens_properties: false,
        maps: false,
    };
    write(&script, style).code
}

/// Puts what the files are made of into their addresses, which are in the script. So no browser takes an old one for a new one.
pub fn with_version<'a>(script: &str, files: impl IntoIterator<Item = &'a [u8]>) -> String {
    // FNV-1a, of which 48 bits are enough.
    let bytes = files.into_iter().flatten();
    let hash = bytes.fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    let version = format!("{:012x}", (hash ^ (hash >> 48)) & 0xffff_ffff_ffff);
    script.replace(VERSION, &version)
}

#[cfg(test)]
mod tests {
    use mosaic_abi::{NodeKind, PropId};

    use super::*;

    #[test]
    fn it_is_smaller_and_says_the_same() {
        let (text, small) = (connects(false), connects(true));
        assert!(small.len() * 3 < text.len() * 2, "{}", small.len());
        assert!(small.contains("webgl2"), "{small}");
        assert!(small.contains("as connect"), "{small}");
    }

    #[test]
    fn numbers_are_those_of_the_abi() {
        let text = include_str!("../runtime/src/scene.js");
        for (name, number) in [
            ("SCENE", NodeKind::SceneView as u8),
            ("PIN", NodeKind::Pin as u8),
            ("BACKDROP", NodeKind::Backdrop as u8),
            ("FIGURE", NodeKind::Figure as u8),
            ("EXIT", PropId::Exit as u8),
            ("ORIGIN", PropId::Origin as u8),
            ("PICTURE", PropId::Picture as u8),
            ("IN_FRONT", PropId::InFront as u8),
        ] {
            let line = format!("export const {name} = {number};");
            assert!(text.contains(&line), "{line}");
        }
    }

    #[test]
    fn the_runtime_has_the_place_of_the_version() {
        let text = include_str!("../runtime/src/scene.js");
        assert_eq!(text.matches(VERSION).count(), 1);
        let with = with_version(text, [&b"a"[..], b"b"]);
        assert!(!with.contains(VERSION));
        assert_ne!(with, with_version(text, [&b"a"[..]]));
        assert_eq!(with.len(), text.len());
    }
}
