//! What is known about open documents, and the answers to requests about them.

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_check::{Checked, Project};

use crate::completion::Offered;
use crate::documents::Document;
use crate::library::Library;
use crate::packages::{Package, Packages};
use crate::preview::Previews;
use crate::protocol::{Client, Problem, Reply};
use crate::requests;
use crate::tokens::Colored;

/// Answers requests about a program in memory, on the thread of whoever asks, as a page needs it: without a clock, a disk or an
/// environment. [`serve`](crate::serve) answers with the same code.
///
/// ```
/// use mosaic_base::json::Json;
///
/// let mut project = mosaic_check::Project::new();
/// let app = project.add_package("app", "");
/// project.add_file(app, "main.mos", "/// Two times as much.\nexport func twice(n: int) -> int = n * 2\n");
/// let mut answers = mosaic_lsp::Answers::new();
/// answers.give(project.into());
/// let said = answers.ask(Json::parse(r#"{"jsonrpc": "2.0", "id": 1, "method": "textDocument/hover", "params": {
///     "textDocument": {"uri": "play:///main.mos"}, "position": {"line": 1, "character": 14}
/// }}"#).unwrap());
/// assert!(said[0].to_string().contains("Two times as much."));
/// ```
///
/// The files are there as `play:///<path>`, those of the library as `mosaic-std:/…`, and no document has to be opened. Checking code can
/// need a large stack, see [`LOOK_STACK`](mosaic_check::LOOK_STACK).
pub struct Answers {
    pub(crate) client: Client,
    /// Open documents by their addresses.
    pub(crate) documents: HashMap<String, Document>,
    pub(crate) packages: Packages,
    /// What completion has offered last.
    pub(crate) offered: Offered,
    pub(crate) colored: Colored,
    /// What panels beside the source have been told.
    pub(crate) previews: Previews,
}

impl fmt::Debug for Answers {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Answers").finish_non_exhaustive()
    }
}

impl Default for Answers {
    fn default() -> Self {
        Self::new()
    }
}

impl Answers {
    /// Without any files yet, for a page that understands everything that a list of completions can have.
    pub fn new() -> Self {
        let mut answers = Self::for_client(Client::default(), PathBuf::new());
        answers.client = Client {
            snippets: true,
            insert_replace: true,
            label_details: true,
            documents_of_server: true,
            ..Client::default()
        };
        answers
    }

    /// For somebody who opens documents, with the folder where packages from repositories are.
    pub(crate) fn for_client(client: Client, cache: PathBuf) -> Self {
        Self {
            client,
            documents: HashMap::new(),
            packages: Packages::new(Library::Asked, cache),
            offered: Offered::default(),
            colored: Colored::default(),
            previews: Previews::default(),
        }
    }

    /// Takes the files of the program, in place of those from before. What is parsed already stays so.
    pub fn give(&mut self, project: Arc<Project>) {
        self.packages.give(project);
    }

    /// Takes what somebody has found out by checking the files as they are now, with [`check`](mosaic_check::check) or
    /// [`diagnose`](mosaic_check::diagnose), so that it isn't done again.
    pub fn give_checked(&mut self, checked: &Arc<Checked>) {
        self.packages.give_checked(checked);
    }

    /// Takes a message of the language server protocol, and gives those that are sent for it: one answer to a request, and nothing
    /// for a notification.
    ///
    /// It knows what a page asks: `hover`, `definition`, `typeDefinition`, `completion` and `signatureHelp` of a `textDocument`,
    /// `completionItem/resolve`, and `workspace/textDocumentContent` for the library.
    pub fn ask(&mut self, message: Json) -> Vec<Json> {
        let id = message.get("id").filter(|id| **id != Json::Null);
        let (id, reply) = match (message.get("method").and_then(Json::as_str), id) {
            (Some(method), Some(id)) => {
                let params = message.get("params").unwrap_or(&Json::Null);
                // Nobody can say in the middle of an answer that it isn't wanted any more.
                let reply = requests::reply_here(self, method, params, &AtomicBool::new(false));
                (id, reply.unwrap_or_else(|| Err(requests::unknown(method))))
            }
            (Some(_), None) => return Vec::new(),
            (None, id) => {
                let problem = Problem::Misplaced("a message needs a `method`".into());
                (id.unwrap_or(&Json::Null), Err(problem))
            }
        };
        self.packages.iter_mut().for_each(Package::clean);
        vec![answer(id, reply)]
    }

    /// The answer to a request about documents. The work ends early when `stop` becomes true.
    pub(crate) fn reply(&mut self, method: &str, params: &Json, stop: &AtomicBool) -> Reply {
        requests::reply(self, method, params, stop)
    }
}

/// The message that answers a request.
pub(crate) fn answer(id: &Json, reply: Reply) -> Json {
    let (key, value) = match reply {
        Ok(result) => ("result", result),
        Err(problem) => ("error", problem.json()),
    };
    obj! { "jsonrpc" => "2.0", "id" => id.clone(), key => value }
}
