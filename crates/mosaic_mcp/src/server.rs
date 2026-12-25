//! What each request gives, however it came here.

use std::io;
use std::sync::mpsc::Receiver;
use std::sync::{Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::{self, Scope};

use mosaic_base::diagnostic::closest;
use mosaic_base::json::Json;
use mosaic_base::obj;

use crate::CURRENT;
use crate::project::Project;
use crate::protocol::{Era, MODERN, Problem, Request, legacy_version, server_info};
use crate::skills::{self, SKILLS};
use crate::tools::{INSTRUCTIONS, TOOLS, Tool};

/// How long clients may keep a list or a guide, in milliseconds. They only change with the program itself.
const FRESH: u32 = 3_600_000;

/// The extension of the protocol for skills.
const SKILLS_EXTENSION: &str = "io.modelcontextprotocol/skills";

/// How many calls wait at most. After that nothing more is read until one is done.
const WAITING: usize = 256;

/// Room for programs that are nested as deeply as the parser allows.
const STACK: usize = 128 << 20;

/// What to do about a request.
pub enum Step {
    /// Everything is known already.
    Done(Result<Json, Problem>),
    /// A tool has to work for it.
    Call(Call),
    /// The client wants to hear about changes. Nothing here changes while the program runs, so there is silence.
    Listen,
}

/// A tool with its arguments.
pub struct Call {
    tool: &'static Tool,
    arguments: Json,
}

/// Finds out what to do about a request.
pub fn step(request: &Request, era: Era) -> Step {
    let params = &request.params;
    let text = |name: &str| {
        let given = params.get(name).and_then(Json::as_str);
        given.ok_or_else(|| {
            let message = format!("`{}` needs `{name}`, a text", request.method);
            Problem::new(Problem::PARAMS, message)
        })
    };
    let result = match (request.method.as_str(), era) {
        ("tools/call", _) => match call(&text, params) {
            Ok(call) => return Step::Call(call),
            Err(problem) => Err(problem),
        },
        ("tools/list", _) => list(params, "tools", TOOLS.iter().map(Tool::json).collect()),
        ("resources/list", _) => list(params, "resources", skills::resources()),
        ("resources/templates/list", _) => list(params, "resourceTemplates", Vec::new()),
        ("resources/read", _) => text("uri").and_then(|address| read(address, era)),
        ("skills/list", _) => {
            let all = SKILLS.iter().map(skills::Skill::json);
            list(params, "skills", all.collect())
        }
        ("skills/get", _) => text("uri").and_then(|address| {
            let missing = || no_resource(address, era);
            let skill = skills::skill_at(address).ok_or_else(missing)?;
            Ok(cacheable("skill", skill.json()))
        }),
        ("server/discover", Era::Modern) => {
            let mut result = cacheable("supportedVersions", vec![MODERN].into());
            if let Json::Obj(fields) = &mut result {
                fields.push(("capabilities".into(), capabilities(era)));
                fields.push(("instructions".into(), INSTRUCTIONS.into()));
            }
            Ok(result)
        }
        ("subscriptions/listen", Era::Modern) => return Step::Listen,
        ("initialize", Era::Legacy) => {
            let asked = params.get("protocolVersion").and_then(Json::as_str);
            Ok(obj! {
                "protocolVersion" => legacy_version(asked),
                "capabilities" => capabilities(era),
                "serverInfo" => server_info(),
                "instructions" => INSTRUCTIONS,
            })
        }
        ("ping", Era::Legacy) => Ok(obj! {}),
        (method, _) => Err(Problem::new(
            Problem::NO_METHOD,
            format!("there is no method `{method}`"),
        )),
    };
    Step::Done(result)
}

fn capabilities(era: Era) -> Json {
    let mut fields = vec![
        ("tools".to_owned(), obj! {}),
        ("resources".to_owned(), obj! {}),
    ];
    if era == Era::Modern {
        fields.push(("extensions".into(), obj! { SKILLS_EXTENSION => obj! {} }));
    }
    Json::Obj(fields)
}

/// A result that clients may keep for a while.
fn cacheable(name: &str, value: Json) -> Json {
    obj! { name => value, "ttlMs" => FRESH, "cacheScope" => "public" }
}

/// All lists here are short, so there is one page.
fn list(params: &Json, name: &str, all: Vec<Json>) -> Result<Json, Problem> {
    match params.get("cursor") {
        None | Some(Json::Null) => Ok(cacheable(name, Json::Arr(all))),
        Some(_) => Err(Problem::new(Problem::PARAMS, "there is no such `cursor`")),
    }
}

fn read(address: &str, era: Era) -> Result<Json, Problem> {
    let text = skills::text_at(address).ok_or_else(|| no_resource(address, era))?;
    let content = obj! { "uri" => address, "mimeType" => "text/markdown", "text" => text };
    Ok(cacheable("contents", Json::Arr(vec![content])))
}

fn no_resource(address: &str, era: Era) -> Problem {
    let code = match era {
        Era::Modern => Problem::PARAMS,
        Era::Legacy => Problem::NO_RESOURCE_LEGACY,
    };
    Problem {
        data: obj! { "uri" => address },
        ..Problem::new(code, "there is no such resource")
    }
}

fn call<'a>(
    text: &dyn Fn(&str) -> Result<&'a str, Problem>,
    params: &Json,
) -> Result<Call, Problem> {
    let name = text("name")?;
    let arguments = params.get("arguments").cloned().unwrap_or_default();
    match TOOLS.iter().find(|tool| tool.name == name) {
        Some(tool) => Ok(Call { tool, arguments }),
        None => {
            let mut message = format!("there is no tool `{name}`");
            if let Some(close) = closest(name, TOOLS.iter().map(|tool| tool.name)) {
                message.push_str(&format!(". Is it `{close}`?"));
            }
            Err(Problem::new(Problem::PARAMS, message))
        }
    }
}

/// A call that waits for its turn.
pub struct Job<'a> {
    /// The request that it is for.
    pub id: String,
    pub call: Call,
    /// Whether anybody still waits for the result.
    pub is_wanted: Box<dyn Fn() -> bool + Send + 'a>,
    /// Gets the result.
    pub done: Box<dyn FnOnce(Json) + Send + 'a>,
}

/// Starts the thread that does all calls, one after the other: they share the packages that are open, and what `fix` writes
/// has to be there for the `check` behind it. Everything else is answered meanwhile. It ends when nobody can send jobs any
/// more and all are done.
pub fn start_worker<'scope, 'a: 'scope>(
    scope: &'scope Scope<'scope, '_>,
    mut project: Project,
) -> io::Result<mpsc::SyncSender<Job<'a>>> {
    let (jobs, queue): (_, Receiver<Job>) = mpsc::sync_channel(WAITING);
    thread::Builder::new()
        .name("mosaic".into())
        .stack_size(STACK)
        .spawn_scoped(scope, move || {
            for job in queue {
                if (job.is_wanted)() {
                    *lock(&CURRENT) = Some(job.id);
                    let result = job.call.tool.call(&mut project, &job.call.arguments);
                    *lock(&CURRENT) = None;
                    (job.done)(result);
                }
            }
        })?;
    Ok(jobs)
}

/// A thread that has failed takes the whole program with it, so nobody ever sees a value that is half changed.
pub fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}
