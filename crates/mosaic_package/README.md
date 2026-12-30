# mosaic_package

Packages from folders and Git repositories, their versions, and `mosaic.lock`. Chapter 7 of the specification has the rules.

```rust
use mosaic_package::{Place, Resolver, Store, default_cache};

let resolver = Resolver {
    store: Store { cache: default_cache(), offline: false },
    save_lock: true,
};
let found = resolver.packages(folder, &mut sources);        // All packages of a program, or diagnostics.
resolver.add(folder, &Place::parse("github.com/ana/charts@2")?, None, &mut sources)?;
resolver.update(folder, &[], false, &mut sources)?;         // To the newest versions that are compatible.
resolver.remove(folder, &["charts"], &mut sources)?;
```

`Sources` is where texts of files go, so that the caller can show them with a message. The checker makes modules out of what `packages` gives; the command shows what `add`, `update` and `remove` changed.

## What is where

```
~/.cache/mosaic/                 or the folder that the system has for this, or `$MOSAIC_CACHE`
  packages/charts-1f0c…/         a repository: the end of its address, and 32 digits of a hash of all of it
    2.1.0                        the commit that the tag named
    2.1.0-9b1d6c3a5e7f/          the files of a commit
    2.1.0-9b1d6c3a5e7f.commit    a note: the commit, the hash, the folder, a stamp, and where the tag is if not here
    2.1.0-9b1d6c3a5e7f.old       beside a folder that isn't needed any more, since when
    lock                         held by who writes here
  packages/work/                 what isn't finished
  lock                           held for a moment by who writes a `mosaic.toml` or `mosaic.lock`
```

Whoever can write into this folder decides what is built, also when `mosaic.lock` has a hash: files aren't read again while they look as they did. So it belongs to one user, or to people who trust each other. Without a folder of the user, as in some services, nothing is kept in `/tmp`; there is a message instead that names `MOSAIC_CACHE`.

- **Nothing to do is cheap.** The stamp is made of the names, sizes and times of all files. While it fits, no file is read. Otherwise they are hashed, and fetched again only if the hash is another one.
- **A tag is asked for again**, if it was more than a minute ago and `mosaic.lock` has no entry for the version. So a new project gets what everybody else gets, and not what somebody fetched last year. Without a network, what the tag named last is used, and nobody asks again for a minute.
- **A folder never changes.** Files are written in `packages/work/` and moved to their place when all are there; then comes the note, without which the folder doesn't count. If somebody has changed files, the right ones get another folder, because a process may be reading the old one, which goes away after a day.
- **Stopping is fine at any moment.** What a killed process leaves in `packages/work/` is removed by the next one that is alone there.
- **Several at once are fine.** Readers need no lock. Who fetches from the same repository waits for the other, so nothing is fetched twice.

## A list as files

