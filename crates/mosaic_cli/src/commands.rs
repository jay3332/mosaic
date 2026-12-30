//! Every command, described as data. To add one, write its function and its entry here; help, completions and suggestions
//! for misspelled words follow.

mod about;
mod agents;
mod audit;
mod bind;
mod build;
mod check;
mod dependencies;
mod diff;
mod languages;
mod live;
mod lsp;
mod package;
mod profile;
mod prove;
mod render;
mod run;
mod seeing;
mod states;
mod test;
mod trying;
mod why;

use crate::arguments::{Argument, Command, Opt, Value};
use crate::complete;

/// Which package `add`, `remove`, `update` and `languages` are about.
const IN: Opt = Opt {
    name: "in",
    letter: None,
    about: "The folder of the package. Without it, the package around the current folder",
    value: Some(Value::Folder),
};

/// How much `check`, `fix` and `fmt` say.
const LIMIT: Opt = Opt {
    name: "limit",
    letter: None,
    about: "How many problems to show, or `all`. Without it, 50",
    value: Some(Value::Word("number", || {
        vec![("all".into(), String::new())]
    })),
};

const TREE: [Opt; 3 + seeing::AROUND] = seeing::options([
    seeing::TEST,
    Opt {
        name: "source",
        letter: None,
        about: "Also says where each view is in the source",
        value: None,
    },
    seeing::LIVE,
]);

const RENDER: [Opt; 4 + seeing::AROUND] = seeing::options([
    seeing::TEST,
    Opt {
        name: "target",
        letter: Some('t'),
        about: "Shows it as a display with 16 bits for each pixel does: the C of `mosaic build --target device` runs on this computer. \
                `--size` is that of the display, usually 320x240",
        value: Some(Value::Choice(&["device"])),
    },
    Opt {
        name: "out",
        letter: Some('o'),
        about: "A PNG file, or a folder for one file for each picture, or `-` for standard output",
        value: Some(Value::Path),
    },
    seeing::LIVE,
]);

const STATE: [Opt; 1 + seeing::AROUND] = seeing::options([seeing::LIVE]);

const LOG: [Opt; 2] = [
    seeing::LIVE,
    Opt {
        name: "since",
        letter: None,
        about: "Only the last part: `30s`, `500ms`, `5min`",
        value: Some(Value::Word("time", Vec::new)),
    },
];

const TRY: [Opt; 6 + seeing::AROUND] = seeing::options([
    seeing::LIVE,
    FROM,
    Opt {
        name: "go-on",
        letter: None,
        about: "Goes on after an action that can't be done",
        value: None,
    },
    Opt {
        name: "tree",
        letter: None,
        about: "Also shows everything that is on the screen at the end, as `mosaic tree` does",
        value: None,
    },
    Opt {
        name: "render",
        letter: None,
        about: "Makes a picture at the `end`, or one of the start and what is there after `each` action",
        value: Some(Value::Choice(&["end", "each"])),
    },
    Opt {
        name: "out",
        letter: Some('o'),
        about: "Where pictures go: a PNG file, or a folder for one file for each. Usually into the folder `.mosaic` of the package",
        value: Some(Value::Path),
    },
]);

const FROM: Opt = Opt {
    name: "from",
    letter: Some('f'),
    about: "Reads actions from a file, one in a line, or from standard input for `-`",
    value: Some(Value::Path),
};

const PROFILE: [Opt; 2 + seeing::AROUND] = seeing::options([
    FROM,
    Opt {
        name: "all",
        letter: Some('a'),
        about: "Lists each place and each function, and not only those with a large part",
        value: None,
    },
]);

const WHY: [Opt; 1 + seeing::AROUND] = seeing::options([Opt {
    name: "updates",
    letter: Some('u'),
    about: "Does this instead, and says which views were updated and what caused it: `click button \"More\"`",
    value: Some(Value::Each("actions")),
}]);

