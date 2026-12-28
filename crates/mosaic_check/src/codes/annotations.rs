//! `annotation`: what is written with an `@`.

use super::{Entry, error, warning};

pub const ENTRIES: &[Entry] = &[
    error(
        "annotation.argument",
        "An annotation gets something else",
        "`@allow` takes the name of one warning, as `mosaic check` writes it, and a text that says why the warning is wrong here. An error can't be allowed. Nobody but you knows the reason, so there is no fix that writes one.",
        r#"
func greeting(name: string) -> string {
  @allow(name.unused)
  let length = name.length
  return "Hello $name"
}
"#,
        r#"
func greeting(name: string) -> string {
  @allow(name.unused, "the next version cuts long names")
  let length = name.length
  return "Hello $name"
}
"#,
    ),
    error(
        "annotation.place",
        "An annotation can't stand there",
        "An annotation stands in front of a declaration, a member, a statement or a view. `mosaic fmt` sorts the imports of a file, so nothing stands in front of those.",
        r#"
// file: main.mos
@allow(import.unused, "soon")
import tools.{twice}

func four() -> int = twice(2)
// file: tools.mos
export func twice(n: int) -> int = n * 2
"#,
        r#"
// file: main.mos
import tools.{twice}

func four() -> int = twice(2)
// file: tools.mos
export func twice(n: int) -> int = n * 2
"#,
    ),
    warning(
        "annotation.unused",
        "An `@allow` that isn't needed any more",
        "What follows doesn't give this warning, or gives it between braces, which an `@allow` in front of them isn't about. Remove it, as `mosaic fix` does, so that it can't hide the warning when it comes back.",
        r#"
@allow(name.unused, "soon")
func double(n: int) -> int = n * 2
"#,
        r#"
func double(n: int) -> int = n * 2
"#,
    ),
];
