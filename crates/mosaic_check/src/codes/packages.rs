//! `package`.

use super::{Entry, error, warning};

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
        "The file has the `name` and `version` of the package, and may have `source`, `edition`, `language`, `renderer`, `max_script`, `[dependencies]`, `[assets]`, `[link.…]`, `[publish]` and `[standards]`. Other keys are mistakes, because nobody would notice that they do nothing. The same code is used for a package that can't be found or opened.",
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
    warning(
        "package.foreign",
        "The dependency brings foreign code",
        "The package has an `extern` block or a `platform` view, or needs a package that has: it runs C or another language. Mosaic can't check such code. It can read and send what it wants without a word in `needs`, and a mistake in it can break the program without a message. So whoever builds the program allows it, once for each dependency, with `foreign = true`. Look at the code first, or ask who wrote it. Only the `mosaic.toml` of the package that is built counts. This is a warning for now, and will be an error in a later version.",
        r#"
# file: mosaic.toml
name = "mail"
version = "1.0.0"
source = "."

[dependencies]
clib = { path = "clib" }
# file: clib/mosaic.toml
name = "clib"
version = "1.0.0"
source = "."
// file: clib/clib.mos
extern c "unistd.h" {
  func getpid() -> int
}
"#,
        r#"
# file: mosaic.toml
name = "mail"
version = "1.0.0"
source = "."

[dependencies]
clib = { path = "clib", foreign = true }
# file: clib/mosaic.toml
name = "clib"
version = "1.0.0"
source = "."
// file: clib/clib.mos
extern c "unistd.h" {
  func getpid() -> int
}
"#,
    ),
    error(
        "package.refused",
        "The version breaks a rule for packages of others",
        "Anybody can publish a package, so there are rules that keep it from doing harm. A version has at most 20,000 files, together 256 MB, and paths of at most 160 bytes. The names of its files mean the same on every system. Its own dependencies don't lead out of its repository, except to other repositories. The message says which rule is broken. Only the author of the package can correct that, with a new version. Until then, an older one may be good.",
        r#"
# file: mosaic.toml
# In the repository of `charts`. Where it is used, the folder beside it is missing.
name = "charts"
version = "2.1.0"

[dependencies]
shapes = { path = "../shapes" }
"#,
        r#"
# file: mosaic.toml
name = "charts"
version = "2.1.0"
source = "."

[dependencies]
shapes = { path = "shapes" }
# file: shapes/mosaic.toml
name = "shapes"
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