/// All commands, in the order in which somebody meets them.
pub const COMMANDS: &[Command] = &[
    Command {
        name: "new",
        about: "Makes a package to start from",
        details: "The package gets the name of the folder. `app` is for windows and the web, `site` has pages with addresses, \
                  `terminal` runs in a terminal, `tool` is for the command line, `game` is one with a world that goes on in steps, and \
                  `library` is for components that others use.",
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
                        a program, and the header for both. With `--target android` or `ios`, an `.aar` or an `.xcframework` with a view for apps, \
                        and with `--target web`, elements for any page, as a package for npm",
                value: None,
            },
            #[cfg(feature = "quick")]
            Opt {
                name: "quick",
                letter: None,
                about: "Make a program for the command line without a C compiler, which is faster to build and slower to run. Not every program \
                        can be made this way yet",
                value: None,
            },
            Opt {
                name: "explain-size",
                letter: None,
                about: "Say what takes the space, and what asks for it",
                value: None,
            },
            Opt {
                name: "max-script",
                letter: None,
                about: "Build no page whose script is larger, and say what needs it: `4kB`, `12.5kB`, or `0` for a page without a script. \
                        `max_script` in `mosaic.toml` does the same for every build",
                value: Some(Value::Word("size", || {
                    vec![("0".to_owned(), "No script at all".to_owned())]
                })),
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
            Opt {
                name: "edited",
                letter: None,
                about: "For the hooks of programs for agents: reads from standard input which files were just changed, and answers with \
                        their problems in the form that the program knows",
                value: None,
            },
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
        name: "prove",
        about: "Decides whether what a program says about itself always holds",
        details: "Looks at each `assert` in a `spec`, and at each version of a kernel. The answer is `proved` for every size, text and \
                  state, `refuted` with an example that was run, or `unknown` with the place that makes it hard. A program with errors \
                  isn't looked at.",
        arguments: &[Argument {
            name: "path",
            about: "A package, or a file or folder in one, for only what is in there. Without it, the package around the current folder",
            value: Value::Path,
            needed: false,
            many: false,
        }],
        options: &[Opt {
            name: "watch",
            letter: Some('w'),
            about: "Does it again whenever a file changes. With `--json`, each answer is one line",
            value: None,
        }],
        example: "mosaic prove examples/invite_row.mos",
        run: prove::prove,
    },
    Command {
        name: "audit",
        about: "Says for each criterion of WCAG what is wrong, what holds and what a person has to look at",
        details: "The compiler decides some criteria. Others are tried in the running program: as it starts and at the end of each test, \
                  wide and narrow, light and dark, with large text, with more space between letters, with the pointer and with the Tab \
                  key. For the rest it asks. What it only advises breaks nothing. In a package it writes \
                  `audit.md`, where people answer the questions, and `audit.json` for programs. An answer counts until what it is about \
                  changes. `[standards]` in `mosaic.toml` says which version of WCAG is meant, or it is 2.2 AA.",
        arguments: &[Argument {
            name: "path",
            about: "A package or a file. Without it, the package around the current folder",
            value: Value::Path,
            needed: false,
            many: false,
        }],
        options: &[Opt {
            name: "complete",
            letter: None,
            about: "Ends with 1 while questions are open, for a check before a release",
            value: None,
        }],
        example: "mosaic audit examples/mail",
        run: audit::audit,
    },
    Command {
        name: "states",
        about: "Lists the states that a component can be in, and what leads from one to another",
        details: "They are found without running the program, so these are all that there are, or the answer says where there may be \
                  more. States that are alike in what the program asks for are one. `perhaps` is a way that isn't there in each of \
                  them, or of which that isn't known. It also says out of which states nothing leads.",
        arguments: &[Argument {
            name: "component",
            about: "A component, `file.mos:Component`, or a file with only one",
            value: Value::PathOr("component", complete::components),
            needed: true,
            many: false,
        }],
        options: &[Opt {
            name: "as",
            letter: None,
            about: "Writes a drawing for Graphviz, or for Mermaid, which Markdown can have",
            value: Some(Value::Choice(&["dot", "mermaid"])),
        }],
        example: "mosaic states examples/checkout.mos",
        run: states::states,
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
        options: &[
            Opt {
                name: "check",
                letter: None,
                about: "Changes nothing, and reports what isn't formatted",
                value: None,
            },
            LIMIT,
        ],
        example: "mosaic fmt src",
        run: package::fmt,
    },
    Command {
        name: "run",
        about: "Runs a program, and shows each change that is saved",
        details: "State stays where the changed program still has a place for it. What is wrong lies over the program until it is \
                  corrected. Ctrl+C or closing the window ends it. In a terminal, `q` does too, unless the program uses it. With \
                  `--json`, each thing that happens is a line.\n\n\
                  Without a display it runs in the terminal. There, what it prints is shown at its end, or goes straight to standard \
                  error if that is somewhere else. When standard output isn't a terminal, only the first picture is written, as text.\n\n\
                  While it runs, `mosaic tree`, `render`, `try`, `state` and `log` can look at it and use it, and `mosaic apps` lists all that run. \
                  Only programs of the same user can. With `--hidden`, nobody else sees it.\n\n\
                  A program for the command line, whose `app` has `run`, runs once and right here: `mosaic run lines.mos -- --most 20`. What \
                  stands after `--` is for the program, and the command ends with its code. Paths of files begin in the current folder then.\n\n\
                  With `--target device`, the C of `mosaic build --target device` runs on this computer, and a window has what the display \
                  of a board would show. The mouse is a finger. Tab, Shift+Tab, Enter, Escape, the arrows and letters are the keys of a \
                  board that has some. Each change begins the program anew, and what is wrong is told in the terminal, while the program \
                  before it goes on. It needs GCC or Clang.\n\n\
                  It keeps its files and what it has stored apart from those of the finished program, and from those of the same program \
                  in another folder: in `mosaic/run` where the system keeps the data of programs, or in the folder that `MOSAIC_DATA` names.",
        arguments: &[seeing::WHAT],
        options: &run::OPTIONS,
        example: "mosaic run examples/todo.mos",
        run: run::run,
    },
    Command {
        name: "apps",
        about: "Lists the programs that are running and can be looked at and used",
        details: "Each has a number, by which `mosaic tree`, `render`, `try`, `state` and `log` take it, a name, where it is shown, since when it \
                  runs, and where it is from. A number is never given to another program, but a program that is started again from the \
                  same place has its number again.",
        arguments: &[],
        options: &[],
        example: "mosaic apps",
        run: live::apps,
    },
    Command {
        name: "state",
        about: "Shows and sets the state of a program",
        details: "Without a component, it shows everything of the program itself that has a state. A component is named as the actions of \
                  `mosaic try` do: `Row` for all of them, `Row[2]` for one, and `Row[2].draft` for one state. Values are written as in \
                  Mosaic, and can be set as they are written, or as JSON. A program that is shown by itself starts anew each time, so \
                  there `--after` is what comes before.",
        arguments: &[
            seeing::WHAT,
            Argument {
                name: "component",
                about: "A component or a service, and each state to set in quotes: `'filter = .mine'`",
                value: Value::Word("component", Vec::new),
                needed: false,
                many: true,
            },
        ],
        options: &STATE,
        example: "mosaic state 1 Board 'filter = .mine'",
        run: live::state,
    },
    Command {
        name: "log",
        about: "Shows what has happened in a program that is running",
        details: "Each line says when, what a person or a tool did or what else set the program going, such as a timer, how many views got \
                  something new, and how long the code took. Below it are states with their values before and after, and events that \
                  components have sent. Requests, stored values, printed lines, a stop, and frames that came late have lines too. What \
                  comes again directly after itself, such as each key in a field, is one line.\n\n\
                  A program notes this from the first time on that a tool looks at it, and until ten minutes after the last one. So ask \
                  `mosaic log 1` before somebody shows you something, and once more after it. What is typed into a field for a password \
                  is `•••`.",
        arguments: &[seeing::WHAT],
        options: &LOG,
        example: "mosaic log 1 --since 30s",
        run: live::log,
    },
    Command {
        name: "tree",
        about: "Shows what is on the screen as text, with what people will have trouble with",
        details: "Each view is a line with its name, role, words, place, size and state, so it says nearly everything that a picture \
                  does. A component is shown by itself: properties that nobody gives get samples, and nothing reaches the network, \
                  files or the clock. A program that is running is shown as it is at that moment, and goes on.\n\n\
                  `--test \"a long name\"` shows what a test has on the screen at its end, or where it fails, with the reason and the exit \
                  code 1. If a component is named too, only the first one of these in each window that the test has rendered. The test \
                  runs as with `mosaic test`, and what comes after it is up to the options: `--size` changes the size of its windows then, \
                  as `resize` does, `--text-scale` that of text, and `--dark` their colors. Only `--theme` counts from its start. Properties, stand-ins, \
                  language and time are up to the test.",
        arguments: &[seeing::WHAT],
        options: &TREE,
        example: "mosaic tree src/cards.mos:InviteRow --size 390,1280x800 --dark",
        run: seeing::tree,
    },
    Command {
        name: "render",
        about: "Makes a picture of a component or the app",
        details: "Several sizes, or light and dark, come into one picture with labels. It is at most 1568 pixels wide and high, which \
                  is what coding agents see well, unless `--scale` says how large it is. Without `--out`, it goes into the folder \
                  `.mosaic` of the package, which Git leaves alone, and is shown at once in terminals that have pictures: Kitty, \
                  Ghostty, iTerm2, WezTerm, and those with Sixel. `--after` shows states: `--after '' --after 'hover button \"Save\"'` is \
                  one picture as it begins, and one with the mouse on the button. `--test \"a long name\"` shows the end of a test, so every \
                  state that a test reaches can be seen. Everything else is as in `mosaic tree`.\n\n\
                  `--terminal` shows the cells of a terminal, 80 by 24 of them if there is no `--size`. A program that is only made for \
                  terminals is always shown like that.\n\n\
                  `--target device` shows a whole program as it begins on a small device, painted by the C that runs there too. What a \
                  device can't do is an error.",
        arguments: &[seeing::WHAT],
        options: &RENDER,
        example: "mosaic render src/cards.mos:InviteRow --size 390,1280x800 --dark both",
        run: render::render,
    },
    Command {
        name: "try",
        about: "Uses a program as a person would, and shows what each action changes",
        details: "Actions have `;` or a line end between them: `click button \"Save\"`, `double_click`, `context_menu`, `hover`, `focus`, \
                  `type \"New item\" \"Buy milk\"`, `press shift+tab`, `shortcut s`, `pad south` for a gamepad, \
                  `hold right; wait 1s; release right` or `hold pad south` for what stays down, `drag slider \"Volume\" 100,0`, `scroll list 300`, `pinch image \"Plan\" 2`, \
                  `paste \"Hello\"`, `paste picture shot.png`, `drop #files file notes.txt`, `select \"Note\" 0,5`, \
                  `wait 1s`, `resize 390x844`, `back`, and `set count 3` for a property.\n\n\
                  A view is named by its role and what it is called, by one of both, or by `#id`. A number after it takes one of several: \
                  `button \"Delete\" 2`. Time stands still but for `wait`, and nothing reaches the network, files or the clock.\n\n\
                  `paste` gives a text in quotes, `file` with paths, or `picture` with the path of a PNG file to what has the focus, or to \
                  the view that is named before it: `paste \"Note\" \"Hello\"`. `drop` does the same with texts and files for the view under \
                  the mouse. `select` counts characters, and `select all` takes all of them.\n\n\
                  `wait text \"Saved\"` waits until something says this, `wait gone \"Loading\"` until nothing does any more, and `wait idle` \
                  until no request, motion or timer is left. Each takes ten seconds at most, or as long as it says: `wait idle 45s`.\n\n\
                  In a program that is running, everything happens as if a person did it, with a real clock, network and files.",
        arguments: &[
            seeing::WHAT,
            Argument {
                name: "actions",
                about: "What to do, in quotes for the shell",
                value: Value::Word("actions", Vec::new),
                needed: false,
                many: true,
            },
        ],
        options: &TRY,
        example: "mosaic try examples/todo.mos 'type \"New item\" \"Buy milk\"; press enter; click checkbox \"Buy milk\"'",
        run: trying::try_out,
    },
    Command {
        name: "why",
        about: "Says why a view looks as it does: what decides each value, and where that is written",
        details: "Lists everything that is said about a property, the strongest first: arguments, templates, the component's own root, \
                  the theme. For `width` and `height` it shows how the layout comes to them. Without a property, each that something \
                  is said about gets a line.\n\n\
                  A place in a file is enough: `mosaic why src/app.mos:41:12`. It shows the component that is written there, or what \
                  stands before the place: `mosaic why App src/row.mos:12`. A view is named as in `mosaic try`. What decides can \
                  depend on the size, on `--dark`, and on what is done before: `--after 'hover #save'`.",
        arguments: &[
            Argument {
                name: "what",
                about: "A place such as `src/app.mos:41:12`, or what to show, as in `mosaic tree`",
                value: Value::PathOr("what", complete::components),
                needed: true,
                many: false,
            },
            Argument {
                name: "view",
                about: "`#save`, `button \"Save\"` or a place, and then a property such as `background`. Without it, the outermost view",
                value: Value::Word("view", Vec::new),
                needed: false,
                many: true,
            },
        ],
        options: &WHY,
        example: "mosaic why examples/todo.mos 'button \"Add\"' background",
        run: why::why,
    },
    Command {
        name: "profile",
        about: "Says what the start and each action cost, and where",
        details: "A step is a call or one more round of a loop. Steps are the same each time and on each computer, so that you can compare \
                  them before and after a change. The times are only for comparing things with each other: a program that is built is \
                  many times faster than one that runs in a tool.\n\n\
                  For each place it says how much of the time it took, with what the library did for it, and how many steps. It also \
                  lists what ran again in views and gave the same as before. Which state caused an update is in `mosaic why --updates`.",
        arguments: &[
            Argument {
                name: "what",
                about: "A file, a component or `file.mos:Component`, or an address of the app such as `/users/1`. Without it, the app",
                value: Value::PathOr("what", complete::components),
                needed: false,
                many: false,
            },
            Argument {
                name: "actions",
                about: "What to do, as in `mosaic try`. Without it, only the start",
                value: Value::Word("actions", Vec::new),
                needed: false,
                many: true,
            },
        ],
        options: &PROFILE,
        example: "mosaic profile examples/todo.mos 'type \"New item\" \"Buy milk\"; press enter'",
        run: profile::profile,
    },
    Command {
        name: "diff",
        about: "Says what behaves differently since a commit",
        details: "Runs both versions and compares what they do, and not their text: properties and events, how each component looks at \
                  390, 768 and 1280 px in light and dark, with other values for its properties, and after what people can do there. \
                  Specs that promise less are a problem, and so is what stops now.\n\n\
                  First comes what is different although nobody has changed its source, because those are the accidents. \
                  Nothing in the repository is changed: the older version is in a folder for temporary files for a moment.",
        arguments: &[Argument {
            name: "since",
            about: "A commit, as Git names it: `main`, `v1.0.0`, `HEAD~2`. Without it, `HEAD`, which is the last commit",
            value: Value::Word("commit", Vec::new),
            needed: false,
            many: false,
        }],
        options: &[
            Opt {
                name: "component",
                letter: None,
                about: "Only this component, with everything that is different: `Card` or `src/cards.mos:Card`",
                value: Some(Value::Word("name", complete::components)),
            },
            IN,
        ],
        example: "mosaic diff main",
        run: diff::diff,
    },
    Command {
        name: "search",
        about: "Finds packages that others have made",
        details: "Looks in the list of packages for those that have all of the words in their name or in what they say about themselves. \
                  Without words, it shows all. A package gets into the list with a small file that somebody proposes for \
                  `github.com/jay3332/mosaic-packages`. `MOSAIC_PACKAGES` can name another list: the address of a repository or \
                  of a server with the files of one, or a folder, whose mistakes are told as well. `mosaic docs` finds what comes with Mosaic.",
        arguments: &[Argument {
            name: "words",
            about: "What the package should be about",
            value: Value::Word("words", Vec::new),
            needed: false,
            many: true,
        }],
        options: &[],
        example: "mosaic search charts",
        run: dependencies::search,
    },
    Command {
        name: "add",
        about: "Adds a dependency",
        details: "Writes it into `mosaic.toml`, and its commit and the hash of its files into `mosaic.lock`. For a repository, the \
                  newest version is used, or the newest that begins with the numbers after `@`. If the package is there \
                  already, its version changes.",
        arguments: &[Argument {
            name: "place",
            about: "A folder, the address of a Git repository, or a name that `mosaic search` finds: `../charts`, `github.com/ana/charts`, \
                    `github.com/ana/charts@2.1`, `charts`, `charts@2`",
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
                  `tokens` lists the tokens of the theme, and nothing gives all names. The guides for coding agents are here as well: `mosaic`, \
                  `mosaic-design`, `references/state.md`.",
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
        name: "share",
        about: "Prints a link that opens a program in the playground",
        details: "The whole program is in the link, so nothing is sent anywhere. A link has one file in it. Whoever opens it \
                  sees the program, and runs it with a press.",
        arguments: &[Argument {
            name: "file",
            about: "The file with the program",
            value: Value::Path,
            needed: true,
            many: false,
        }],
        options: &[],
        example: "mosaic share examples/counter.mos",
        run: about::share,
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
                  It reads nothing outside of the folder. If the agent starts it somewhere else, name the folder after `mcp`. \
                  Without that, in the folder of a plugin or in your own one, the first whole path that the agent gives decides.\n\n\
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
                  called `skills`, the guides go straight into it.\n\n\
                  Zed has no plugins that bring a server. If the folder is your home folder, the server goes into the settings of Zed, too. It asks \
                  before it changes settings that are there.",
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
        details: "For bash, add this to `~/.bashrc`: `eval \"$(mosaic completions bash)\"`\n\n\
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

/// Commands that aren't in the help: `mosaic publish-list --help` tells about this one.
pub const HIDDEN: &[Command] = &[Command {
    name: "publish-list",
    about: "Writes the files of a list of packages for a server",
    details: "Visits the repositories in the list, and adds an archive for each new version that `mosaic check` finds nothing wrong with. \
              What is there already stays as it is. Any server can give the folder out afterwards, and `MOSAIC_PACKAGES` names its \
              address, or the folder.\n\n\
              The list is written by strangers, so run this where there is nothing to steal: without keys and without other files.",
    arguments: &[
        Argument {
            name: "list",
            about: "The folder with the list, such as a clone of `mosaic-packages`",
            value: Value::Folder,
            needed: true,
            many: false,
        },
        Argument {
            name: "files",
            about: "The folder for the files. It may be new",
            value: Value::Folder,
            needed: true,
            many: false,
        },
    ],
    options: &[Opt {
        name: "any-address",
        letter: None,
        about: "Also visits repositories that aren't at an `https://` address, with the keys and folders of this computer. Only for a list \
                of your own",
        value: None,
    }],
    example: "mosaic publish-list mosaic-packages files",
    run: dependencies::publish_list,
}];
