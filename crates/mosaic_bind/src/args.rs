//! The options of `mosaic bind` as words. The command, the example and the cases of the tests are read here.

use std::path::PathBuf;

use crate::{Bound, COptions, Docs, JsOptions, Pattern, Problem, Wanted, bind_c, bind_js};

/// What somebody asks for.
#[derive(Clone, Debug, Default)]
pub struct Args {
    /// `zlib.h` or `marked`.
    pub library: String,
    /// The file for the declarations.
    pub output: Option<PathBuf>,
    /// The options for a header.
    pub c: COptions,
    /// The options for a package.
    pub js: JsOptions,
}

impl Args {
    /// What the command says about itself.
    pub const HELP: &str = "bind <header.h or package> [options]

  --only <names>        Only these, such as 'sqlite3_open*,SQLITE_OK'
  --without <names>     Not these
  --pure <names>        These functions are pure, which is a promise
  --needs <names=service>
                        These functions need a service, such as 'sqlite3_open*=files'
  --docs none|short|full
                        How much documentation is taken over
  -o, --out <file>      Where the declarations go

for C
  --link <name>         A native library to link
  --include <folder>    Where headers are
  --define <name=value> A macro for the header
  --compiler <command>  The C compiler
  --target <name>       For another system, such as aarch64-linux-gnu
  --close <type=function>
                        What closes a handle, such as 'sqlite3=sqlite3_close_v2'

for JavaScript
  --project <folder>    The folder with node_modules. Without it, the current one";

    /// Reads the words behind the name of the command.
    pub fn read(words: impl IntoIterator<Item = String>) -> Result<Self, Problem> {
        let mut out = Self::default();
        let mut wanted = Wanted::default();
        let mut words = words.into_iter();
        let mut library = None;
        while let Some(word) = words.next() {
            if !word.starts_with('-') {
                if library.replace(word).is_some() {
                    return Err(Problem::new("there can be only one library"));
                }
                continue;
            }
            // `--link=z`
            let (option, mut given) = match word.split_once('=') {
                Some((option, value)) if word.starts_with("--") => {
                    (option.to_owned(), Some(value.to_owned()))
                }
                _ => (word, None),
            };
            let mut value = || {
                let next = given.take().or_else(|| words.next());
                next.ok_or_else(|| Problem::new(format!("`{option}` needs a value")))
            };
            match option.as_str() {
                "--only" => wanted.only.extend(Pattern::list(&value()?)),
                "--without" => wanted.without.extend(Pattern::list(&value()?)),
                "--pure" => wanted.pure.extend(Pattern::list(&value()?)),
                "--needs" => {
                    // In `a*,b=files,c=network`, the names before a `=` belong together.
                    let mut names = Vec::new();
                    for part in list(&value()?) {
                        let (name, service) = match part.split_once('=') {
                            Some((name, service)) => (name, Some(service)),
                            None => (part.as_str(), None),
                        };
                        names.push(Pattern(name.to_owned()));
                        if let Some(service) = service {
                            let all = names.drain(..).map(|name| (name, service.to_owned()));
                            wanted.needs.extend(all);
                        }
                    }
                    if let Some(name) = names.first() {
                        pair(&name.0)?;
                    }
                }
                "--docs" => {
                    wanted.docs = match value()?.as_str() {
                        "none" => Docs::None,
                        "short" => Docs::Short,
                        "full" => Docs::Full,
                        other => {
                            return Err(Problem::new(format!(
                                "`--docs` is `none`, `short` or `full`, not `{other}`"
                            )));
                        }
                    }
                }
                "-o" | "--out" => out.output = Some(value()?.into()),
                "--link" => out.c.link.extend(list(&value()?)),
                "--include" => out.c.include.extend(list(&value()?).map(Into::into)),
                "--define" => out.c.defines.extend(list(&value()?)),
                "--compiler" => {
                    out.c.compiler = value()?.split_whitespace().map(Into::into).collect()
                }
                "--target" => out.c.target = Some(value()?),
                "--close" => {
                    for part in list(&value()?) {
                        out.c.close.push(pair(&part)?);
                    }
                }
                "--project" => out.js.project = value()?.into(),
                _ => return Err(Problem::new(format!("there is no option `{option}`"))),
            }
        }
        out.library = library.ok_or_else(|| Problem::new("which library?"))?;
        out.c.wanted = wanted.clone();
        out.js.wanted = wanted;
        Ok(out)
    }

    /// Writes the declarations. A name that ends with `.h` is a header, any other one a package.
    pub fn bind(&self) -> Result<Bound, Problem> {
        if self.library.ends_with(".h") {
            bind_c(&self.library, &self.c)
        } else {
            bind_js(&self.library, &self.js)
        }
    }
}

/// The parts of a list with commas.
fn list(value: &str) -> impl Iterator<Item = String> {
    let parts = value.split(',').map(str::trim);
    let parts: Vec<String> = parts
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect();
    parts.into_iter()
}

fn pair(value: &str) -> Result<(String, String), Problem> {
    match value.split_once('=') {
        Some((name, value)) => Ok((name.to_owned(), value.to_owned())),
        None => Err(Problem::new(format!("`{value}` needs a `=`"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(line: &str) -> Result<Args, Problem> {
        Args::read(line.split_whitespace().map(str::to_owned))
    }

    #[test]
    fn options() {
        let args = read("--only a*,b zlib.h --link=z,m --define A=1 --define B --close t=f,u= --needs a*,b=files,c=network -o x.mos --docs full").unwrap();
        assert_eq!(
            (args.library.as_str(), args.output),
            ("zlib.h", Some("x.mos".into()))
        );
        assert_eq!(
            (args.c.link, args.c.defines),
            (
                vec!["z".to_owned(), "m".to_owned()],
                vec!["A=1".to_owned(), "B".to_owned()]
            )
        );
        let close = |a: &str, b: &str| (a.to_owned(), b.to_owned());
        assert_eq!(args.c.close, [close("t", "f"), close("u", "")]);
        let needs = args.c.wanted.needs.iter();
        let needs: Vec<_> = needs
            .map(|(name, service)| (&*name.0, &**service))
            .collect();
        assert_eq!(needs, [("a*", "files"), ("b", "files"), ("c", "network")]);
        assert_eq!(args.c.wanted.only.len(), 2);
        assert_eq!(args.js.wanted.docs, Docs::Full);
    }

    #[test]
    fn mistakes() {
        for (line, wanted) in [
            ("", "which library?"),
            ("a b", "there can be only one library"),
            ("a --only", "`--only` needs a value"),
            ("a --nope", "there is no option `--nope`"),
            (
                "a --docs much",
                "`--docs` is `none`, `short` or `full`, not `much`",
            ),
            ("a --close x", "`x` needs a `=`"),
            ("a --needs a=files,b", "`b` needs a `=`"),
        ] {
            assert_eq!(read(line).unwrap_err().message, wanted, "{line}");
        }
    }
}
