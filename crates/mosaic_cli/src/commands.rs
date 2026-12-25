//! Every command, described as data. To add one, write its function and its entry here; help, completions and suggestions
//! for misspelled words follow.

mod about;
mod agents;
mod bind;
mod build;
mod check;
mod dependencies;
mod languages;
mod lsp;
mod package;
mod run;
mod seeing;
mod test;

use crate::arguments::{Argument, Command, Opt, Value};
use crate::complete;

/// Which package `add`, `remove`, `update` and `languages` are about.
const IN: Opt = Opt {
    name: "in",
    letter: None,
    about: "The folder of the package. Without it, the package around the current folder",
    value: Some(Value::Folder),
};

const TREE: [Opt; 1 + seeing::AROUND] = seeing::options([Opt {
    name: "source",
    letter: None,
    about: "Also says where each view is in the source",
    value: None,
}]);
/// How much `check` and `fix` say.
const LIMIT: Opt = Opt {
    name: "limit",
    letter: None,
    about: "How many problems to show, or `all`. Without it, 50",
    value: Some(Value::Word("number", || {
        vec![("all".into(), String::new())]
    })),
};

/// All commands, in the order in which somebody meets them.
pub const COMMANDS: &[Command] = &[
    Command {
        name: "new",
        about: "Makes a package to start from",
        details: "The package gets the name of the folder. `app` is for windows and the web, `site` has pages with addresses, \
                  `terminal` runs in a terminal, and `library` is for components that others use.",
        arguments: &[Argument {
            name: "folder",
            about: "Where it goes. The folder has to be new or empty",
            value: Value::Folder,
            needed: true,
            many: false,
        }],
        options: &[Opt {
            name: "template",
            letter: Some('t'),
            about: "What to start from. Without it, an app",
            value: Some(Value::Choice(mosaic_tools::new::NAMES)),
        }],
        example: "mosaic new garden --template app",
        run: package::new,
    },
    Command {
        name: "run",
        about: "Runs a program, and shows every change of its files at once",
        details: "The program goes on with the state that it had when a file changes. What is wrong with the files lies over it until it \
                  is corrected. A program without an `app` shows its component `App`, or \
                  the only one that it exports.\n\n\
                  It keeps its files and what it has stored apart from those of the same program when it is installed: in \
                  `mosaic/run` where the system keeps the data of programs, or in the folder that `MOSAIC_DATA` names. What it prints \
                  is shown at its end, or goes straight to standard error if that isn't a terminal. When standard output isn't one, only \
                  the first picture is written, as text.",
        arguments: &[Argument {
            name: "path",
            about: "A package or a file. Without it, the package around the current folder",
            value: Value::Path,
            needed: false,
            many: false,
        }],
        options: &[
            Opt {
                name: "target",
                letter: Some('t'),
                about: "Where it runs. `web` gives a page to browsers on this computer",
                value: Some(Value::Choice(run::TARGETS)),
            },
            Opt {
                name: "port",
                letter: None,
                about: "The port for `web`. Without it, a free one from 4400 on",
                value: Some(Value::Word("number", Vec::new)),
            },
        ],
        example: "mosaic run examples/files.mos --target terminal",
        run: run::run,
    },
    Command {
        name: "build",
        about: "Makes something to ship",
        details: "Builds for each target of the `app` that can be built on this computer: the web, its own system and terminals. The result \
                  goes into `dist` in the package, with a folder for each. A single file gets a folder with its name in there. What was built before is \
                  replaced at the end, and only if everything worked. Files that somebody else has put there stay.",
        arguments: &[Argument {
            name: "path",
            about: "A package or a file. Without it, the package around the current folder",
            value: Value::Path,
            needed: false,
            many: false,
        }],
        options: &[
            Opt {
                name: "target",
                letter: Some('t'),
                about: "What to build for. Without it, all targets of the app that can be built",
                value: Some(Value::Choice(mosaic_tools::build::TARGETS)),
            },
            Opt {
                name: "optimize",
                letter: None,
                about: "What matters most. Without it, what the app says",
                value: Some(Value::Choice(mosaic_tools::build::LEVELS)),
            },
            Opt {
                name: "out",
                letter: Some('o'),
                about: "The folder for the result, which has to be new, empty or from an earlier build. Without `--target`, each \
                        target gets a folder in it",
                value: Some(Value::Folder),
            },
            Opt {
                name: "develop",
                letter: None,
                about: "For looking for mistakes: readable, with a map to the source",
                value: None,
            },
            Opt {
                name: "base",
                letter: None,
                about: "The path of the page on its server, if it isn't `/`: `/shop/`",
                value: Some(Value::Word("path", Vec::new)),
            },
            Opt {
                name: "offline",
                letter: None,
                about: "Download nothing. What is missing then is left out or an error",
                value: None,
            },
            Opt {
                name: "lib",
                letter: None,
                about: "Make a library of what the package exports, for programs that can call C: one that is loaded, one that becomes a part of \
                        a program, and the header for both",
                value: None,
            },
            Opt {
                name: "explain-size",
                letter: None,
                about: "Say what takes the space",
                value: None,
            },
        ],
        example: "mosaic build examples/mail --target web",
        run: build::build,
    },
    Command {
        name: "check",
        about: "Reports problems, with fixes",
        details: "Checks all of a package, with what it depends on. For a file of a package, its problems come first.",
        arguments: &[Argument {
            name: "path",
            about: "A package or a file. Without it, the package around the current folder",
            value: Value::Path,
            needed: false,
            many: false,
        }],
        options: &[
            Opt {
                name: "watch",
                letter: Some('w'),
                about: "Checks again whenever a file changes. With `--json`, each answer is one line",
                value: None,
            },
            LIMIT,
        ],
        example: "mosaic check examples/mail --watch",
        run: check::check,
    },
    Command {
        name: "test",
        about: "Runs the tests of a program",
        details: "Runs the `test` blocks of a package, each in a program of its own that has no window, no network and no files, and whose \
                  clock stands still. For each that fails, it says where, what both sides of a comparison were, what was printed, \
                  and what was on the screen. A program with errors isn't tested.\n\n\
                  If what stands first isn't a file or folder, it is the filter: `mosaic test \"adds a row\"`.",
        arguments: &[
            Argument {
                name: "path",
                about: "A package, or a file or folder in one, for only the tests in there. Without it, the package around the current folder",
                value: Value::Path,
                needed: false,
                many: false,
            },
            Argument {
                name: "filter",
                about: "Only tests that have this in their name",
                value: Value::Word("filter", Vec::new),
                needed: false,
                many: false,
            },
        ],
        options: &[Opt {
            name: "watch",
            letter: Some('w'),
            about: "Tests again whenever a file changes. With `--json`, each answer is one line",
            value: None,
        }],
        example: "mosaic test examples/todo.mos",
        run: test::test,
    },
    Command {
        name: "fix",
        about: "Makes every fix that is certain",
        details: "Checks and fixes until nothing is left that has a certain fix. Files that others changed in the meantime are left \
                  alone, and so are packages from repositories. A file that could be parsed can be parsed afterwards.",
        arguments: &[Argument {
            name: "path",
            about: "A package or a file. Without it, the package around the current folder",
            value: Value::Path,
            needed: false,
            many: false,
        }],
        options: &[
            Opt {
                name: "all",
                letter: Some('a'),
                about: "Also makes fixes that are only likely. Look at the changes afterwards",
                value: None,
            },
            LIMIT,
        ],
        example: "mosaic fix",
        run: check::fix,
    },
    Command {
        name: "fmt",
        about: "Formats files",
        details: "There is one form for everybody and nothing to configure. A file with mistakes in how it is written is left alone.",
        arguments: &[Argument {
            name: "path",
            about: "Files and folders, or `-` for standard input. Without it, the package around the current folder",
            value: Value::Path,
            needed: false,
            many: true,
        }],
        options: &[Opt {
            name: "check",
            letter: None,
            about: "Changes nothing, and reports what isn't formatted",
            value: None,
        }],
        example: "mosaic fmt src",
        run: package::fmt,
    },
    Command {
        name: "tree",
        about: "Shows what is on the screen as text, with what people will have trouble with",
        details: "Each view is a line with its name, role, words, place, size and state, so it says nearly everything that a picture \
                  does. A component is shown by itself: properties that nobody gives get samples, and nothing reaches the network, \
                  files or the clock.",
        arguments: &[seeing::WHAT],
        options: &TREE,
        example: "mosaic tree src/cards.mos:InviteRow --size 390,1280x800 --dark",
        run: seeing::tree,
    },
    Command {
        name: "add",
        about: "Adds a dependency",
        details: "Writes it into `mosaic.toml`, and its commit and the hash of its files into `mosaic.lock`. For a repository, the \
                  newest version is used, or the newest that begins with the numbers after `@`. If the package is there \
                  already, its version changes.",
        arguments: &[Argument {
            name: "place",
            about: "A folder, or the address of a Git repository: `../charts`, `github.com/ana/charts`, `github.com/ana/charts@2.1`",
            value: Value::Folder,
            needed: true,
            many: false,
        }],
        options: &[
            Opt {
                name: "name",
                letter: None,
                about: "How imports name it. Without it, the name of the package",
                value: Some(Value::Word("name", Vec::new)),
            },
            IN,
        ],
        example: "mosaic add github.com/ana/charts@2",
        run: dependencies::add,
    },
    Command {
        name: "remove",
        about: "Removes dependencies",
        details: "Takes them out of `mosaic.toml`, and what nobody needs then out of `mosaic.lock`. `mosaic check` finds the \
                  imports that are left.",
        arguments: &[Argument {
            name: "name",
            about: "Names in `[dependencies]`",
            value: Value::Word("name", complete::dependencies),
            needed: true,
            many: true,
        }],
        options: &[IN],
        example: "mosaic remove charts",
        run: dependencies::remove,
    },
    Command {
        name: "update",
        about: "Takes the newest versions of dependencies",
        details: "Those with the same first number are compatible, and others only come with `--newest`. A dependency that is a \
                  folder has no versions.",
        arguments: &[Argument {
            name: "name",
            about: "Names in `[dependencies]`. Without any, all of them",
            value: Value::Word("name", complete::dependencies),
            needed: false,
            many: true,
        }],
        options: &[
            Opt {
                name: "newest",
                letter: None,
                about: "Also takes versions that aren't compatible. Run `mosaic check` afterwards",
                value: None,
            },
            IN,
        ],
        example: "mosaic update charts --newest",
        run: dependencies::update,
    },
    Command {
        name: "bind",
        about: "Writes the declarations for a C library or a package from npm",
        details: "A library is a header, such as `sqlite3.h`, or a package that is in `node_modules`, such as `marked`. What isn't certain \
                  gets a comment that begins with `Check:` and says what to look at. Without `--out`, the declarations go to standard \
                  output. A file that is there already stays as it is.\n\n\
                  In names, `*` stands for any characters. Headers are read with the C compiler of the system. Nothing is downloaded, and \
                  nothing of the library is run.",
        arguments: &[Argument {
            name: "library",
            about: "`sqlite3.h`, a header of your own such as `native/tiny.h`, or `marked`",
            value: Value::PathOr("library", Vec::new),
            needed: true,
            many: false,
        }],
        options: &bind::OPTIONS,
        example: "mosaic bind zlib.h --link z --only 'crc32,gz*' --out src/zlib.mos",
        run: bind::bind,
    },
    Command {
        name: "languages",
        about: "Shows into which languages a program is translated, and what is missing",
        details: "The translations are in `languages/de.toml`, next to `mosaic.toml`. For a language, it shows each text without a \
                  translation: where it is, what it is for, what stands around it, which forms it needs for numbers, and how it was \
                  translated before somebody changed it.",
        arguments: &[Argument {
            name: "language",
            about: "The one to look at, such as `de` or `pt-BR`. Without it, all of them",
            value: Value::Word("language", complete::languages),
            needed: false,
            many: false,
        }],
        options: &[
            Opt {
                name: "add",
                letter: None,
                about: "Makes the file for a language, with all texts to be filled in. If there is one, adds what is missing in it",
                value: Some(Value::Word("language", complete::all_languages)),
            },
            Opt {
                name: "tidy",
                letter: None,
                about: "Takes out translations of texts that aren't in the program any more. One stays if a text without a \
                        translation is close to it",
                value: None,
            },
            IN,
        ],
        example: "mosaic languages --add de",
        run: languages::languages,
    },
    Command {
        name: "outline",
        about: "Shows what a package has, in as few words as possible",
        details: "Components with their properties and events, services, types, functions and tokens of themes.",
        arguments: &[Argument {
            name: "path",
            about: "A package or a file. Without it, the package around the current folder",
            value: Value::Path,
            needed: false,
            many: false,
        }],
        options: &[],
        example: "mosaic outline examples/mail",
        run: about::outline,
    },
    Command {
        name: "docs",
        about: "Finds and shows documentation of the library and the package",
        details: "A name shows everything about it: `Button`, `List.sorted`, `color.accent`. Other words find what they describe. \
                  `tokens` lists the tokens of the theme, and nothing gives all names.",
        arguments: &[Argument {
            name: "words",
            about: "A name, or what it should do",
            value: Value::Word("words", complete::names),
            needed: false,
            many: true,
        }],
        options: &[],
        example: "mosaic docs pick a date",
        run: about::docs,
    },
    Command {
        name: "icons",
        about: "Finds icons by meaning",
        details: "In a program, the icon `trash` is written `Icon(.trash)`.",
        arguments: &[Argument {
            name: "words",
            about: "What the icon shows or means",
            value: Value::Word("words", Vec::new),
            needed: true,
            many: true,
        }],
        options: &[],
        example: "mosaic icons delete",
        run: about::icons,
    },
    Command {
        name: "explain",
        about: "Says what a code in a message means, with a wrong and a right example",
        details: "The first part of a code lists all codes with it, and nothing lists all there are.",
        arguments: &[Argument {
            name: "code",
            about: "Such as `type.mismatch`, or the first part of it",
            value: Value::Word("code", complete::codes),
            needed: false,
            many: false,
        }],
        options: &[],
        example: "mosaic explain type.mismatch",
        run: about::explain,
    },
    Command {
        name: "doctor",
        about: "Shows what is installed that Mosaic can use, and how to get what is missing",
        details: "",
        arguments: &[],
        options: &[],
        example: "mosaic doctor",
        run: about::doctor,
    },
    Command {
        name: "lsp",
        about: "Runs the language server, which editors start by themselves",
        details: "It speaks the Language Server Protocol over standard input and output. `editors/README.md` in the repository of \
                  Mosaic tells how to set up Visual Studio Code, Neovim, Helix, Zed and Sublime Text.",
        arguments: &[],
        options: &[Opt {
            name: "stdio",
            letter: None,
            about: "Changes nothing. Some editors say this to every server",
            value: None,
        }],
        example: "mosaic lsp",
        run: lsp::lsp,
    },
    Command {
        name: "mcp",
        about: "Runs the server for coding agents, which they start by themselves",
        details: "It speaks the Model Context Protocol over standard input and output. An agent needs these lines, in the file where it \
                  keeps its servers: `{\"mcpServers\": {\"mosaic\": {\"command\": \"mosaic\", \"args\": [\"mcp\"]}}}`\n\n\
                  It reads nothing outside of the folder. If the agent doesn't start it in the project, name the folder after `mcp`.\n\n\
                  With `--http` it is for agents on this computer that can only connect to an address. Who has the address can use the \
                  server, so give it to nobody else.",
        arguments: &[Argument {
            name: "folder",
            about: "The project. Without it, the current folder, or the package around it",
            value: Value::Folder,
            needed: false,
            many: false,
        }],
        options: &[
            Opt {
                name: "http",
                letter: None,
                about: "Serves over HTTP at this port instead, and prints the address. 0 takes a free port",
                value: Some(Value::Word("port", Vec::new)),
            },
            Opt {
                name: "key",
                letter: None,
                about: "The end of the address, so that it stays the same. Without it, it is a new random word each time",
                value: Some(Value::Word("word", Vec::new)),
            },
        ],
        example: "mosaic mcp",
        run: agents::mcp,
    },
    Command {
        name: "skills",
        about: "Shows the guides for coding agents, or puts them where agents look for them",
        details: "The guides are about this version of Mosaic. Run it again after an update: guides that nobody has changed are replaced.\n\n\
                  They go into `.agents/skills`, which most agents read, and into `.claude/skills` for Claude Code. If the folder has \
                  `.junie` or `.cline`, they go in there, too. For other agents, name the folder where they keep their skills: if it is \
                  called `skills`, the guides go straight into it.",
        arguments: &[],
        options: &[Opt {
            name: "install",
            letter: None,
            about: "A project, or your home folder for all projects",
            value: Some(Value::Folder),
        }],
        example: "mosaic skills --install .",
        run: agents::skills,
    },
    Command {
        name: "completions",
        about: "Prints a script that completes commands in a shell",
        details: "For bash, add this to `~/.bashrc`: `source <(mosaic completions bash)`\n\n\
                  For zsh, add this to `~/.zshrc`, below `compinit`: `source <(mosaic completions zsh)`\n\n\
                  For fish, run this once: `mosaic completions fish > ~/.config/fish/completions/mosaic.fish`",
        arguments: &[Argument {
            name: "shell",
            about: "`bash`, `zsh` or `fish`",
            value: Value::Choice(complete::SHELLS),
            needed: true,
            many: false,
        }],
        options: &[],
        example: "mosaic completions bash",
        run: complete::script,
    },
    Command {
        name: "help",
        about: "Shows all commands, or how one is used",
        details: "",
        arguments: &[Argument {
            name: "command",
            about: "The command to show",
            value: Value::Word("command", complete::commands),
            needed: false,
            many: false,
        }],
        options: &[],
        example: "mosaic help check",
        run: about::help,
    },
];
