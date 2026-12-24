//! `package`.

use super::{Entry, error};

pub const ENTRIES: &[Entry] = &[
    error(
        "package.changed",
        "The files aren't the ones in `mosaic.lock`",
        "`mosaic.lock` holds a hash of the files of every version, so that everybody builds the same. The files that came now are others. Either somebody changed them after the fact, which is a reason to ask, or the lock was edited. To accept the new files, remove the entry from `mosaic.lock`.",
        r#"
# file: mosaic.toml
name = "mail"
version = "1.0.0"

[dependencies]
charts = { git = "https://github.com/ana/charts", version = "2.1" }
# file: mosaic.lock
[[package]]
git = "https://github.com/ana/charts"
version = "2.1.0"
commit = "6f1d5c7a0e0b4d0f9f7a3f8f0a4f3c2b1d0e9f8a"
hash = "sha256:0000000000000000000000000000000000000000000000000000000000000000"
"#,
        r#"
# file: mosaic.toml
name = "mail"
version = "1.0.0"

[dependencies]
charts = { git = "https://github.com/ana/charts", version = "2.1" }
"#,
    ),
    error(
        "package.cycle",
        "The packages depend on each other in a circle",
        "A package can't need itself, directly or through others. Move what both need into a package of its own.",
        r#"
# file: mosaic.toml
name = "mail"
version = "1.0.0"
source = "."

[dependencies]
mail = { path = "." }
"#,
        r#"
# file: mosaic.toml
name = "mail"
version = "1.0.0"
source = "."
"#,
    ),
    error(
        "package.file",
        "There is a mistake in `mosaic.toml`",
        "The file has the `name` and `version` of the package, and may have `source`, `[dependencies]` and `[link.…]`. Other keys are mistakes, because nobody would notice that they do nothing. The same code is used for a package that can't be found or opened.",
        r#"
# file: mosaic.toml
name = "mail"
version = "1.0"
source = "."
"#,
        r#"
# file: mosaic.toml
name = "mail"
version = "1.0.0"
source = "."
"#,
    ),
    error(
        "package.version",
        "The version can't be found",
        "A version is a tag in the repository of the package, such as `2.1.0` or `v2.1`. The message says which there are, or why the repository can't be read. Versions that were fetched once are kept, so nothing is asked for them again.",
        r#"
# file: mosaic.toml
name = "mail"
version = "1.0.0"
source = "."

[dependencies]
charts = { git = "file:///nowhere/charts", version = "9.0" }
"#,
        r#"
# file: mosaic.toml
name = "mail"
version = "1.0.0"
source = "."

[dependencies]
charts = { path = "charts" }
# file: charts/mosaic.toml
name = "charts"
version = "2.1.0"
source = "."
"#,
    ),
];
