//! The server of Mosaic for coding agents, and the guides that they read.
//!
//! [`run`] speaks the Model Context Protocol over the standard input and output, which is what an agent starts `mosaic mcp` for, and
//! [`serve_http`] does the same over HTTP. What an agent can do there is what a person can do with the commands of the same names, and
//! `render`: all of it comes from `mosaic_tools`. [`install`] writes the guides into the folders where agents look for them, and
//! [`edited`](edited()) answers programs that want to know about problems after each change.
//!
//! How it works is described in the README of this crate.
#![forbid(unsafe_code)]

mod edited;
mod http;
pub mod install;
mod problems;
mod project;
mod protocol;
mod seeing;
mod server;
pub mod settings;
mod skills;
mod stdio;
mod tools;

use std::io::{self, Write};
use std::panic;
use std::sync::Mutex;
use std::thread;

pub use edited::edited;
pub use http::{Key, serve as serve_http};
pub use project::Project;
pub use skills::{File, Guide, SKILLS, Skill, guide};
pub use stdio::serve;

/// How many bytes a message can have. The longest useful one asks for a page of documentation.
const LONGEST: usize = 1 << 20;

/// The request that a tool works for, for [`apologize`].
static CURRENT: Mutex<Option<String>> = Mutex::new(None);

/// Serves the agent that has started this program until it is done.
pub fn run(project: Project) -> io::Result<()> {
    let usual = panic::take_hook();
    panic::set_hook(Box::new(move |problem| {
        // Of a run of tests, only one test has failed, and the answer says so.
        if thread::current().name() != Some(mosaic_tools::test::THREADS) {
            apologize();
        }
        usual(problem);
    }));
    serve(io::BufReader::new(io::stdin()), io::stdout(), project)
}

/// Answers the request at which this program breaks, so that the agent knows which one it shouldn't send again.
fn apologize() {
    let id = CURRENT.try_lock().ok().and_then(|mut id| id.take());
    if let Some(id) = id {
        let id = mosaic_base::json::Json::parse(&id).unwrap_or_default();
        let message =
            "mosaic itself is broken, which isn't the fault of your program. The server has ended";
        let problem = protocol::Problem::new(protocol::Problem::INTERNAL, message);
        let mut output = io::stdout();
        let _ = writeln!(output, "{}", protocol::refusal(&id, &problem));
        let _ = output.flush();
    }
}
