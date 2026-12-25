# mosaic_mcp

The server of Mosaic for coding agents, which they start with `mosaic mcp`, and the guides that they read, which `mosaic skills` shows and
installs. What both do is described in [`docs/design/tools.md`](../../docs/design/tools.md).

```rust
// Serves the agent that has started this program, over standard input and output.
let project = mosaic_mcp::Project::new(".".as_ref())?;
mosaic_mcp::run(project)?;
```

`serve(input, output, project)` does the same with any other pair of streams, which is what the tests use, and
`serve_http(&listener, &key, project)` over HTTP.

## Setting it up

Most agents take these lines, each in a file of its own, such as `.mcp.json` in the project:

```json
{ "mcpServers": { "mosaic": { "command": "mosaic", "args": ["mcp"] } } }
```

Agents that don't start their servers in the project need its folder after `mcp`. Without it, the server takes the project that some of
them name in a variable, and else the folder where it was started. If that is the folder of a plugin, a home folder or the whole disk,
the first whole path in a call decides: the repository around it is the project from then on. `mosaic check --edited` answers their hooks
(`src/edited.rs`). `mosaic mcp --http 8000` is for those that can only
connect to an address, and prints it: `http://127.0.0.1:8000/` with a random word behind it, which is another one each time.
`--key <word>` chooses the word, for an address that stays the same in the settings of an agent.

## Parts

| Module | Has |
|---|---|
| `protocol` | Messages, and the two ways in which clients say which revision they speak |
| `server` | What each request gives, and the thread that does the work of the tools |
| `stdio`, `http` | How messages come and go |
| `tools` | The tools: descriptions, parameters, and which function of `mosaic_tools` does it |
| `seeing` | What `tree`, `render`, `why` and `diff` show, on a stage of `mosaic_tools` |
| `problems` | What `check` answers |
| `project` | Open packages, and the folder that nothing leaves |
| `skills` | The guides in `skills/`, which `build.rs` puts into the program |
| `install` | Copies of them in the folders of agents |
| `settings` | The server in the settings of programs without plugins |
| `edited` | What hooks hear after each change |

## How it works

**The protocol** is that of July 2026 (`2026-07-28`), in which every request stands for itself, and the extension of it for skills. Clients
that begin with `initialize` get the revision of 2025-11-25, 2025-06-18 or 2024-11-05. No request needs anything that another one has left
behind, so both kinds go through the same code.

**One thread does the work of all tools**, one call after the other, because they share the packages that are open, and because `check`
after `fix` has to see what `fix` has written. Everything else is answered at once, and calls that wait can be canceled. Four packages stay
open. Before each call it is looked which files have changed.

**Words are expensive.** The descriptions of all tools are in every request that an agent makes, so they say only what a model can't guess:
1,060 tokens with the instructions. The answers are those of the commands, except for `check`, which leaves out frames and marks and so needs
30 percent less. No text has more than 32,000 bytes. `npm run tokens` in `tests/client` counts all of it.

**Nothing from outside of the project** gets into an answer. An agent often may read less than the programs that it starts, and with HTTP
everybody who has the address can ask. So paths, links, and folders that a `mosaic.toml` names have to stay in the folder of the server;
otherwise the call fails and says that a person can choose a wider one. The exception are packages from repositories, which are copies.
Like `mosaic check`, a call can fetch those, and write `mosaic.lock`.

**HTTP** is only for programs on the same computer that know the address. The server listens at 127.0.0.1, and its address ends with a key:
128 random bits from the system, or the word that somebody has chosen. Without it, a request gets a 404, and neither the answer nor the time
that it takes tells how much of the key was right. With it, the server also wants its own name in `Host`, and refuses requests from pages in
a browser (`Origin`). Other people on the computer can often see the command lines of all programs, and so a key that comes with `--key`.

**Pictures** have at most 2000 pixels on a side. A larger window gets fewer pixels for each px, and the answer says so, and that a part of
it, as a `component` of its own, can be seen better. Before each picture is a text with its name, its problems, and what was made up. What
the program shows from files and addresses isn't loaded, and the text says that its place is left empty.

**Mistakes in calls** are answers and not errors of the protocol, because only answers reach the model, which can then correct them.
Parameters that don't exist are such a mistake, too: who writes `limits` believes that it does something.

## Adding a tool

Write its function and its entry in `TOOLS`. A tool gives a list of blocks: `text` makes one, and for a picture see `render`. One that runs
the program, such as `try`, belongs into `seeing`, which has the parameters for what is around it. Then run `npm run tokens`, and shorten
the description.

## Tests

`cargo test -p mosaic_mcp` has the server answer whole, broken, huge and simultaneous requests over both transports, tries to get at files
outside of the project, and installs guides into temporary folders. `tests/client` uses the official clients from npm, which stay outside
of the repository: `npm ci && npm test`, after `cargo build -p mosaic_cli`.
