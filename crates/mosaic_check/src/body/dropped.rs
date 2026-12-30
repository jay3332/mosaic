//! What programs were written like when a dropped file came with all that is in it: `.file(name, data)`.

use mosaic_base::Symbol;
use mosaic_ir::EnumId;

use super::Body;

pub(super) const ONE_PART: &str = "a `DropItem.file` has one part, a `File`";
pub(super) const READS: &str =
    "`file.name` is its name, and `await files.read_bytes(file.path)` reads what is in it";
pub(super) const MAKES: &str = "in a test: `.file(File(path, name))`, with the same path in `TestFiles([path: data])`, from where `files.read_bytes(path)` reads it";

impl Body<'_, '_> {
    /// Whether this is the case `file` of `DropItem`.
    pub(super) fn is_dropped_file(&self, id: EnumId, case: u32) -> bool {
        self.c.lang.enums.get(&Symbol::new("DropItem")) == Some(&id)
            && self.c.program.enums[id].cases[case as usize].name.as_str() == "file"
    }
}
