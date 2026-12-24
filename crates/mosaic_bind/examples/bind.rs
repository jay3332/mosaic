//! Writes the declarations of a library, as `mosaic bind` will:
//!
//! ```sh
//! cargo run -p mosaic_bind --example bind -- zlib.h --link z --only 'crc32,gz*' --pure 'crc32'
//! cargo run -p mosaic_bind --example bind -- marked --project some/folder -o src/marked.mos
//! ```
//!
//! A name that ends with `.h` is a header, any other one a package. The declarations go to standard output or to `-o`,
//! and what somebody has to look at to standard error.

use std::process::ExitCode;

use mosaic_bind::{Bound, COptions, Docs, JsOptions, Pattern, Problem, Wanted, bind_c, bind_js};

const HELP: &str = "bind <header.h or package> [options]

  --only <names>        Only these, such as 'sqlite3_open*,SQLITE_OK'
  --without <names>     Not these
  --pure <names>        These functions are pure, which is a promise
  --needs <names=service>
                        These functions need a service, such as 'sqlite3_open*=files'
  --docs none|short|full
                        How much documentation is taken over
  -o, --output <file>   Where the declarations go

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

fn main() -> ExitCode {
    let mut output = None;
    match run(&mut output) {
        Ok(bound) => match show(&bound, output) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("error: the declarations can't be written: {error}");
                ExitCode::from(3)
            }
        },
        Err(problem) => {
            eprintln!("error: {problem}");
            ExitCode::from(2)
        }
    }
}

fn run(output: &mut Option<String>) -> Result<Bound, Problem> {
    let (mut library, mut wanted) = (None, Wanted::default());
    let (mut c, mut js) = (COptions::default(), JsOptions::default());
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if !arg.starts_with('-') {
            if library.replace(arg).is_some() {
                return Err(Problem::new("there can be only one library"));
            }
            continue;
        }
        let mut value = || {
            args.next()
                .ok_or_else(|| Problem::new(format!("`{arg}` needs a value")).hint(HELP))
        };
        let pair = |value: String| match value.split_once('=') {
            Some((name, value)) => Ok((name.to_owned(), value.to_owned())),
            None => Err(Problem::new(format!("`{value}` needs a `=`"))),
        };
        match arg.as_str() {
            "--only" => wanted.only.extend(Pattern::list(&value()?)),
            "--without" => wanted.without.extend(Pattern::list(&value()?)),
            "--pure" => wanted.pure.extend(Pattern::list(&value()?)),
            "--needs" => {
                let (names, service) = pair(value()?)?;
                wanted.needs.extend(
                    Pattern::list(&names)
                        .into_iter()
                        .map(|name| (name, service.clone())),
                );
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
            "-o" | "--output" => *output = Some(value()?),
            "--link" => c.link.push(value()?),
            "--include" => c.include.push(value()?.into()),
            "--define" => c.defines.push(value()?),
            "--compiler" => c.compiler = value()?.split_whitespace().map(Into::into).collect(),
            "--target" => c.target = Some(value()?),
            "--close" => c.close.push(pair(value()?)?),
            "--project" => js.project = value()?.into(),
            _ => return Err(Problem::new(format!("there is no option `{arg}`")).hint(HELP)),
        }
    }
    let library = library.ok_or_else(|| Problem::new("which library?").hint(HELP))?;
    (c.wanted, js.wanted) = (wanted.clone(), wanted);
    if library.ends_with(".h") {
        bind_c(&library, &c)
    } else {
        bind_js(&library, &js)
    }
}

fn show(bound: &Bound, output: Option<String>) -> std::io::Result<()> {
    let checks = bound.checks();
    let name = match &output {
        Some(path) => {
            std::fs::write(path, &bound.text)?;
            path.clone()
        }
        None => {
            print!("{}", bound.text);
            format!("{}.mos", bound.module)
        }
    };
    for warning in &bound.warnings {
        eprintln!("warning: {warning}");
    }
    let declared = bound.library.items().count() + bound.library.enums.len();
    eprintln!(
        "{declared} declarations, {} left out, {} to look at",
        bound.library.left_out.len(),
        checks.len()
    );
    for check in checks.iter().take(10) {
        eprintln!(
            "  {name}:{} {} {}",
            check.line,
            check.name.unwrap_or("all"),
            check.doubt.question
        );
    }
    if checks.len() > 10 {
        eprintln!("  and {} more: search for `// Check:`", checks.len() - 10);
    }
    Ok(())
}
