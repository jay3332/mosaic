//! What programs were written like when a dropped file came with all that is in it: `.file(name, data)`.

use mosaic_base::Symbol;
use mosaic_ir::EnumId;

use super::Body;

pub(super) const ONE_PART: &str = "a `DropItem.file` has one part, a `File`";
pub(super) const READS: &str =
    "`file.name` is its name, and `await files.read_bytes(file.path)` reads what is in it";
pub(super) const MAKES: &str = "in a test: `.file(File(path, name))`, with the same path in `TestFiles([path: data])`, from where `files.read_bytes(path)` reads it";

/// Programs from before pictures could be pasted have no arm for them.
pub(super) const PASTED: &str = "`case picture(data)` has the bytes of a PNG file, and `image.decode(data)` reads them. Only `on paste` brings one, so an `on drop` can have `case picture(_) {}`";

impl Body<'_, '_> {
    pub(super) fn is_drop_item(&self, id: EnumId) -> bool {
        self.c.lang.enums.get(&Symbol::new("DropItem")) == Some(&id)
    }

    /// Whether this is the case `file` of `DropItem`.
    pub(super) fn is_dropped_file(&self, id: EnumId, case: u32) -> bool {
        self.is_drop_item(id)
            && self.c.program.enums[id].cases[case as usize].name.as_str() == "file"
    }
}
