//! The fonts in the folder `fonts` of a package, beside native programs.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use mosaic_bundle::File;
use mosaic_check::Checked;

use super::about::assets;
use crate::answer::Failure;
use crate::files::{describe, shown};
use crate::workspace::Workspace;

/// The names of all fonts of a program, one in each line. `new_scene` of `mosaic_rt` reads it.
const LIST: &str = "fonts/all.txt";

/// What is before the ending of a name.
fn stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

fn is_for_pages(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".woff2")
}

/// The files for a native program, with the list of its fonts. A terminal has a font already.
pub(super) fn native_files(
    workspace: &Workspace,
    checked: &Checked,
    in_terminal: bool,
    cache: &Path,
) -> Result<(Vec<File>, Vec<String>), Failure> {
    let fonts = checked.assets.iter().filter(|a| a.is_font());
    let fonts: HashSet<&str> = fonts.map(|asset| asset.name.as_str()).collect();
    let mut files = assets(workspace, checked);
    if fonts.is_empty() {
        return Ok((files, Vec::new()));
    }
    let is_font = |file: &File| fonts.contains(file.name.as_str());
    files.retain(|file| !is_font(file) || !in_terminal && !is_for_pages(&file.name));
    let names: Vec<&str> = files
        .iter()
        .filter(|f| is_font(f))
        .map(|f| &*f.name)
        .collect();
    let alone = fonts.iter().filter(|name| {
        is_for_pages(name) && !in_terminal && !names.iter().any(|n| stem(n) == stem(name))
    });
    let mut notes: Vec<String> = alone
        .map(|name| format!("`{name}` is only for pages. Put its `.ttf` or `.otf` beside it."))
        .collect();
    notes.sort();
    if !names.is_empty() {
        let text = names.join("\n");
        let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        let path = cache.join(format!("fonts-{hash:016x}.txt"));
        let written = fs::create_dir_all(cache).and_then(|()| fs::write(&path, text));
        written.map_err(|error| {
            let place = shown(&path);
            Failure::tool(format!("`{place}` can't be written: {}", describe(&error)))
        })?;
        let name = LIST.to_owned();
        files.push(File { name, path });
    }
    Ok((files, notes))
}

#[cfg(test)]
mod tests {
    use mosaic_check::check;

    use super::native_files;
    use crate::testing::TestFolder;
    use crate::workspace::Workspace;

    const FONT: &[u8] = mosaic_text::assets::JETBRAINS_MONO;

    #[test]
    fn a_native_program_gets_the_files_that_it_can_use() {
        let folder = TestFolder::package("component Main { Text(\"a\") }\n");
        folder.write("fonts/one font.ttf", FONT);
        folder.write("fonts/both.ttf", FONT);
        folder.write("fonts/both.woff2", "packed");
        folder.write("fonts/alone.woff2", "packed");
        folder.write("fonts/broken.otf", "nothing");
        folder.write("fonts/LICENSE", "not a font");
        let workspace = Workspace::open(folder.path()).unwrap();
        let checked = check(workspace.project());

        let cache = folder.join("cache");
        let (files, notes) = native_files(&workspace, &checked, false, &cache).unwrap();
        let names: Vec<_> = files.iter().map(|file| file.name.as_str()).collect();
        let wanted = ["both.ttf", "broken.otf", "one font.ttf", "all.txt"];
        assert_eq!(names, wanted.map(|name| format!("fonts/{name}")));
        let list = std::fs::read_to_string(&files[3].path).unwrap();
        assert_eq!(list, names[..3].join("\n"));
        assert_eq!(notes.len(), 1, "{notes:?}");
        let (files, notes) = native_files(&workspace, &checked, true, &cache).unwrap();
        assert!(files.is_empty() && notes.is_empty());
    }
}
