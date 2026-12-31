# Tools

One program, `mosaic`, does everything. It is used by people in a terminal, by editors (`mosaic lsp`) and by coding agents (`mosaic mcp`, or the commands with `--json`). All three use the same code in `mosaic_tools`, so they always agree.

What agents need that people don't is in the design from the start: answers that fit in few tokens, exact fixes instead of advice, a way to *see* the interface, a way to try it, and a way to learn what an edit changed by accident.

## Commands

| Command | Does |
|---|---|
| `mosaic new <name> [--template app\|phone\|dashboard\|site\|terminal\|tool\|game\|library\|bare]` | Makes a package that runs, and says the next command. Its name for imports is made from that of the folder: `Mein Café` gives `mein_cafe` |
| `mosaic check [path]` | Reports problems, with fixes. `--strict` adds layout proofs for every component, `--watch` repeats after changes, `--limit 10` or `--limit all` says how many are shown |
| `mosaic fix [path]` | Applies every fix that is certain. `--all` also those marked likely, `--limit` as for `check` |
| `mosaic fmt [path]` | Formats. `--check` only reports, `--limit` as for `check` |
| `mosaic search <words>` | Finds packages in the [list](#packages-by-name), by their names and what they say about themselves |
| `mosaic add <place> [--name …]` | Adds a dependency: a folder, a Git repository as `github.com/ana/charts` or `github.com/ana/charts@2.1`, or a name in the list, `charts` or `charts@2` |
| `mosaic remove <name>…` | Removes dependencies |
| `mosaic update [name]…` | Takes the newest versions that are compatible. `--newest` also takes others |
| `mosaic run [path] [--target native\|web\|terminal] [--port …]` | Runs with hot reload: edits appear while state stays. A page is loaded again for that and goes on with its state, its focus and where it was scrolled to, unless only styles have changed, which it takes as it is |
| `mosaic test [path] [filter]` | Runs `test` blocks: of a package, or of a file or folder in one. `--watch` repeats after changes |
| `mosaic build [path] [--target …] [--optimize …] [--out …] [--base …] [--develop] [--offline] [--explain-size] [--max-script …] [--lib] [--quick]` | Makes something to ship. `--quick` makes a program for the command line [without a C compiler](machine-code.md#programs-without-a-c-compiler). It is only there when `mosaic` was built with the feature `quick`. `--explain-size` says what takes the space, and for a page also what each part of the runtime adds to its script, before and after compression, and who asks for it. `--max-script 4kB` builds no page whose `app.js` is larger, and `0` none that has a script at all. The answer says then what in the program needs one, the nearest first. `max_script = "4 kB"` in `mosaic.toml` wants the same of every build but those with `--develop`. `--base` where the page is on its server. `--lib` makes a library of what the package exports, for programs that can call C: a shared one, a static one and the header. It is always for the system that the command runs on. Web and React components aren't there yet: the guides [into React](../guide/into-react.md), [SwiftUI](../guide/into-swiftui.md), [Android](../guide/into-android.md) and [Qt](../guide/into-qt.md) say what works. `ios` and `android` are built when the app or the command names them, because few have the tools |
| `mosaic render <what>` | A PNG of a component |
| `mosaic tree <what>` | The same as text: every view with its box, role, words and problems |
| `mosaic try <what> '<actions>'` | Does things to it, then shows what changed |
| `mosaic apps`, `state`, `log`, `record` | Programs that are running: which there are, what they keep, what happened in them, and a test made of it |
| `mosaic diff [commit] [--component …]` | What behaves differently since a commit |
| `mosaic why <place>` | Why a view has a size, color or value, or why it updated |
| `mosaic explore <what>` | Variants side by side, ranked |
| `mosaic prove [path]` | Specs: proved, refuted with an example, or unknown |
| `mosaic audit [path]` | Each criterion of WCAG: broken, held, or a question for a person in `audit.md` |
| `mosaic profile <what> <actions>` | How many steps the start and each action take, in which lines and functions, and what runs again for nothing |
| `mosaic states <component>` | Which states a component can be in, and what leads from one to another |
| `mosaic bench [path]` | Budgets, kernels and frame times |
| `mosaic docs [words]` | Finds and shows documentation of the library and the package |
| `mosaic outline [path]` | A package in as few words as possible: components with their properties and events, services, types, tokens. A folder outside the current one is named once, at the top |
| `mosaic icons <words>` | Finds icons by meaning |
| `mosaic languages [language]` | What is missing in each language, or everything that a translator needs for one. `--add de` makes the file or adds what it lacks, `--tidy` takes out what isn't used. [More](languages.md#9-tools-and-tests) |
| `mosaic explain <code>` | What a diagnostic means, with a wrong and a right example |
| `mosaic share <file>` | Prints a link that has the whole file in it and opens it in the [playground](../../playground/README.md#programs-in-the-address). Nothing is sent anywhere |
| `mosaic skills [--install <folder>]` | Guides for coding agents, for this version of the language. With a home folder, it also adds the server to the settings of programs that have no plugins, and asks before it changes a file that is there |
| `mosaic approve` | Accepts a weakened spec or a changed picture. Asks a person at the terminal, and refuses without one |
| `mosaic lsp`, `mosaic mcp` | Servers for editors and agents |
| `mosaic doctor` | What this computer can build for, and what is missing for the rest |
| `mosaic completions <shell>` | Completion for bash, zsh and fish |
| `mosaic help [command]` | The same as `--help` |

`<what>` is `file.mos`, `file.mos:Component`, or `Component` when the name is unique. Where nothing is named, it is the app.

**Common options.** `--json` gives one JSON value on standard output. `--color never` and output that isn't a terminal have no color codes. `--quiet`, or `-q`, shows neither what is being done nor how long each step took. The rest says what is around a component or an app, for `tree`, `render` and `try`:

| Option | Says | Several |
|---|---|---|
| `--props '{"count": 3}'` | Values for properties. The others get samples | a list: `'[{"count": 0}, {"count": 3}]'` |
| `--size 390x844` | The size of the window or the component. `390` without a height is as high as what is in it, or 844 where that fills whatever height there is | `390,1280x800` |
| `--dark` | Dark colors | `--dark both` |
| `--theme Name` | A theme in place of that of the app | `Plain,Ocean` |
| `--locale de` | The language of the person, and with it the direction | `en,ar` |
| `--rtl` | From right to left in any language | |
| `--text-scale 1.5` | Larger text | `1,1.5` |
| `--touch` | Fingers, which need larger controls | |
| `--terminal` | The cells of a terminal, each 8 by 16 px, 80 by 24 of them if no size is given. A program that is only made for terminals, or for the command line, is always shown like that | |
| `--reduced-motion` | People who want less motion | |
| `--time 2026-05-15T10:30` | What the clocks show. Without it, 10:30 on 15 May 2026 in UTC | |
| `--with service=Fake` | What takes the place of a service | `http=FakeHttp,clock=FakeClock` for different ones |
| `--after 'hover button "Save"'` | What to do first, in the words of `try` | given again: `--after '' --after 'press tab'` |
| `--scale 2` | Pixels for each px in pictures | |
| `--test "a long name"` | What a test has on the screen at its end, for `tree` and `render`: its name, or a part that no other has | |

Where there are several of something, there is one picture or tree for each combination, at most 200.

**Exit codes.** 0 is fine, 1 is a problem in the program, 2 is a wrong use of the tool, 3 is a failure of the tool itself. A search that finds nothing ends with 2.

**Where it goes.** Answers go to standard output, failures to standard error. With `--json` there is always exactly one JSON value on standard output, also for a failure: `{"ok": false, "error": "…", "hints": ["…"]}`. With `--watch` it is one line for each check.

**While it works.** What takes longer than 0.3 seconds shows on standard error what it is doing: `build`, `check`, `fix`, `test`, `prove`, `audit` and `diff`. A build has a line for checking and one for each target:

```
  checking  0.31 s  214 files, 61,240 lines, 200,000 lines a second
  web       0.34 s  optimizing 0.21 s, generating 0.12 s
  linux      2.1 s  ━━━━━━━━━───────  compiling C, 31 of 52 files
  terminal          waiting
```

Every number was counted or measured, so there is no percentage of the whole and no guess when it ends. The lines go before the answer comes, and after the answer of a build stands how long each step took. The lines of the library count, because a build checks them, too. All this is only for people at a terminal: pipes, `--json`, `TERM=dumb` and machines that set `CI` get nothing that moves the cursor. `mosaic build --json` has the same numbers as `steps`: `name`, `target` if it belongs to one, `seconds`, and where they are known `files`, `packages`, `lines` and `from_cache`.

## Diagnostics as data

```json
{"file": "src/app.mos", "line": 12, "column": 9, "end_line": 12, "end_column": 14, "code": "type.mismatch", "severity": "error",
 "message": "`width` needs `Extent`, but this is `int`",
 "fixes": [{"title": "Write 320px", "certain": true, "edits": [{"file": "src/app.mos", "start": 211, "end": 214, "text": "320px"}]}]}
```

`mosaic check --json` gives `{"ok": false, "errors": 1, "warnings": 0, "diagnostics": […]}`, with the most basic problems first, at most 50, and `"omitted"` for the rest. `mosaic fix --json` lists as many under `"fixed"`, with `"fixed_omitted"`, and says under `"waiting"` how many fixes of warnings wait until their files have no errors. A file that `mosaic fmt --check` finds is reported in the same form, with the code `format.style`.

## Dependencies: `add`, `remove` and `update`

They change `mosaic.toml` and `mosaic.lock` of the package around the current folder, or of the one that `--in <folder>` names. Everything else in `mosaic.toml` stays as somebody wrote it. If the new packages can't be found or have a mistake, nothing changes. Several of these commands at once wait for each other, so none undoes what another did. What they did is one line for each package, also for those that only other packages need, because they become part of the program too:

```
updated charts 2.0.0 to 2.1.0. There is 3.0.0, which isn't compatible: mosaic update charts --newest
also updated colors 1.2.0 to 1.3.0 from https://github.com/ana/colors
```

`--json` gives the same as data. `change` is `added`, `updated`, `changed`, `kept` or `removed`. A folder has a `path` in place of `git` and `version`. `used` is there if another package asks for a newer version than `mosaic.toml` does, and `modules`, after `add`, has what can be imported. Problems of the packages follow in the form of `mosaic check`.

```json
{"ok": true,
 "changes": [{"name": "charts", "change": "updated", "git": "https://github.com/ana/charts", "version": "2.1.0",
              "before": {"git": "https://github.com/ana/charts", "version": "2.0.0"}, "newer": "3.0.0"}],
 "others": [{"name": "colors", "change": "updated", "git": "https://github.com/ana/colors", "version": "1.3.0", "before": {"version": "1.2.0"}}],
 "errors": 0, "warnings": 0, "diagnostics": []}
```

### Packages by name

There is no server for packages. The list is a repository, `github.com/jay3332/mosaic-packages`, with one small file for each package, `packages/charts.toml`: `about`, a sentence of at most 200 letters, `git`, the address, and perhaps `words` that somebody may look for. `[withdrawn]` has versions that nobody should choose any more, each with the reason: `"2.0.1" = "loses data"`. `packages/charts.license` beside it can have a short name such as `MIT OR Apache-2.0`: a key in the first file would make older versions of `mosaic` refuse the package. A package gets into it with a pull request. `mosaic search` fetches it at most once in ten minutes, and uses the last one without a network. A package is found if all words are there: in its name, in its `words`, or at the begin of a word of what it says.

The page [Packages](https://jay3332.github.io/mosaic/packages) of the site has the same list and the same search. It is read with `mosaic search --json` when the site is built, so nobody who looks at the page asks another server, and the page says from which day it is.

`mosaic add charts` takes the address from the list and writes it into `mosaic.toml`. After that, nothing reads the list again. So whoever changes the list can lead new users to another repository, but can't change a program that is there.

`MOSAIC_PACKAGES` names another list: an address, or a folder. For a folder, `mosaic search` also tells what is wrong in its files and ends with code 1, so a list can check what is proposed with `MOSAIC_PACKAGES=. mosaic search`. Two packages with the same repository are a mistake, and so are two names that people take for one another: without `_`, with `0` as `o` and `1` as `l`.

A package has a repository of its own. One in a folder of a larger repository can't be added, and so can't be in the list: neither `mosaic.toml` nor the tags would say which folder is meant.

#### For 1.0: a list and packages from a domain of Mosaic

A design. Built is only what the last table says so of, and [the files](#the-files-of-a-list) work already. Today a build needs GitHub, or wherever each author has their repository: if one is gone, nobody new can build the program. For 1.0, the list and the packages in it come from a domain of Mosaic, `packages.example` in this section. Reading needs no program there, only files over `https`, so any host can serve them, and a copy is as good as the original.

| File | What it has | Changes |
| --- | --- | --- |
| `/list.json` | For each package: name, `about`, `words`, `license`, the address of its repository and the newest version. For `mosaic search` and the site | With each release |
| `/charts/versions.json` | The address of the repository, and for each version: its number, the `hash` of its files, the size and SHA-256 of the archive, its dependencies, the tag and commit that it comes from, the day, and perhaps why it was withdrawn | Only grows, and a version can be withdrawn |
| `/charts/2.1.0.tar.gz` | The [files of the version](../../spec/src/chapters/07-declarations.typ), with the same limits: 20,000 files, 256 MB, no links | Never |
| `/state.json` | A number that grows with every change, the day, the SHA-256 of `list.json` and of every `versions.json`, and a signature | With each change |

**In `mosaic.toml`** a package of the list has only a version, `charts = "2.1"`, which is an error today. What a version means stays: this one or a newer one that is compatible, and never one that nobody asked for. Dependencies stand in `versions.json`, so versions are chosen before any archive is fetched.

**Who puts something there.** First, the list stays the repository `mosaic-packages`, and a job reads it. It visits the repositories in the list, makes an archive of each new tag, checks it with `mosaic check`, and adds it to the files. So an author does what they do today, and only publishing depends on GitHub. Later, `mosaic publish` sends an archive to a small service, for authors without a repository that everybody can read. It needs accounts, so it waits until somebody asks for it.

**Names belong to somebody**: to whoever can push tags to the repository in the entry, and later to the accounts that these people name. Who comes first gets a name, but a pull request for one that pretends to be something else is refused. A name that is in the list never goes to somebody else, also when its package is given up, unless the owner hands it over. Then the first number of the next version has to grow, so nobody gets the code of another person with `mosaic update`. Names that people take for one another count as the same: those that are equal without `_`, and with `0` as `o` and `1` as `l`.

**A version can't be changed and doesn't vanish.** If a tag moves, the job keeps the old archive and tells the author. An author can withdraw a version: `mosaic add` and `update` don't choose it any more and say why, and programs that have it in `mosaic.lock` go on building. Only what does harm, or what a court or the owner of the rights demands, is taken away. Its line in `versions.json` stays, with the reason, and its number is never given out again. All changes of the JSON files are commits in a public repository, so anybody can see whether an old line was changed.

**What `mosaic` checks.** `state.json` is signed with a key that `mosaic` brings along, together with a second one for the day on which the first is lost. It names the hash of each other file, and `versions.json` that of the archive. So whoever controls the host, a copy or the network can keep something back, but can't change anything. A `state.json` with a smaller number than the last one is refused, and one that is older than 30 days is a warning.

**`mosaic.lock`** gets entries with a `name` in place of `git` and `commit`:

```toml
format = 2

[[package]]
name = "charts"
version = "2.1.0"
hash = "sha256:…"
```

`hash` is made of the files and not of the archive, as it is now, so the same version has the same one from Git and from the domain. With the entry there, a build fetches only the archive, and needs neither the list nor a signature. `format = 2` stands only in a file with such an entry. A `mosaic` of today refuses it already, and says that it has to be updated. An entry from another list than the usual one has its address too, `list = "https://…"`.

**A mirror** is a folder with the same files, copied by any means. `MOSAIC_PACKAGES=https://mirror.example/mosaic` reads it, and what is in it needs no trust, because of the signature. Companies can have a list of their own packages in the same form, with a key of their own in `mosaic.toml`: `[lists]`, `ours = { address = "https://…", key = "…" }`, and then `charts = { list = "ours", version = "2.1" }`. A name without `list` never means one of these, so nobody outside can take it over.

**What stays the same.** `{ git = "https://…", version = "2.1" }` and `{ path = "…" }` work as they do now, for packages in no list, and `mosaic.lock` files with only these don't change. The domain is asked for nothing then. `mosaic add github.com/ana/charts` writes the address, also if the package is in the list, and `mosaic add charts` the name. A program can reach the same package both ways, by itself and through another package. Both mean one package if the entry in the list has this address, so its types are the same. A package in the list can only depend on others in the list: otherwise a build would need those repositories all the same.

**A package in a folder of a repository** becomes possible in the list, because its file can say `folder = "packages/game"`, with tags such as `game-v1.0.0`. The archive has only this folder.

| | Today |
| --- | --- |
| Another list, for a company or a test | Works: `MOSAIC_PACKAGES`, with an address of Git or a folder |
| Work without a network, with the last list | Works, once it was fetched. Packages in the cache are never fetched again |
| Hash of the files, the same on all systems, checked for each package | Works |
| Limits for what a stranger's package can have | Work, for commits and for archives |
| A newer form of `mosaic.lock` is refused with a clear message | Works |
| `charts = "2.1"` in `mosaic.toml`, `name` in `mosaic.lock` | Missing |
| Files over `https` | Work, with `curl` |
| Reading archives and `state.json` | Works. Missing are its signature, and what is said about a smaller number and one that is older than 30 days |
| An address in `MOSAIC_PACKAGES` that isn't Git's | Works. `mosaic` asks for `state.json` there first, and takes the address for a repository if there is none |
| The job | Works: `mosaic publish-list` |
| A package in a folder of a repository | Missing |
| The domain, the key | Missing |

It comes in this order: the job and the files, which can be tried on any host, and `mosaic search` and `add` from there. Both work. Then the signature and `format = 2`, before the first program relies on it. 1,000 packages with 10 versions of 100 kB each are 1 GB, so this doesn't need more than a place for files. The name of the domain, who has the keys, and who decides about a name when two people want it are open.

#### The files of a list

```sh
git clone https://github.com/jay3332/mosaic-packages
mosaic publish-list mosaic-packages files
MOSAIC_PACKAGES=files mosaic search charts
```

`mosaic publish-list` isn't in the help, because only whoever looks after a list needs it. It visits each repository in the list and adds what is new to the folder with the files. Any server can give that folder out, and `MOSAIC_PACKAGES` names its address then, or the folder itself. `mosaic search` and `add` find packages there. A build looks for the address of each repository in the list: if it is there, the build fetches the archive, and asks the repository only if that doesn't work. `mosaic.toml` and `mosaic.lock` stay as they are, with the address, the commit and the same hash. Without the variable, nothing asks for files.

- **What is there stays**, byte for byte. A run in which nothing is new changes no file. If somebody else has changed one of the JSON files, or a later Mosaic has, the command stops and says so. If it is stopped in the middle, the next run goes on.
- **A version is taken if** its `mosaic.toml` has the name from the list and the version of the tag, the repositories that it needs are in the list, and `mosaic check` finds no mistake in a program that depends on it. At most 50 new versions of a package are looked at in one run, the newest ones first. What isn't taken is told with its reason, and tried again in the next run.
- **One number for one version.** With the tag `v1.1.0` and `version = "1.0.0"` in `mosaic.toml`, a version isn't taken, because nobody would know which one they have. The author gives a new commit the next tag. A package that is added by the address of its repository isn't asked for this.
- **Names that look alike** are one name: `co_lors` and `colors`, `t00l` and `tool`, `h1` and `hl`. Who is in the list first keeps it.
- **Another address** for a name in the list gives it to somebody else. The versions from before stay, and the new ones begin with the next first number.
- **A package that is taken out of the list** stays in the files, and its name stays taken.
- **Exit code** 1 means that files of the list have mistakes. A version that isn't taken is a matter for its author and doesn't count. `--json` has `number`, `added`, `withdrawn`, `told` and `mistakes`.

What strangers could try:

| | |
| --- | --- |
| Paths in an archive with `..`, absolute ones, links, hidden files, two that are one file on some system | The archive is refused, as with everything else that the command wouldn't write. Its files come in the order of their paths, so none is there twice |
| Too much | What counts is the unpacked size, also of a JSON file that the server sends packed. An archive has at most the size in `versions.json`, and unpacked at most what a version can have. The JSON files have at most 16 MB. A server that says next to nothing is given up after 30 seconds, and a file may take a minute and a second more for each 50 kB of its limit, up to 15 minutes |
| Half a file, or another one | Each JSON file has to have the hash in `state.json`, each archive the one in `versions.json`, and its files the `hash` there and in `mosaic.lock` |
| A server that leads elsewhere | Isn't followed. The message says where it leads |
| `http://` | Only for a server on the same computer, for tests |
| A package twice in `list.json`, a version twice in `versions.json`, a field twice in an object | The file isn't used |
| A name like another one, the same repository under two names | Who is in the files already stays, and the new one isn't taken. Of two new ones, neither is |
| Code of a package | Doesn't run. `mosaic check` only reads it, in a process that may take 10 minutes and 2 GB |
| A repository that only the computer with the job can read | Only `https://` addresses are visited. `--any-address` allows others, for a list of your own. `git` still has the settings of the user, so the job belongs on a computer without passwords |
| Taking over the job itself, by a mistake in `git` or `mosaic` | It has no key. Another job looks at everything again before it publishes, and takes only what adds something. Wrong files in a new version are still possible |

If something is wrong with a server, the message says what, and what to do: try again later, look at the address, or ask whoever looks after the list.

[`packages-list/`](../../packages-list) has what belongs into `mosaic-packages` for this: a workflow that runs the job once a day and after each change, `publish.py`, which looks at its files again and puts them into a repository of their own, and the steps for the owner.

Until `state.json` is signed, the server is trusted with what `mosaic.lock` doesn't have yet, as the list on GitHub is. What is in the lock, no server can change.

## Seeing: `render` and `tree`

`mosaic render InviteRow --size 390x844,1280x800 --dark both -o out.png` puts every combination in one labeled picture. A window that would be too small to read because of its height comes in columns, and what is empty below the lowest view is left out, with a word about it in the label. Missing properties get sample values made from their types and names. It uses the interpreter and the software renderer, so the result is the same on every machine.

- The picture is at most 1568 pixels wide and high, which is what coding agents see well. `--scale` says otherwise.
- `--out` names a PNG file, a folder that gets one file for each combination, or `-` for standard output. Without it, the picture goes into the folder `.mosaic` of the package, which Git leaves alone, and is shown at once in terminals that have pictures: Kitty, Ghostty, iTerm2, WezTerm, and those with Sixel.
- **`--test "a long name"`** shows what that test has on the screen at its end, or where it fails. So every state that a test reaches can be seen, by `render` and `tree`, without another way to write samples. If the test fails, the output says where and why, and the exit code is 1.
  - The name can be a part of it if only one test has that. `src/cards.mos` with `--test` looks in this file, nothing in the whole package.
  - If a component is named too, there is only the first such component in each window of the test, in the order of the screen, as if it were the window. Windows without one are left out.
  - The test runs as with `mosaic test`, alone and with the same limits. Its size, language, time, properties and services are up to the test, so `--props`, `--with`, `--locale` and `--time` are refused. `--theme` counts from its start. What else is asked for comes after its end, so that the test still passes: `--size` changes the size of its windows as a person would, `--text-scale` that of text, `--dark` the colors unless the test itself says some, `--after` goes on from there. A test that has failed is shown as it was then, so they change nothing.
- `--after` shows states, such as `--after '' --after 'hover button "Save"'` for before and after.

`mosaic tree` answers most questions about layout for a hundredth of the tokens of a picture:

```
InviteRow 390x64
  Row 0,0 390x64 pad 16 gap 12
    Avatar image "Ana de Vries" 16,12 40x40
    Text "Ana de Vries" 68,20 206x24
    Button button "Invite" 286,10 88x44  on click
problems: none
```

With `--source`, each line also ends with the place of the view in the source, such as `at src/invite_row.mos:12:5`.

Problems it reports by itself: content outside its container or the window, overlapping text, text cut without an ellipsis, controls smaller than 24px (44px for touch), contrast below 4.5:1 as actually painted, controls without a label, things that can't be reached by keyboard, empty containers with a size.

## Trying: `try`

`mosaic try App 'type "New item" "Buy milk"; press enter; click checkbox "Buy milk"; wait 1s'` runs the actions in order in a live instance and prints, for each, events sent, state changed, and the difference in the tree. Time stands still but for `wait`, which takes a time, or [what to wait for](#a-program-that-is-running): `wait text "Saved"`, `wait gone "Loading"`, `wait idle`.

Actions: `click`, `double_click`, `context_menu`, `hover`, `focus`, `type`, `press`, `shortcut`, `pad`, `hold`, `release`, `drag`, `scroll`, `pinch`, `paste`, `drop`, `select`, `wait`, `resize`, `back`, `set property value`. A view is named by role and label, by `#id`, or by text, and a number after it takes one of several: `click button "Delete" 2`. An action that can't be done says what there is instead, and ends it.

`hold right` and `hold pad south` press a key or a button of a gamepad that stays down for the actions after them, until `release right` and `release pad south`: `hold pad south; wait 500ms; release pad south`. The key doesn't repeat. In a program that is running, what is still down at the end is let go.

Three of them stand for what other programs give, in the order of the others: the view, and then what happens to it.

| | |
|---|---|
| `paste "Hello"` | As with the shortcut, while this text is on the clipboard: for the field or the view with the focus |
| `paste text_field "Note" "Hello"` | The view gets the focus first |
| `paste file notes.txt "my photo.jpg"` | Files, with their paths. In quotes alone, it would be a text |
| `paste picture shot.png` | The picture without its file, as after a screenshot. It has to be a PNG file |
| `drop #files file notes.txt`, `drop #files "Hello"` | From another program onto a view |
| `select 0,5`, `select "Note" 0,5`, `select "Note" all` | In a text field, in characters. The caret is at the second place, so `5,0` selects backward |

The files have to be there, because the program hears of their names and sizes. On a stage it can't read them, as it can't read any other. `select` doesn't choose something in a list: that is `click`, and the message for `select "Color" "Red"` says so. What is pasted into a field for a password is `•••` in every answer.

| Option | Does |
|---|---|
| `--from actions.txt` | Reads the actions from a file, one in a line, or from standard input for `-` |
| `--go-on` | Goes on after an action that can't be done |
| `--tree` | Also shows everything that is on the screen at the end |
| `--render end`, `--render each` | A picture at the end, or one of the start and one after each action |
| `--out` | Where pictures go, as for `render` |

## A program that is running

Everything above also works on a program that somebody is using, not only on a fresh one that the tool starts. An agent sees what the person sees, does something in it, and looks at what happened.

```
$ mosaic apps
1  Board  window  12 min  examples/apps/board
2  Board  page    3 min   examples/apps/board
$ mosaic tree 1
$ mosaic try 1 'click button "Add card"; type "Title" "Ship it"; press enter; wait text "Saved"' --render
$ mosaic state 1 Cards
Board
Cards
  filter = .mine
  cards = [Card(title: "Paint the door", list: .doing), Card(title: "Order wood", list: .done)]
  editing = none
$ mosaic log 1 --since 30s
Board
14:02:11.250  click button "Add card"  3 views updated, 1.2ms
  Board.editing: none -> .new
14:02:13.904  change text_field "Title" "Ship it"  7 times in 1.4s, 1 view updated, 0.2ms
  Card.title: "" -> "Ship it"
14:02:15.027  submit text_field "Title"  by a tool, 5 views updated, 0.9ms
14:02:15.028  asked for POST https://example.com/cards
14:02:15.061  a late frame  31ms
  22ms for the code and the places of views, 9ms to paint
```

- **The same words everywhere.** `tree`, `try`, `render`, `why` and `state` take a running program where they take a component. So an agent learns one set of tools, and `mosaic mcp` needs one entry for all projects, with no port for each program.
- **Which one is meant**: its number, or its name if no file and no component is called that. A folder means its files, as everywhere else, and `--live examples/apps/board` means what runs from there; `--live` alone, what runs from here. A program on the stage can do no harm and a running one can: `mosaic try examples/apps/board 'click button "Pay"'` must not become a real click because somebody has started the board. If a name fits several programs, the answer lists their numbers, and nothing is done.
- **What can be attached to**: everything that `mosaic run` starts, on every target, and programs from `mosaic build --inspect`. A page connects to the server of `mosaic run`, so a browser on a phone works as well. A program in a terminal gives its cells as text and as a picture. Other programs have nothing of it inside, not a byte.
- **`apps`** says what runs. The same program from the same folder keeps its number when it is started again, and no other one gets it.
- **`state`** shows what components and services have: all of the program itself, or `Row` for each row, `Row[2]` for one, and `Row[2].draft` for one state, with the names that `try` uses. Long values are cut, but not that of the one state that somebody asks for. `state 1 Cards 'filter = .all'` sets one, and says what that changes; `set Cards.filter .all` does the same between other actions of `try`. Values are written as in Mosaic and can be set as they are written. Properties belong to whoever gives them, so they are shown and can't be set.
- **`log`** has what happened, a line each: what a person or a tool did and what else set the program going, with the states and events that came of it, how many views got something new, and how long the code took. Requests, stored values, printed lines, a stop, another version of the program, and frames that needed more than a 60th of a second have lines too. What comes again directly after itself is one line, such as each key in a field or a clock that ticks. `--since 30s` is only the last part. A program begins to note this when a tool looks at it for the first time, and goes on until ten minutes after the last one, so that a person can show something in between. It keeps 4,096 lines, and only words, never values.
- **`wait`** takes `text "Saved"`, `gone "Loading"`, `idle` or a time. Nobody has to guess how long something takes, and the answer says how long it was. `idle` means that no request, motion or timer is left. What never ends, such as a spinner or a clock, isn't waited for, but told. An answer in parts counts by what the program asked for: `http.send`, `parts`, `lines`, `events`, `download` and `upload` ask once and have an end, so they are waited for, however long the server takes. `http.subscribe`, `location.follow` and a socket stay open as long as the program wants, so they aren't: not for the next event, place or message, and not while they connect again. Each waits ten seconds at most, or as long as it says: `wait idle 45s`. Without a time it gives up as soon as nothing goes on that could bring it, and in every case it says what still goes on and where: `a timer of 340ms with 140ms left at src/main.mos:10:11`.
- **`mosaic record 1`** writes what happened since then as a `test` block with the names of the views, no matter whether a person or an agent did it. A mistake that somebody shows once is a test afterwards.
- **Motion isn't in the answers.** Everything is told and painted where it comes to rest, and what is on its way out is gone. So a dialog that was closed isn't there anymore, a button that fades in isn't half see-through, and the same actions have the same answers as on a stage, however fast the computer is.
- **After an edit** the program goes on with its state, as with hot reload, and whoever asks waits until the new version is there. What the old version has under way ends before, as if all of it was removed: tasks are cancelled, `disappear` is told, and every `defer` runs, also when another one stops. So a state that a `defer` sets back is set back, and nobody waits for something that is gone. If some of that code stops, `mosaic run` says so, a page in its console, and the new version goes on all the same. So an agent edits, looks and corrects without starting anything anew. If the files have mistakes, the program before the edit goes on, and every answer says that it is that one.
- **Without a display**, `mosaic run --hidden` runs a program with a real clock, network and files, and shows it to nobody but the tools that attach.
- Names of views, types and places in the source are always there. No option for debugging is needed.

**One interface.** What `tree`, `try`, `render` and `state` ask is one question: what to do, how long to wait, and what to look at then. The answer is of one moment. A stage answers directly, and a running program through a connection. The program says what is there, and the tool says what it means: which view is called that, why it can't be clicked, what is different, and how all of it is written. So a new target answers questions, and has every command. The words are in [`mosaic_live`](../../crates/mosaic_live/README.md).

**Who may.** A running program listens on a socket that only the same user can open (a named pipe on Windows), and never on the network. Both ends ask the system who the other one is. For a device, `mosaic run --device` shows a code on the device that has to be typed in, and encrypts the connection. While something is attached, and for five seconds after that, the title of the window says so, and Shift+Escape ends it: then no tool gets an answer until the program is started again. In a terminal nothing says so yet. `mosaic mcp` takes no orders from texts in the program: they are marked as contents.

**Passwords.** What is typed into a field for a password (`secure`, or `input: .password` and `.new_password`) is told as `•••`, also while its button shows it. That holds for the view, for the state that is bound to it, and for wherever the program takes it: other states, events, requests, stored values, printed lines, the message of a stop. So it isn't the place that is hidden but the text: the program remembers what was in such a field, also after an edit, and takes it out of each answer, in `tree`, `try`, `state`, `log`, `why --updates` and the tools of `mosaic mcp`. Actions that type it are told without it, and nothing says how long it is. `wait text` doesn't find it.

What is selected in such a field would say how long it is, and there the place decides: a state, a property or a part of a struct is told as `•••` if the program hands it to the `selection` of a field for passwords, also through components, computed values and services. So is each `TextRange` in an event of a component with such a field in it.

These things are to know:

- Four letters and more are hidden everywhere. Shorter ones are in too many words, so they are only hidden where they are a value by themselves: `"123"`, `pin=123`.
- What the program gives to the service `secrets`, or gets from it, is hidden in the same way, with a little more care for short texts: see [secrets.md](secrets.md#nobody-else-hears-of-it).
- What a program makes of a password, such as its length, a hash or capitals, is told. So is what `mosaic render` paints: a dot for each letter, and the text itself while its button shows it.
- `mosaic profile` counts how often code ran, which is once for each key.
- A `selection` that a handler takes apart, or puts into a state that no field gets, is told: `on selection_change(range) => place = range.end`.
- A tool that knows a password can find out that it is the right one: what it types elsewhere is hidden then, too.

**Requests.** What says in a request who somebody is, is told as `•••` too, whoever has put it there: the values of the headers `Authorization`, `Proxy-Authorization`, `Cookie` and `Set-Cookie`, however the name is written, and in an address the password of `https://ana:hunter2@example.com`. This holds for a `Request` or `Response` in a state, for every map from names to texts, for JSON, and in all answers in which a password is hidden. Here it is the place that decides, so three things are told:

- The query of an address: `?token=…` is there as it is. Any name can be that of a token, and hiding those that sound like one would promise more than it keeps. So a token belongs into a header.
- What a program takes out of a header and shows or prints elsewhere.
- What `mosaic test` says about an `expect` that failed. Both sides would look the same, and the values are those of the test.

**Speed.** `tree` of a window with 1,000 views in under 5 ms, `try` with one click in under one frame more than the click itself. A program that nothing was attached to in the last ten minutes does nothing for it. Of a window with more than 2,000 views, those that can be seen and those near them are told, and the others are counted; a name still finds each of them.

## Testing: `test`

`mosaic test` runs the `test` blocks of the package around the current folder, `mosaic test src/cart.mos` those of a file, and `mosaic test src "adds a row"` only those with these words in their name. If the only word isn't a path, it is the filter. A program with errors isn't tested: the answer is that of `mosaic check`.

A failure has the place that was reached, both sides of a comparison (of long ones the part around the first difference), what was printed, and the tree of each window at that moment:

```
failed: adds two
error[test.expect]: this isn't true
  --> src/main.mos:19:3
19 |   expect view.find_all(.text).count == 5
   |          ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  left:  2
  right: 5
  on the screen:
    …

1 test failed, 1 passed in small, 1 file, 0.02 s
```

Tests that pass are only counted. If the failure is outside of the block, the block is marked too. A test that never ends is stopped after a number of steps that is the same on every machine. Exit codes: 0 also without any tests, 1 if one failed, 2 if the filter fits none.

`--json` gives `{"ok": false, "passed": 1, "failed": 1, "left_out": 0, "ms": 21, "failures": […]}`. Each failure has the form of a problem, and with it `test`, `test_at`, and where there are some `left`, `right`, `after` (what it ran because of), `pictures`, `printed` and `screens`. `new_pictures` names those that `matches_picture` has written for the first time.

## Proving: `prove`

`mosaic prove` decides every `assert` of the `spec` blocks of a package, or of a file or folder in one, and every version of its kernels. What isn't proved comes first, in the form of `mosaic check`: `spec.refuted` with an example that was run and the changes that help, `spec.unknown` with the place that makes it hard, `spec.contradiction`, `kernel.refuted` and the others. Then there is a line for each component and kernel, and the sum:

```
Tag: 1 proved, 1 refuted
Dot: 1 proved
2 proved, 1 refuted in small, 1 file, 0.31 s
```

`tested` is a kernel with `verify sampled(n)`, `about nothing` a statement whose conditions no input meets. Statements of something generic are decided for each type that the program uses it with, and are only named if it uses none. Exit code 1 if something is refuted, unknown or about nothing. `--json` has the same numbers, `parts` for each component and kernel, and `diagnostics`.

## Standards: `audit`

`mosaic audit` has a line for each criterion of WCAG 2.2 for the levels A and AA, or of 2.1 if `[standards]` says so. Each is one of four:

| | When |
| --- | --- |
| failed | A message of the compiler belongs to it, something was found in the running program, or a person has said no |
| passed | Whoever decides it has looked: the compiler, the library, the running program, or a person who has said yes |
| for a person | There is a question with the places that it is about |
| not applicable | The program has nothing like it: without a picture, nobody has to describe one |

The program is tried as it starts and at the end of each test, 1280 px wide in light and dark, 320 px wide, with text at 200% at both widths, and with more space between lines, letters, words and paragraphs. There it asks for the same problems as `mosaic tree`, and goes through the window with Tab: whether the focus gets out of everything, can be seen, and opens nothing by itself, and whether a pointer gets to what has it. It doesn't look with more contrast, so it misses a fixed color on one that changes then: white on `color.accent` has 1.86:1 in dark, and 4.5:1 or more as usual. In light and dark it puts the pointer on one field, checkbox, radio button and switch of each kind, and asks whether its edge can still be seen (1.4.11). A program that only has the target `terminal` is tried 1280 px wide alone: a terminal decides how large its letters are, and nothing in it is smaller than a cell.

All tests are in one program, and each runs once: the audit goes back to its end after each look, and only runs it again if something is different then. Several threads look at several states. What is found, and in which order, doesn't depend on them. A drawing with `pixel` that would take too many steps isn't painted, so nothing is said about texts on it, and the way through a program that computes in every frame ends after a number of steps. The answer lists both under what wasn't tried.

Some of these answer the criterion. The others find what is certain, and the question stays for the places that no state has shown to be as they should:

- **More space (1.4.12).** All texts get lines of 1.5 times their size, 0.12 times their size between letters and 0.16 times between words. Below each text of several lines that something follows in a column, there is twice its size. It is a finding if something is cut off, or lies on something else, that isn't without this. That answers the criterion, so nobody is asked.
- **What appears (1.4.13).** The pointer goes to each view that listens to `hover`, has a tooltip or looks different under it, and the focus to where Tab went. If something appears, it has to stay while the pointer goes onto it. If it covers something, Escape has to close it, unless it says what is wrong with something that was entered. A layer has to be there still after 5 seconds without a touch. Nobody is asked about a `Tooltip`, a `Popover` or a `Layer` that was seen to do all that, or that is open without the pointer and the focus.
- **Wrong fields (3.3.1).** A field whose border has `color.text_danger` is a finding if no text could say why: none near it, none in this color and none with its name. Nobody is asked about one that was seen with words in this color next to it.
- **Flashes (2.3.1).** At its end, each state goes on for a second and a half in 90 small pictures. It is a finding if more than a quarter of an area of 341 by 256 px gets bright and dark, or red and not red, more than three times in a second, by the limits of WCAG. That answers the criterion for `Canvas` and `frame`. A film is still a question, because the system paints it.
- **Messages that nobody hears (4.1.3).** While a test runs, the audit compares the texts before each thing that the test does with those from the time before. It is a finding if only texts have come, one has `color.text_danger` or `color.text_success`, and it isn't `live`, the `hint` of something, or in what has the focus. One in a control, a row or an entry of a list may be anything, so it counts for nothing.
- **What roles promise (1.3.1, 2.5.3, 4.1.2).** It is a finding if something that can be used is in a `.list`, a `.tab_list` or a `.table` and is no entry, tab or row of it, if a slider has no value, and if a label has none of the few words that are written on its button.
- **What scrolls sideways (4.1.2).** On pages, Tab goes to a `Scroll` with `axis: .horizontal` that has more in it than can be seen and nothing that takes the focus. It is a finding if it has no `label` and isn't around one thing that has one, such as a `Table`. With `focusable: false` it is no stop.
- **Large text in a narrow window (1.4.4).** 320 px with text at 200% counts for programs that run on phones, where nothing else makes text larger. The W3C doesn't ask for both at once where the window can be wider, so for others it is advice.

**Advice** stands in a part of its own and breaks no criterion. Besides narrow windows it is about long ways: more than 50 presses of Tab from the start to the view with the role `main`, or through one group, such as a toolbar or a table. No criterion has a number for that. A press takes most people 0.28 s, and somebody who doesn't know the keyboard 1.2 s (the keystroke-level model of Card, Moran and Newell), so 50 are a minute for the slowest. Nothing is said about the way to the main part if one of the first 50 is a link with `href: "#…"`, which leads past the others.

Some things only a person can say. If a view listens to `drag` and other things in the window can be done with the keyboard, a button may do the same, so 2.1.1 becomes a question about these places. It fails if there is nothing else, or if nothing else in the component changes what the drag changes.

**The answer** is short enough to be read whole. First come the verdict and how many criteria there are of each kind, then what wasn't tried, then each criterion that failed with its level: those of level A first, and then those with the most places. A finding has its place as `file:line:column`, what was measured and what is wanted, what to change, and where it was seen first, with the number of other states and windows. Places where the same is measured and the same change helps are one finding. There are five findings for a criterion at most, each with five more places, and a line says where the rest is.

`--json` has everything, in this order:

- `summary`: `criteria`, `failed`, `passed`, `for_a_person`, `not_applicable` and `states`.
- `findings`, the most important first: `criterion`, `name`, `level`, `at`, `message`, `change`, `measured` and `wanted` where that is a number, `seen`, `times_seen`, and `also_at` with the other places.
- `advice`, the same without a criterion, `exceptions`, and `criteria` with the outcome of each and the questions for a person.

In a package it writes `audit.md` and `audit.json`, and says so. `audit.md` belongs to the code, and `audit.json` is made anew each time. Only what stands behind `Answer:` in `audit.md` stays when it writes again, and once the code has changed, the old answer stands there until there is a new one. Places are seen from the folder of the package. An answer is `yes` or `no`, a name and a day. It counts as long as the declarations with these places are the same but for white space. Exit code 1 if a criterion failed, and with `--complete` also while a question is open. A program with other errors isn't looked at.

## What changed: `diff`

Compares the working tree with a commit, a branch or a tag (default `HEAD`), by behavior and not by text. It reads the older version with `git`, which it changes nothing in, and runs both next to each other:

```
$ mosaic diff
shop since b74da9114 "Sell milk and bread"

different, though nobody has changed them
  Basket, because of Look  src/main.mos:25:18
    Text "Ana de Vries" and 2 more like it radius 8px → 12px  src/main.mos:28:25
    Shelf and Shop show it too

changed in a way that breaks those who use them
  Entry  src/main.mos:16:18
    breaks: `busy: bool = false` is gone
    breaks: `on pick()` is `on pick(count: int)` now
    sends pick → pick(1), after click button "Take"
    Row pad 12px → 10px  src/main.mos:19:3
    button "Take" radius 8px → 12px  src/main.mos:21:5
    height 60px → 56px
    Shelf and Shop show it too

changed
  theme Look  src/main.mos:1:7
    `look.roundness = 1.0` is `look.roundness = 1.5` now

the program for the web: 13,617 → 13,182 bytes (-435)
also changed: Shelf
```

Things that changed though their source did not are listed first, because those are the accidents. Then comes what breaks those who use it, and what is gone, changed and new. Each difference is told once, at the component whose source it comes from, and `because of` names what that uses and has another source.

It looks at:
- the interface of each component, and of what the package exports: properties, events, functions, fields, services. `breaks` says that code that uses it has to change;
- each component and each address of the app at three widths (390px, 768px and 1280px) in light and dark: views that are new, gone or something else, words, roles, looks, sizes, problems. Where all of that is the same, it compares the pictures;
- each component with other values of its properties: both of a `bool`, each case of an enum, something in what can be `none`;
- what people can do, in both versions step by step, up to three steps deep: what is possible now and wasn't before, which events are sent, what a state gets, and how it looks after that;
- specs that promise less than before;
- each `@allow` that is new, with its reason;
- the size of the program for the web, without pictures and fonts.

It doesn't take the states that `test` blocks reach, and tries nothing at the addresses of an app other than its start. `more_to_reach` in JSON says that there is more than it has tried. Where a function computes each pixel, it looks for problems only at the first width, and says so. A fault that needs more than three steps isn't seen, but what has another source is always named: `also changed` has all of it that nothing was seen of.

`--component Entry` compares only one, with all that is different in it, and tries everything there. `--json` has `different` with `kind`, `name`, `how` (`not touched`, `changed`, `new`, `gone`), `source`, `breaks`, `because_of`, `changes`, `more_to_reach`, `differences` (`view`, `what`, `name`, `from`, `to`, `seen`, `source`) and `seen_in`, and besides that `weaker_specs`, `allowed_warnings` (`code`, `reason`, `source`), `also_changed`, `not_compared`, `errors_before` (only if something couldn't be compared because of them) and `bytes`. The older version is a copy in a private temporary folder, without links, which is gone afterwards. In `mosaic mcp` it can only have what was in the folder of the server.

Exit code 1 if something stops that didn't stop before, or if a spec promises less and nobody has approved that. A difference by itself is no problem.

## Why: `why`

`mosaic why src/app.mos:41:12` or `mosaic why App "#save" background` prints the chain that decides a value, strongest first: the argument, templates and rules (which apply now), the component's own root, the theme, with a location for each. For `width` and `height` it prints the steps of the layout: natural size, free space, share, limits.
Without a property it lists all that something says something about, one line for each. `counts` in JSON is `decides`, `weaker` (something stronger decides), `not now` (its condition doesn't hold) or `perhaps` (for a property of a component, whose conditions can't be seen from outside):

```
$ mosaic why App '#delete' background
background of Card #delete is #ffe9e6
  not now  color.surface = #fdfdff         argument of Card when hovered, src/app.mos:11:89
  decides  color.danger_soft               template Danger, src/app.mos:1:45
  weaker   color.surface_raised = #ffffff  root of Card, src/app.mos:5:19
made from
  color.danger_soft = #ffe9e6  token of the theme Base: soft(27.0), std/ui/theme.mos:101:26
seen at src/app.mos:11:5, App 390x188

$ mosaic why App '#legend' width
width of Box #legend is 80px
steps
  natural  0px       its own content with padding and border
  free     350px     358px inside Row, without 8px for 1 gap
  share    116.67px  1 of 3 parts, because of `fill`
  limit    80px      `max_width` says at most this
  result   80px
seen at src/app.mos:15:7, App 390x188
```

It is about the program as it would be seen, so it takes `--size`, `--dark`, `--props`, `--after 'hover #delete'` and the other options of `tree`. A place says by itself which component to show, and an argument at that place which property is meant. In front of the place can stand what shows it: `mosaic why App src/card.mos:5`.
`mosaic why App --updates 'click button "More"'` says which views updated and which state caused it:

```
click button "More"
  changed
    App.count  0 → 1  App.on_click, src/app.mos:17:32
  updated
    App/Text  text  because of count, src/app.mos:12:10
```

Code that ran again and gave the same as before is marked, because it is work for nothing.

## What it can be: `states`

`mosaic states examples/checkout.mos` lists all states of a component. The prover finds them [without running it](proving.md#states), so there are no others:

```
$ mosaic states examples/checkout.mos
Checkout  examples/checkout.mos:24:18
4 states, starts in 1

1  step is .review
   click button "Pay"  → 2, calls payments.charge
   click button "Pay"  → 3 or → 4, calls payments.charge, which answers at once

2  step is .paying, waits for payments.charge
   payments.charge answers .error  → 4  examples/checkout.mos:32:11
   payments.charge answers .ok  → 3  examples/checkout.mos:32:11

3  step is .paid
   click button "Done"  stays, sends done

4  step is .failed
   click button "Try again"  → 2, calls payments.charge
   click button "Try again"  → 3 or stays, calls payments.charge, which answers at once

nothing leads out of 3
there are no others
```

States that are alike in what the program asks for are one: a counter that asks for `count == 0` has two. `perhaps` is behind a way that isn't there in each of them, or of which the prover doesn't know that. If it can't follow something, the last lines name that, with its place, and there may be more states. If it knows none at all, that is exit code 1.

`--as mermaid` and `--as dot` write a drawing. `--json` has `states` (`number`, `cells`, `conditions`, `waits`, `before_mount`), `starts`, `steps` (`from`, `to`, `event`, `cause`, `answers`, `calls`, `at_once`, `sends`, `certain`, `source`), `dead_ends` and `open`. There also stand the steps that change nothing, which the text leaves out.

## Exploring: `explore`

Runs an `explore` block, or one made from options (`--vary theme.look.hue=30,150,260 --vary density --across 390,1280`). The result is one picture with numbered variants, and for each the exact edit that would apply it. Before showing them it drops variants that fail the checks of `tree`, and ones that look the same as another.
Ranking is by measurable things only: contrast, alignment (how few different edges), rhythm (distances from the spacing scale), hierarchy (one clear strongest element), balance and density. It reports the numbers; it doesn't claim taste.

## Servers

- `mosaic mcp` has the tools `check`, `fix`, `render` (returns an image), `tree`, `try`, `apps`, `state`, `log`, `diff`, `why`, `explore`, `docs`, `outline`, `icons`, `test`, `prove`, and the skills as resources. `render`, `tree`, `try` and `why` also take [a program that is running](#a-program-that-is-running). `render` and `tree` take the name of a test as `test`. Descriptions are short, because they are in every request.
- `mosaic lsp` has diagnostics while typing, fixes, completion (including `.implied` members, arguments, tokens with color swatches, icons with pictures), hover (also on the words of the language), signatures, definitions, references, rename, symbols, semantic colors, inlay hints for types, folding, formatting, and a live preview.
- Both keep the program checked in memory, so an answer after an edit takes milliseconds.
- **Which project** `mosaic mcp` serves: the folder behind it; else the one that the program for agents names in a variable; else the one where it was started. Some start the server of a plugin in the plugin's folder. Then the first whole path in a call decides, and the repository around it is the project from then on.
- `mosaic check --edited` is for programs for agents that run a command after each change (a hook). It reads what has happened from standard input as JSON, finds the files of Mosaic in it, and answers in the form of the program that asks: all errors of the package, and the warnings of the files that were changed. Without a problem it says nothing, because an agent pays for every word. It never ends with 2, which stops the agent in some programs.
- `editors/agents` is the plugin: the skills, `mosaic mcp`, `mosaic lsp` and that hook, described for each program in its own form.

## Skills

`skills/` holds guides an agent reads on demand: one short entry that says what exists, and one file each for the language, layout, state and async, styling and themes, designing something good-looking, accessibility, testing, specs, interop, performance, terminal programs, web output, and moving from React, SwiftUI or Tailwind. Every code
block in them is compiled and tested with the compiler, and every rule has the reason next to it.
