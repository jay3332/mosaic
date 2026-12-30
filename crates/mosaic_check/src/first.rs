//! What is wrong with one file, sooner than with a whole program.

use std::sync::atomic::AtomicBool;

use mosaic_base::{FileId, Span};

use crate::checker::Checked;
use crate::finish::is_unused;
use crate::look::{Look, look_on_this_thread};
use crate::misfits::{is_about, is_about_types};
use crate::project::Project;

/// What is wrong with the code of a file by itself. A look at everything finds more, and says all of this too, though perhaps with other notes
/// and fixes. So somebody who shows it has nothing to take back. `None` if it was stopped.
///
/// The rest of what it gives is that of a look at the file. Freeing it can wait until somebody has heard what is wrong.
///
/// Like [`look_on_this_thread`], it needs a stack of [`crate::LOOK_STACK`] bytes.
///
/// ```
/// use std::sync::atomic::AtomicBool;
///
/// let project = mosaic_check::Project::single("a.mos", "const a = b\n");
/// let file = project.files().find(|file| !project.is_std(*file)).unwrap();
/// let found = mosaic_check::first_look(&project, file, &AtomicBool::new(false)).unwrap();
/// assert_eq!(found.diagnostics[0].code, "name.unknown");
/// ```
pub fn first_look(project: &Project, file: FileId, stop: &AtomicBool) -> Option<Checked> {
    let look = Look {
        files: Some(&[file]),
        stop: Some(stop),
        is_kept: true,
        // 6: files with a name that is written here are left out.
        is_first: !crate::shared::mistake(6),
        ..Look::default()
    };
    let mut checked = look_on_this_thread(project, &look)?.checked;
    let found = &mut checked.diagnostics;
    // Something that is found later can use what nothing seems to use now.
    found.retain(|d| d.span.file == file && !is_unused(d));
    // Another file can have the reason for something that is wrong here: a name with a written type that its value doesn't fit. Then nothing is
    // said about its uses.
    // 7: nobody thinks of reasons in other files.
    if found.iter().any(is_about_types) && !crate::shared::mistake(7) {
        let index = &checked.index;
        let elsewhere = |span: Span| span.file != file && !project.is_std(span.file);
        let references = index.references.iter().chain(&index.arguments);
        let used =
            references.filter(|(at, of)| at.file == file && elsewhere(index.definitions[*of].span));
        let used: Vec<Span> = used.map(|(at, _)| *at).collect();
        let sources = project.sources();
        found.retain(|d| !is_about_types(d) || !used.iter().any(|at| is_about(sources, d, at)));
    }
    Some(checked)
}