`site` has the form of the files that a server gives out for a list of packages, `publish` writes them, and `archive` packs and unpacks a version. [tools.md](../../docs/design/tools.md#the-files-of-a-list) says what is in them and what strangers could try.

`Store::files` names such a list. The store asks it before a repository, and keeps what it gets in the same folders with the same notes, so nothing depends on where a version came from. `lists/` in the cache has the last `state.json` and `list.json` of each list, or its files if it is a repository. If the list can't be read, or something in it doesn't fit together, the repository is asked. Only if that fails, too, there is an error, with both reasons.

`curl` fetches the files, because nearly every system has it. It runs without the settings of the user, but with the proxies of the environment.

## What a repository can't do

It is a stranger's. `git` gets it with the settings of the user, so signing in just works, but nothing that belongs to a repository runs: no hooks, no filters, no submodules. It never asks for a password, not on the terminal and not in a window: which server would get the answer is up to the stranger. Private repositories need a key that the agent of SSH knows, or a credential helper of `git`. `GIT_ASKPASS`, `SSH_ASKPASS` and `core.askPass` don't count here, also not in CI. With a command for SSH of your own, such as in `core.sshCommand`, this needs OpenSSH 8.4 or newer: older ones, and other programs, may still ask on the terminal.

The project that is built can be a stranger's, too: its `.git/config` could name programs. So `git` runs outside of it, and settings there don't count. The same holds for settings with `includeIf "gitdir:…"`.

| Limit | |
|---|---|
| Files in a version | 20,000 |
| Files and folders in a commit, with those that are left out | 80,000 |
| All files together | 256 MiB |
| All versions of a program together, also those that are there already | 5,000 versions and 4 GiB |
| All dependencies that the packages of a program name | 50,000 |
| Repositories that fail before no other one is asked | 40 |
| Length of a path | 160 bytes |
| What is downloaded | 512 MiB |
| Memory of `git` and what it starts, on Linux and macOS | 512 MiB for a list of tags, 2 GiB for fetching |
| Time | 2 minutes for a list of tags, 15 for fetching, 15 for writing the files |

Beyond a limit, `git` is stopped together with all that it has started. If `mosaic` itself is killed, `git` goes on until the server has sent everything.

A version is refused if one of its paths can't exist on every system: names such as `con` or `a:b`, a dot or a space at the end, two that are the same on some of them, such as `a.mos` and `A.mos`, or `é` written in two ways. Links, submodules and everything whose name starts with a dot are left out, and don't count for the hash.

An address begins with `https://` or `ssh://`, looks like `git@github.com:ana/charts`, or begins with `file:///` for a folder on the same computer. This holds for the project that is built as well as for packages of others, and `add` says what to write in the place of another one. With `http://` and `git://`, anybody on the way could give other files the first time, when no lock has a hash yet. `file://server/x` is a folder of another computer on Windows, and looking there can sign in to it.

`git` follows a server to another `https://` address, but not to `http://`. For a server in the own network that speaks nothing else, everybody who needs it can write this into the settings of `git`. It is their decision then, and not the one of the package. For `git://`, `protocol.git.allow` has to be `always` there, too:

```sh
git config --global url."http://git.local/".insteadOf https://git.local/
```

A package from the network can't have a dependency with a `file:///` address, and the paths for native libraries in its `mosaic.toml` can't lead out of the repository, also not to a folder of the system such as `/usr/local/lib`. The name of a computer in an address has only letters, digits and a few signs, because it can end up in the settings of `ssh`. Line breaks and other signs that control something aren't allowed, also not as `%0d`: older versions of `git` hand them on to the program that knows the passwords.

An address with a password in it isn't added, because `mosaic.toml` and `mosaic.lock` are for everybody. The same holds for a long name with digits, as in `https://ghp_…@github.com/ana/charts`, because that is how tokens look. One that is there already works, with a warning, and messages show it without the password.

Both files are TOML 1.0. Of what 1.1 adds, tables in braces may have line breaks, comments, and a comma after the last entry. The two new escapes, `\e` and `\x41`, are mistakes here, because nobody needs them in these files. Neither are there dates.

A `mosaic.toml` has at most 256 kB, a `mosaic.lock` 16 MB.

## When a tag isn't where the lock says

A version in `mosaic.lock` comes from the commit there, wherever its tag is. When it is fetched, the tags of the repository are asked for as well, and if none for this version names that commit, there is a warning with the code `package.moved`. Either the author has changed a version that others use already, or somebody has changed the lock: a line in a long file that few people read, and servers give out commits that no tag has ever named, some of them even commits from other people's copies of the repository. From here these look the same, so a person has to find out.

- **It costs nothing when everything is there.** Then nobody is asked, and nothing needs a network. For a repository from which something is fetched, there is one more question, which takes as long as `git ls-remote`.
- **It comes each time**, also without a network, because the note about the commit remembers it. Said only once, it would be lost in the first editor that fetches in the background. It ends when the entry is removed, so that the commit of the tag is used, with another version, or when the tag is back, for which `mosaic update` and the next fetching from there ask. Nothing else turns it off: a line in the lock for that could come with the same change.
- **It says where the package comes from** if another package needs it. There are no names in the lock, and the one in the message is what that other package calls it.
- **A dependency gets at most five of them**, with all that it leads to: first one for each repository, and at the end how many others there are. Otherwise the owner of one package could move a thousand tags, and nobody would find the one that matters.
- **A list of tags that can't be had is an error**, like anything else that can't be fetched. So a server can't keep quiet about it. It can still lie and list the old commit, but then the files are the ones with the hash in the lock all the same.
- **In CI it is a warning, too**, and doesn't change the exit code. The cache is empty there, so each build asks. Who wants to stop there looks for `package.moved` in what `mosaic check --json` writes.

## Changing `mosaic.toml`

`edit` changes the text and nothing else: comments, order, spaces and line breaks stay. The five ways to write a dependency are understood, and tables in braces can have many lines, as in TOML 1.1. A comment goes away only together with the line of an entry that goes away. The result is read again and compared with what was wanted; if it isn't the same, nothing is written and the message says so.

`add` and `update` write the file only if the packages could be found with it. If somebody else changes it in the meantime, they start again with the new text. Several commands at once wait for each other. Editors don't, so what they save in the moment between the last look and the new file, some microseconds, would be lost.

`mosaic.lock` is written only when every package could be read and has no mistake (except for packages that depend on each other in a circle, which hides nothing): a mistake can hide a dependency, and without its entry the next build would take whatever commit the tag names by then. What others write there during a download stays.

`format = 1` at the top says how the file is written. A lock with a larger number comes from a newer `mosaic`: this is an error with one sentence, and no command writes there. A lock without the number is as good as one with it, and gets it when it is written for another reason. Whoever changes the file so that an older `mosaic` would misread it, or lose something from it, makes the number larger. A new table that others may leave alone needs no new number, because everything but the packages stays letter by letter.

## Tests

`cargo test -p mosaic_package` needs `git`, but no network: the repositories are folders. It also kills processes that fetch, runs several at once, and answers as a server that sends too much.

`cargo run --release -p mosaic_package --example idle <folder>` measures how long it takes to find that there is nothing to do: 0.35 ms for five packages with 500 files.
