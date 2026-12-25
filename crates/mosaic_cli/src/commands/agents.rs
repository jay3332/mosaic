//! `mosaic mcp` and `mosaic skills`

use std::env;
use std::io::{self, ErrorKind, IsTerminal};
use std::net::{Ipv4Addr, TcpListener};
use std::path::Path;

use mosaic_mcp::{Project, install};
use mosaic_tools::files::describe;
use mosaic_tools::{Exit, Failure};

use crate::arguments::Call;
use crate::output::Output;

/// Serves an agent until it is done, or with `--http` everybody on this computer until somebody ends the program.
pub fn mcp(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    let project = Project::new(&call.path())?;
    // Paths in answers begin where the program works, and those that an agent sends begin in its project.
    env::set_current_dir(project.root())
        .map_err(|error| no_folder(project.root(), &describe(&error)))?;
    let Some(port) = call.value("http") else {
        if io::stdin().is_terminal() {
            output.note(
                "This waits for a coding agent, which starts it by itself. `mosaic help mcp` says how. Ctrl+C stops it.",
            );
        }
        return match mosaic_mcp::run(project) {
            Ok(()) => Ok(Exit::Fine),
            // The agent is gone.
            Err(error) if error.kind() == ErrorKind::BrokenPipe => Ok(Exit::Problem),
            Err(error) => {
                let reason = describe(&error);
                Err(Failure::tool(format!(
                    "the agent can't be reached: {reason}"
                )))
            }
        };
    };
    let port: u16 = port.parse().map_err(|_| {
        Failure::usage(format!(
            "`{port}` isn't a port, which is a number up to 65535"
        ))
    })?;
    let failed = |error| Failure::tool(format!("port {port} can't be used: {}", describe(&error)));
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port)).map_err(failed)?;
    let address = listener.local_addr().map_err(failed)?;
    output.write(&format!("http://{address}{}\n", mosaic_mcp::PATH))?;
    mosaic_mcp::serve_http(&listener, project).map_err(failed)?;
    Ok(Exit::Fine)
}

/// Lists the guides, or copies them.
pub fn skills(call: &Call, output: &mut Output) -> Result<Exit, Failure> {
    match call.value("install") {
        Some(folder) => output.answer(&install::install(Path::new(&folder))?),
        None => output.answer(&install::guides()),
    }
}

fn no_folder(folder: &Path, reason: &str) -> Failure {
    Failure::tool(format!("`{}` can't be used: {reason}", folder.display()))
}
