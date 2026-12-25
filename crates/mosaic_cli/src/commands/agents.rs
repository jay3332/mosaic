//! `mosaic mcp` and `mosaic skills`

use std::env;
use std::io::{self, ErrorKind, IsTerminal};
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;

use mosaic_mcp::settings::Missing;
use mosaic_mcp::{Key, Project, install, settings};
use mosaic_tools::files::{describe, shown};
use mosaic_tools::{Exit, Failure};

use crate::arguments::Call;
use crate::output::Output;

/// Serves an agent until it is done, or with `--http` everybody on this computer who knows the address.
pub fn mcp(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let project = match call.paths().first() {
        Some(folder) => Project::new(folder)?,
        None => Project::found(Path::new("."), &|name| env::var_os(name))?,
    };
    // Paths in answers begin where the program works, and those that an agent sends begin in its project.
    env::set_current_dir(project.root())
        .map_err(|error| no_folder(project.root(), &describe(&error)))?;
    let key = call.value("key");
    if let Some(port) = call.value("http") {
        return over_http(&port, key.as_deref(), project, output);
    }
    if key.is_some() {
        let failure = Failure::usage("`--key` is a part of the address that `--http` serves at");
        return Err(failure.hint("Write both: `mosaic mcp --http 8000 --key <word>`."));
    }
    if io::stdin().is_terminal() {
        output.note(
            "This waits for a coding agent, which starts it by itself. `mosaic help mcp` says how. Ctrl+C stops it.",
        );
    }
    match mosaic_mcp::run(project) {
        Ok(()) => Ok(Exit::Fine),
        // The agent is gone.
        Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(Exit::Problem),
        Err(error) => {
            let reason = describe(&error);
            Err(Failure::tool(format!(
                "the agent can't be reached: {reason}"
            )))
        }
    }
}

/// Prints the address, and serves there until somebody ends the program.
fn over_http(
    port: &str,
    key: Option<&str>,
    project: Project,
    output: &mut Output,
) -> Result<Exit, Failure> {
    let port: u16 = port.parse().map_err(|_| {
        Failure::usage(format!(
            "`{port}` isn't a port, which is a number up to 65535"
        ))
    })?;
    let key = match key {
        Some(word) => Key::new(word).ok_or_else(|| {
            Failure::usage(format!("`--key` can't be `{word}`"))
                .hint("Take letters, digits, `-` and `_`.")
        })?,
        None => Key::random().map_err(|error| {
            let reason = describe(&error);
            Failure::tool(format!("the system gives no random numbers: {reason}"))
        })?,
    };
    let failed = |error| Failure::tool(format!("port {port} can't be used: {}", describe(&error)));
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(failed)?;
    let address = listener.local_addr().map_err(failed)?;
    output.write(&format!("http://{address}/{key}\n"))?;
    mosaic_mcp::serve_http(&listener, &key, project).map_err(failed)?;
    Ok(Exit::Fine)
}

/// Lists the guides, or copies them.
pub fn skills(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    match call.value("install") {
        Some(folder) => {
            let exit = output.answer(&install::install(Path::new(&folder))?)?;
            for settings in settings::missing(Path::new(&folder)) {
                add_server(&settings, output)?;
            }
            Ok(exit)
        }
        None => output.answer(&install::guides()),
    }
}

/// Adds the server to the settings of a program without plugins. If they are there already, a person has to agree.
fn add_server(settings: &Missing, output: &mut Output) -> Result<(), Failure> {
    let file = shown(&settings.file);
    let can_ask = !output.json && io::stdin().is_terminal() && io::stdout().is_terminal();
    if settings.is_there() && settings.can_add() && can_ask {
        output.write(&format!("Add the server to `{file}`? [y/N] "))?;
        let mut answer = String::new();
        let _ = io::stdin().read_line(&mut answer);
        if !matches!(answer.trim().to_lowercase().as_str(), "y" | "yes") {
            return Ok(());
        }
    } else if settings.is_there() || !settings.can_add() {
        if !output.json {
            let lines = &settings.lines;
            output.write(&format!("\n`{file}` has no server yet. Add this:\n{lines}"))?;
        }
        return Ok(());
    }
    settings.add()?;
    if !output.json {
        output.write(&format!("added the server to {file}\n"))?;
    }
    Ok(())
}

fn no_folder(folder: &Path, reason: &str) -> Failure {
    Failure::tool(format!("`{}` can't be used: {reason}", folder.display()))
}
