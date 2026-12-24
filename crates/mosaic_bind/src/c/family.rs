//! Which files belong to a library: its header, and the ones that the header is divided into, but not `<stdio.h>`.

use std::collections::BTreeSet;

use super::comments::Sources;
use super::tree::Header;

/// The files whose declarations are those of the library.
///
/// A library that has a folder of its own, as `SDL2/SDL.h`, owns all that the header includes from there. In a folder that
/// everybody uses, such as `/usr/include`, a header owns what it includes with quotes.
pub(super) fn own_files(
    tree: &Header<'_>,
    within: &[Option<u32>],
    sources: &mut Sources,
) -> BTreeSet<u32> {
    let paths: Vec<String> = tree
        .files
        .iter()
        .map(|path| path.replace('\\', "/"))
        .collect();
    let is_ours = |path: &str| path == "<stdin>" || path.contains("/mosaic-bind-");
    let included_by = |by: &dyn Fn(u32) -> bool| -> Vec<u32> {
        (within.iter().zip(0..))
            .filter(|(from, file): &(_, u32)| {
                from.is_some_and(by) && !paths[*file as usize].starts_with('<')
            })
            .map(|(_, file)| file)
            .collect()
    };
    // The first one that our text includes. The compiler may include something of its own before.
    let main = included_by(&|file| is_ours(&paths[file as usize]));
    let Some(&main) = main.first() else {
        return BTreeSet::new();
    };
    let mut own = BTreeSet::from([main]);
    // One that only includes others stands for them.
    let has_something = (tree.funcs.iter().map(|it| it.from.file))
        .chain(tree.typedefs.values().map(|(_, at)| at.file))
        .chain(
            (tree.macros.iter())
                .filter(|it| !it.value.is_empty())
                .map(|it| it.at.file),
        )
        .any(|file| file == main);
    if !has_something {
        own.extend(included_by(&|file| file == main));
    }
    loop {
        let more: Vec<u32> = (0..paths.len() as u32)
            .filter(|file| !own.contains(file) && !paths[*file as usize].starts_with('<'))
            .filter(|&file| {
                let Some(from) = within[file as usize].filter(|from| own.contains(from)) else {
                    // What an own file includes can come by way of another library first.
                    return own
                        .iter()
                        .any(|own| is_in_folder_of(&paths[*own as usize], &paths[file as usize]));
                };
                let (path, from_path) = (&paths[file as usize], &paths[from as usize]);
                is_in_folder_of(from_path, path)
                    || is_private(path)
                    || is_shared(folder(from_path))
                        && sources
                            .quotes(tree, from)
                            .iter()
                            .any(|quoted| ends_with(path, quoted))
            })
            .collect();
        if more.is_empty() {
            return own;
        }
        own.extend(more);
    }
}

fn folder(path: &str) -> &str {
    path.rfind('/').map_or("", |end| &path[..end])
}

fn ends_with(path: &str, name: &str) -> bool {
    let name = name.trim_start_matches("./").trim_start_matches("../");
    path == name
        || path
            .strip_suffix(name)
            .is_some_and(|before| before.ends_with('/'))
}

/// Whether a file is in the folder of another one or below it, and this folder is that of one library. A system has some
/// of them twice: `include/openssl` and `include/x86_64-linux-gnu/openssl`.
fn is_in_folder_of(own: &str, path: &str) -> bool {
    let own = folder(own);
    let name = own.rsplit('/').next().unwrap_or("");
    !is_shared(own)
        && (path.starts_with(&format!("{own}/")) || folder(path).ends_with(&format!("/{name}")))
}

/// Whether many libraries have their headers in a folder: `/usr/include`, `include/x86_64-linux-gnu`, or the one of the
/// project.
fn is_shared(folder: &str) -> bool {
    let name = folder.rsplit('/').next().unwrap_or("");
    matches!(name, "" | "." | "include" | "Headers" | "src" | "sys")
        || name.matches('-').count() >= 2
}

/// A part of a header that nobody should include alone: `bits/mathcalls.h` of the C library, `_stdio.h`.
fn is_private(path: &str) -> bool {
    let mut parts = path.rsplit('/');
    let name = parts.next().unwrap_or("");
    name.starts_with('_')
        || parts
            .next()
            .is_some_and(|folder| folder == "bits" || folder.starts_with('_'))
}
