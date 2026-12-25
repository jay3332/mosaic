# A second look at packages

Status: working
Updated: 2026-12-25 04:59 UTC
Paths: `crates/mosaic_package`, and this report

Three people read the crate as it was in `41435b3`: (a) as the owner of a hostile repository, (b) as somebody whose computer stops, fills up or does several things at once, (c) as somebody who compares versions, locks and `mosaic.toml` with the specification and with other readers of TOML. They had 73 findings, about 55 different ones. Each was seen again with a test that fails, or by hand where that is said, and then corrected in a commit of its own.

All commits are on `local/look-package`, and the test is in the same commit. The numbers (a1, b2, …) are the places in the three lists.

Afterwards a fourth person checked all of it without believing it. What that found is under *Checked again*, and corrected here where this report said something else.

Then the five questions were answered in the board, and what follows from the answers is built. It is the first section below. A fifth person tried to break that, and to avoid, move and drown the new warning. What that found is under *Checked once more*, and corrected here.

## Done

### What was decided

**1. A tag that isn't where the lock says gives a warning** (a12, `59467cb`), `package.moved`:

> `mosaic.lock` has the commit 889dda60831c for `charts` 1.0.0, but the tag of this version names 4bc585aa7073
>
> Either the author has changed this version since, or somebody has changed `mosaic.lock`. Find out which.
>
> The commit in `mosaic.lock` is used. Remove its entry there only if you want the other one.

If there is no tag, it ends with "but the repository has no tag for this version", and the notes speak of an author who has withdrawn it.

- It stands at the dependency in the user's `mosaic.toml`. For a package that another one needs, a note says which, and the address of its repository: the lock has no names, and the other package has chosen the one in the message. If both commits begin with the same 12 digits, as many are shown as it takes to tell them apart.
- **At most five for a dependency** with all that it leads to: first one for each repository, then others, and a last one that says how many more there are.
- **When it is asked:** only when something from this repository is fetched, with one `git ls-remote --tags` for each repository. If everything is there, nobody is asked and no network is needed.
- **It comes again each time**, also without a network, because the note about the commit in the cache remembers it. The first one who fetches is often an editor in the background, and there a message that comes once is lost. It ends when the entry is removed, with another version, or when the tag is back, for which `mosaic update` and the next fetching from this repository ask. Nothing else turns it off, because a line in the lock for that could come with the same change.
- A tag with a message is an object of its own, and its commit counts. With two tags for a version, `1.0.0` and `v1.0.0`, one that names the commit is enough. A commit that the tag named earlier can't be told from one that it never named, so the message doesn't say which it is.
- Nobody can keep it quiet: an entry in the lock can't, and if the list of tags can't be had, this is an error, like any other fetching that fails. A server can lie and list the old commit. The files are still the ones with the hash in the lock.
- **In CI** it is a warning as well, and the exit code stays 0. The cache is empty there, so each build asks. Who wants to stop looks for `package.moved` in `mosaic check --json`.
- What was in a cache before this change is compared when something else is fetched from the repository, or by `mosaic update` for the repositories that the user's `mosaic.toml` names, and not before. The same holds if an older `mosaic` fetches into the same cache.

**2. Only `https://`, `ssh://`, `git@` and folders of this computer** (a20, `1ad214f`, `29a61bf`), for the project, for the packages that it uses, and for `add`. Each message has the address and what to write in its place: "anybody on the way can change what comes from `http://a.b/c`, so write `https://a.b/c`".

- `github.com/ana/charts` in `add` becomes `https://github.com/ana/charts`, as before. `ana@host:path` works like `git@`, because it is the same as `ssh://ana@host/path`.
- `file://server/x`, `file:////server/x`, the same with `%2F` or `%5C`, and `C:\…` or `\\server\x` as an address are refused on every system. On Windows, looking at a folder of another computer can sign in to it. `path = "…"` could only be relative before, too.
- `git` doesn't follow a server from `https://` to `http://` any more. By hand with a server on this machine that has a certificate: before, 139 requests without encryption were made, and now none.
- An own server that has only `http://` still works if the user writes `insteadOf` into the settings of `git`. The README shows how. Then it is the user's decision, and not the one of a package. `git://` also needs the user's own `protocol.git.allow`.
- Line breaks and other signs that control something are refused, also as `%0d` (`17f2d2f`), and so is `file:///??/…`.
- Addresses in the lock are only compared with others, and never fetched from, so they need no rule.

**3. `GIT_ASKPASS` stays off in CI.** This is as it was. The README says it.

**4. `format = 1` is at the top of the lock** (`42d2763`). A larger number gives "`mosaic.lock` was written by a newer `mosaic`, so this one has to be updated", an error, and nothing writes into the file: not a check, not `add`, `remove` or `update`, and not one that was at work when the newer lock came. These three still change `mosaic.toml`, as with other mistakes in a lock. 0, a negative number, a text or a list each give one message that says what belongs there.

- A lock without the number is read as before. It gets the number when it is written for another reason. A check alone doesn't write it, because then each project would have a changed file for no gain.
- With an empty cache and no network, "can't be fetched" can stand beside the message about the newer lock.

**5. Tables in braces can have several lines** (`8fa73f9`), with comments and with a comma after the last entry, in `mosaic.toml` and in the lock. `add`, `remove` and `update` change them and leave the other lines, their order and their comments alone. A comment goes only with the line of an entry that goes. A new entry gets a line of its own if the others have one, and goes where it belongs if they are sorted.

- Nothing else of TOML 1.1 is read: the escapes `\e` and `\x41`, and dates, are still mistakes.
- What changes in a dependency that is there is always only its version. For a repository in the place of a path under the same name, `add` asks for another name.
- A line break in the middle of an entry, as after `=`, is a mistake in 1.1, too. In the first line of a table it still gives two or three messages in place of one.

**Two things that came up on the way:**

- **Thousands of versions that aren't there took all memory** (`c231d4b`). Each error had its own list of all versions of the repository. By hand with a repository of 300,000 tags and a `mosaic.toml` that asks it for 2,000 versions it doesn't have: before, the program ended after 94 s, because it needed more than the 6 GB that it was allowed; now the same takes 2.7 s and 233 MB.
- The four changes made an idle check 1 % slower at first. `450162b` takes that back.

### A project or a package of a stranger could do harm

- **Checking a cloned project could run any program** (a1, b12, `b22bf7f`). See it: a project whose folder is a bare repository at the same time, with `HEAD`, `objects`, `refs` and a `config` that has `sshCommand = "any program"`. `git clone` brings that along. With a dependency at an `ssh://` address, `mosaic check` ran the program, because `git ls-remote` ran in the current folder and read its settings. An editor may do the same when the folder is opened. Now `git` is told that its repository is at a place where nothing can be, so it doesn't look for one, and on Linux and macOS it doesn't run in the current folder either. This also corrects that no package could be fetched where the project's own `.git` was broken.
- **One repository could pass for another in the cache** (a2, `9500a56`). The name of the folder had 48 bits of a hash, and nobody compared the address. A pair with the same 48 bits was found in a minute, and an address for the folder of a known package would take some hours on a good graphics card (an estimate). It has 128 bits now.
- **A repository of 68 kB kept `mosaic` busy for days** (a3, a11, b6, `591d784`). Hidden files, links and empty folders weren't counted, and folders can contain each other. Now everything in a commit counts, up to 80,000 entries.
- **A small repository could fill the disk** (a4, `a0c9fa4`). Each version had a limit, but not all together. Now a program has at most 5,000 versions and 4 GiB. By hand: 20 versions of 250 MB each stop at 4.0 GB, and a second run adds nothing.
- **A long `mosaic.toml` took hours, and one long key ended the program** (a5, b5, b17, c6, c7, `aa5298e`, `9d51eba`, `aa5561a`). 200 kB of `a.a.a.…` overflowed the stack of the language server, and 80,000 keys took 13 s. Now the file has at most 256 kB, a key 64 parts, keys are found through an index, and messages show at most 400 characters of a stranger's text.
- **A server could take all memory and time** (a6, b9, part of b13, `6d64bab`). Only the size of the download had a limit, and only the first process was stopped. Now lists of tags and downloads have limits in time and memory, and everything that `git` has started is stopped with it. By hand: a list without an end stops at 512 MB, a server that says nothing after 2 minutes, and nothing goes on afterwards.
- **`git` did ask for passwords** (a7, a14, b10, `4d24d1d`). With `GIT_ASKPASS`, up to eight windows at once, for a server that a stranger's package had named. Now nothing is asked, in windows or terminals. Credential helpers and SSH agents work as before. With an own command for SSH, this was only true after *Checked again*.
- **Without a home folder the cache was `/tmp/mosaic`** (a8, b7, b23, `4d7f86e`), where any user can put files. Now there is a message that names `MOSAIC_CACHE`. A path that isn't absolute is taken from the current folder once, so that it can't be an option for `git`.
- **`mosaic.lock` as a link wrote into other files** (a9, `994ff72`, `aa5298e`). A check doesn't write through a link that leads out of the package any more, and reads neither devices nor pipes.
- **Packages that all depend on each other took memory with the third power of their number, and a long chain ended the language server** (a10, a19, `70bbee9`). At most ten circles are reported, and nothing calls itself for each package.
- **Passwords in addresses** (a13, `70884c8`). `add` wrote them into both files and showed them. Now it refuses. One that is there already works, with a warning, and no message shows it.
- **Addresses with signs for a shell** (a20, second half, `34b1d12`, `6e4d261`). `ssh://h$(x)/y` reached `ssh` as it was. Names of computers have only letters, digits and `.-_:[]` now.
- **Native files outside of the package** (a21, `c4e06ff`). `[link.z] sources = ["../../../etc/passwd"]` in a package from a repository is refused. So is a folder of the system such as `/usr/local/lib`. Nothing compiles these files yet.

### Files of people got lost or changed

- **Any mistake in `mosaic.toml` emptied `mosaic.lock`** (b1, `93c13c0`). Forget a quote, let the editor check, and all commits and hashes were gone; the next build took whatever the tags named by then. Now the lock is only written when nothing is wrong.
- **A lock that can't be read counted as none** (b2, c1, `aa5298e`), so a moved tag was accepted with exit 0. It is an error now, and the file stays.
- **What a lock contradicts or ignores is said** (c2, c3, c4, `c5f2044`, `402f973`): `[package]` in place of `[[package]]`, two entries for one version, and marks that `git` leaves after a merge.
- **Several `add` at once lost most of them, each with a message of success** (b3, b4, c5, `97474d1`). With 20 at once, 2 to 5 were left. Now they wait for each other, and what others write into the lock during a download stays. Editors don't wait: what they save within some microseconds could still be lost, and the README says so.
- **`mosaic.toml` got other rights and another owner** (b14, c21, `04ab1e8`), files stayed beside it after a kill (b26, c22), two containers could use the same name for one (b25), and after a power cut it could be empty (b29). The power cut is by reading only.
- **What others write in a lock could break it** (c23, `0d38e08`): `[[ package ]]`, tables inside of an entry, lists over several lines. Tables are found with the reader of TOML now.

### The cache

- **After a tag has moved, two people of a team got different commits, and the advice in the message didn't help** (a16, c18, `97db1b8`). Without an entry in the lock, the repository is asked again, if the last time was more than a minute ago. Without a network, the last known commit is used.
- A file that got its old time back is noticed on Linux and macOS (b18, `8be20c8`, `cfec9b8`). A hidden file of a file manager doesn't look like an attack any more (a17, `2823d1d`). A file that can't be read is fetched again (b20, `34e9666`). A folder that was replaced stays for a day after that, however old it is (b8, `bf6b8b8`). Two at once without locks for files take different names (b19, `188d04e`). A note that can't be written doesn't leave a copy each time (b21, `39c3193`). `packages` can be a link to another disk (b22, `23f6103`).
- **One process that hangs made all others wait for ever** (b13, `1e2c218`). They give up after 20 minutes and say which process it is.
- A moment without a network isn't taken for "the commit is gone", which fetched the whole history (b16, `e348286`). `GIT_QUARANTINE_PATH` and `GIT_DEFAULT_HASH` don't stop anything (a15, b11, b28, `20560a2`). Without permission for more threads it goes on with fewer (b27, `90c48f5`; by hand, because tests run as root, for whom the limit doesn't hold).

### `mosaic.toml` and its messages

- `version = 2.10` got the fix `"2.1"`, an older version (c8, `549ab1e`). "Add a version" broke files with headers (c11, `739785a`). "Add `name`" went in front of the byte order mark (c12, `ac991bf`).
- A table in braces over several lines got four messages, of which three weren't true, and a wrong fix (c13, `8bac1b8`). It got one after that, and is allowed now. Keys below a broken header get none.
- The reader accepted 53 of the invalid files of [toml-test](https://github.com/toml-lang/toml-test) (c14, `f0b96e8`). Now all 709 files for TOML 1.0 give what they should, except the 19 with dates, which no file of Mosaic has, and the five that only show what 1.1 allows in braces.
- `add …@latest`, `@^2` or `@2.1.0-beta` said that the repository isn't there (c15, `cda09fd`). `add` with another spelling of an address moved the entry and lost its comments (c16, `d3d8458`). Dependencies that end with `}}` couldn't be changed (c17, `63d8826`). `git@GitHub.com:` and `git@github.com:` were two repositories (c10, `c63a75e`).
- Messages that named the wrong reason (b24): a file that can't be read had "`name` is missing" (`aa5298e`), a name that isn't Unicode was "on another drive" (`9c84725`), a cache that was removed was "its tag doesn't name a commit" (`e348286`).
- **"This is a `Dot`, and a `Dot` is expected"** (c9, `c018347`): one repository under two addresses is two packages. There is a warning now where the user can change one of the addresses. The message about the types is under *For others*.

### Corrected by others

- Names that are one file on macOS (a18): `686d9f8` and `6bae133`, with accents, `ß` and `ς`.
- The specification says that the lock has every version that is collected (c19).

### Not corrected

- **`git` goes on alone after `mosaic` is killed** (b15). It ends when the server has finished. Nothing in this crate can prevent that. For `SIGTERM`, see *For others*. The README says it.
- **The specification doesn't say that `source` stays inside of the package** (c20). See *For others*.

## How it was tested

### The state now

On x86-64 with Linux, Git 2.43 and four cores, while others were compiling with a load of 13 to 24. The shared branch was taken in three times, last in `3607925`, and these are about the state after that, except where another commit is named.

- `cargo fmt -p mosaic_package --check` and `cargo clippy -p mosaic_package --all-targets --no-deps -- -D warnings`: nothing. `cargo test -p mosaic_package`: 114 passed as root, and the same 114 as another user (`nobody`, with an empty home folder; nothing is left there or in the folder for temporary files). No test needs or avoids root.
- What uses this crate, for `9c21e37`, before the shared branch was taken in the last time: `cargo test -p mosaic_check --lib -- package` 24 passed, `mosaic_tools` 107, `mosaic_cli` 49. For `b46851e`: `mosaic_locale` 59, `mosaic_lsp` 87, and `mosaic_mcp` 46 with 2 failed, see *For others*.
- After it, for `3607925`: `mosaic_check --lib -- package` 24 passed, `mosaic_locale` 60. In `mosaic_tools` 3 fail, in `mosaic_cli` 2, in `mosaic_lsp` 3 and in `mosaic_mcp` 5. I read the reasons of all but one (`seeing::every_example` in `mosaic_cli`, about views without a place): other sentences in the documentation of the library, colors, a fix that isn't certain any more, and three times the answer 503. None is about packages. The answer 503 was there before, and the others came with the shared branch.
- **An idle check is as fast as before.** Counted by valgrind (`--tool=callgrind`) for `idle` with five packages of 100 files each, 201 rounds and the start, in turn: 231.98 and 231.87 million instructions for the program of `4932ed6`, 232.03 and 232.02 million for `9c21e37`. Before the decisions it was 230.4 to 230.5 with another copy of the same folder.
- CI, run 51724563438 for `3607925`: all tests of `mosaic_package` passed, 114 on Ubuntu and 99 on Windows, and `clippy` of Rust 1.100 has nothing to say. The run failed in seven jobs, the same ones that fail on the shared branch in run 51723735583, where two more fail: "Test" on Ubuntu and Windows, "Runtime library" on both systems, "Browser runtime", "Editors" and "Specification". In the tests that failed, none is about packages.

### The decisions

- **Each change has tests that fail without it.** The tests of `8fa73f9` with the code from before the decisions, so for 2, 4 and 5: 91 passed and 16 failed. The tests of today with the comparison of tags taken out, for 1: 104 passed and 6 failed. `a_server_that_leads_to_http` alone fails if only `git`'s settings about protocols are as before. The test for the shared list of versions doesn't compile without it, so that one was only shown by hand.
- **The reader of TOML**: of the 720 files of toml-test for TOML 1.1, 694 give what they should. 23 have dates and 3 the escapes `\e` and `\x`, which aren't read on purpose. No invalid file is accepted. Against the crate `toml` 1.2.3 with 6 million random texts, there was one kind of difference: that crate accepts a line break around the `=` in braces, and the grammar of TOML 1.1 and toml-test don't.

Not tried: a real server with `ssh://` or `git@`, and a folder of another computer on Windows (only that the address is refused).

### Checked once more

With the program itself, as the owner of a repository who changes two lines of a lock in a pull request: the commit and the hash of one package, for a commit that no tag has ever named.

These went through, and are corrected now, each with a test that fails without the correction:

- **Whoever stopped the first build between two steps never saw the warning** (`6142f13`). The note about the commit was written first, and that no tag names it came later, after all other versions of the repository were unpacked. From then on nobody asked again. Now the note says it from the start.
- **A package of a stranger could hide it among others** (`c0ff272`, `d8e1c59`). A dependency that asks for 1,500 versions of its own and then moves their tags gave 1,501 warnings, `mosaic check` shows 50, and the one that mattered wasn't there. Now these are seven, with that one at the dependency that leads to it. If the stranger's package asks for the same version first, it is the second one of six.
- **It could name another package** (`f62f2e9`). The message has the name that the package which asks has given it, `zz` for `charts`, and said "remove the entry" for a file without names. Now a note has the address. The two sentences about what it can mean, and what is used now, are new as well: "its tag", "the entry" and "that one" weren't clear to somebody who sees this for the first time.
- **For honest people it stayed for ever** (`bd20f40`). `mosaic update` asked only the repositories in the user's `mosaic.toml`. If the tag of a package that another one needs was put back, the message said until the entry was removed that it isn't there. Now `mosaic update` without a name asks these repositories again, too.
- **`%0d` in the name of a user** (`17f2d2f`). `https://%0dhost=github.com%0d@example.com/x` was an address, and older versions of `git` give the line break to the program that knows the passwords, which can then answer for the other computer. The Git of Ubuntu here refuses it.
- **`remove` left holes** in tables in braces (`65cf044`): with `a.git = …, a.version = …,` in one line, the spaces between the two stayed, and an empty line at the end of a table.

Code that no command could reach is gone (`b46851e`): it put a repository in the place of a path, over several lines.

These held:

- **`http://` and `git://`.** A server on this machine with a certificate that leads to one without: for the first request and for a later one, with the settings of `git` as they come, with `http.followRedirects = true`, and with all protocols allowed. No request came there in six tries; `git` alone follows it. `HTTP://`, `http::http://…`, `https::http://…` and `ext::…` are no addresses. Only `insteadOf` in the settings of the user leads to `http://`, as it should. Submodules aren't fetched.
- **An old and a new `mosaic`**, the program of `29a61bf`, in turn on the same project and cache: a lock without the number stays as it is until something in it changes; then it gets the number, and the old one keeps it. Nothing goes back and forth. With `format = 2`, the new one stops in `check`, `add`, `remove` and `update`, and the file stays as it is. The old one doesn't know the number: it stops only if the entries look different. It refuses braces over several lines with one message.
- **Braces over several lines** against `tomli` 2.4.0, which reads TOML 1.1, with 600,000 random texts, half of them damaged: the same result for each, apart from nine with the escapes of 1.1. `tomllib` of Python 3.13 reads 1.0 and refuses 125,000 of those that are right in 1.1. For the others it gives the same. The only difference is that a line break of Windows in a text over several lines stays one here. toml-test in the version of `toml-test-data` 2.14.1: 686 of 712 files are right, 23 have dates and 3 the escapes. 20,000 levels of braces, 200,000 commas and 60,000 comments: at most 0.02 s.
- **450,000 random changes** by `add`, `remove` and `update` in all ways to write dependencies: all were made, all mean what they should, and no line and no comment about something else was lost. 60,000 times something was added and removed again: the text is the same, or it has another comma, other spaces, or an empty `[dependencies]`.
- **27 changes in the new code**, each taking something out of it. A test failed for 22 of them. The other five have tests now (`9c21e37`): none of them was a mistake.

This stays:

- The exit code is 0, so a warning in CI is only seen by who looks. A server can list a commit that it doesn't have as a tag. Both follow from the decision.
- A package with five repositories of its own can still push the warning about another one into the last line, which only says how many more there are. It names itself with that, and without it the others are shown.
- Who wants to keep the old commit has the warning for as long as the author doesn't put the tag back.
- `file:///net/server/x` is a folder of another computer where the system mounts it by itself. That is a setting of this computer. `file:///??/…` is refused by what is known about paths on Windows, and nobody has tried it there.

### The first two rounds

On x86-64 with Linux, Git 2.43 and four cores. Others were compiling at the same time, with a load of 15 to 28.

- `cargo fmt -p mosaic_package --check`: nothing. `cargo clippy -p mosaic_package --all-targets --no-deps -- -D warnings`: nothing. `cargo test -p mosaic_package`: 94 passed. There were 50 before the first correction.
- `cargo test -p mosaic_check --lib -- package`: 22 passed. `cargo test -p mosaic_tools`: 98 passed, 1 failed. It is `every_template_is_right`: "there is no name `Router` here" in a template. The report of packages-2 has the same failure on the shared branch.
- CI, run 51689103618 for `cfec9b8`, before *Checked again*: the tests passed, with 91 of `mosaic_package` on Ubuntu and 76 on Windows. The run failed in two places that I haven't touched: `clippy` of Rust 1.100 stops in `mosaic_interp` and says nothing about this crate, and in "Runtime library" `a_screen_reader` and `services` of `mosaic_rt` failed. Run 51698144284, after *Checked again*: 94 passed on Ubuntu and 79 on Windows, and the same two places failed.
- **Nothing to do is 3 to 4 % slower than before.** `idle` with five packages of 100 files each, the programs of `1c2ee77` and now in turn, eight times each, with a load of 24: 0.469 to 0.493 ms at best before, 0.482 to 0.506 ms now. Counted by valgrind (`--tool=callgrind`), it is 2.5 % more instructions: 230.4 million in place of 224.9 for 201 rounds and the start. A first measurement said 2 % and 1.6 %. The first corrections made it 8 % slower, so `2aee65d` and `cfec9b8` make strings, names, times and hashes cheaper.
- The reader of TOML against Python's `tomllib` with 210,000 random and damaged texts: the only difference is that numbers beyond 64 bits are refused here. 15,000 random changes of `mosaic.toml`: each gave what was wanted, and none was refused. A comment in a line that is removed goes with it, as before.
- By hand, because a test would take too long or needs another user: the endless and the silent server, a version of 255 MB (it still works), a commit with a message of 1 GB (refused), 20 versions of 250 MB, and nine packages for a user who may start 3 to 80 processes.

### What the reviewers tried and what held

- Addresses that are options or name programs, redirects to `file://`, filters, attributes, LFS, replaced commits, hooks of the user, and trees that `git` itself never writes (`../../x`, a file and a folder with one name): nothing ran, nothing was written outside, and the hash was always the one that `sha256sum` gives.
- Choosing versions against a model written from chapter 7 alone: 273 random programs with up to 2,998 repositories, the same result each time and in any order.
- A full disk at 20 sizes, 31 of 240 processes killed, the cache removed under 240 processes, `mosaic.toml` and `mosaic.lock` stopped at each of 164 writes: never half a file and never a wrong version.
- 30,000 random changes of `mosaic.toml`: no comment on a line of its own and no other line was lost.
- SHA-256 against Python for 1,240 lengths.

### Checked again

The tests of each of the 48 commits that change code were run with the code from before that commit.

- For 39 commits at least one test failed, as it should: with a wrong result, an end of the program (`9d51eba`, `70bbee9`), or no end (`591d784`: `git ls-tree` was still running after five minutes).
- `6d64bab`, `a0c9fa4`, `188d04e` and `1e2c218` can't be tried this way, because their tests use functions that weren't there. The corrected lines were taken out of the code of today instead, one at a time. A test failed or never ended each time, for `188d04e` in 24 of 40 runs, because it needs two threads at the same moment.
- `34e9666` (a file that can't be read) passes without the correction when tests run as root, as they do here. As another user it fails without it, and all 94 tests pass there, too.
- `90c48f5` (few threads) has no test. By hand, as a user who may have 6 processes: the old program ends with a panic, the new one says which versions can't be fetched. `2aee65d`, `a5b328b` and `cfec9b8` only make things faster, so nothing can fail.

These could still be reached in another way, and are corrected now, each with a test that fails without the correction, except where that is said:

- **A long line in `mosaic.lock` could take hours** (as a5, `e71710d`). Each `'text'` looked at all of the rest of its line. 240 kB took 1.4 s, four times as much for twice the length, and a lock can have 16 MB. 14,820 texts made of all pairs of signs and words that mean something in TOML found no other one that grows like this.
- **A repository of 700 kB kept `mosaic` busy for longer than a minute, and a larger one for as long as it wanted** (as a3 and a5, `860908c`, `67aae6d`). Its ten packages had 8,000 paths each that lead nowhere, and each message was compared with all others. And a version could name thousands of servers that say nothing, with two minutes for each. Now a program can have 50,000 dependencies, a version gets ten messages, and after 40 repositories that fail no other one is asked. The same repository takes 2 s now, with a load of 24.
- **SSH still asked on the terminal if the user has a command of their own**, such as `ssh -i key` in `core.sshCommand` (as a7, `d47cdd5`). By hand with a server on this machine: before, it waited for an answer about the key of the server; now it says `Host key verification failed` after 0.1 s. This needs OpenSSH 8.4 or newer.
- **A process that hangs could still make all others wait for ever** (as b13, `6fb5681`), if it was stopped while it removed what others had left in `packages/work/`. By hand: still waiting after 15 s. Now there are 20 minutes here, too, and the message has its number.
- **A token in the place of a name was written into `mosaic.toml`** (as a13, `c900e8f`), as in `https://ghp_…@github.com/ana/charts`. Now an address with a name of 26 signs or more that has digits, and isn't a mail address, isn't added. And a password of more than 400 signs was shown in a message, because that was shortened first (`4b9ff8d`).
- **Without a network** (as a16, `2b4fc27`): each look for packages waited for the server again, up to two minutes, and could end with another commit than the look before. And what was there already was counted twice for the 5,000 versions and 4 GiB. A note with a time that is still to come, from a clock that was wrong, was never asked about again (`1b2d51a`).
- **On Windows, `mosaic add` could say "Access is denied" or "there is no such file" while another one wrote `mosaic.toml`** (as b3, `9f481dd`). CI found it: `several_changes_at_once` failed in run 51695703426, and had passed in the one before. A lock that isn't there for this moment would also have counted as none. Now the file is read again. It passed in run 51698144284. Because it only fails sometimes, and nobody has a Windows here, one run doesn't prove that this is enough.
- A process that was stopped between two steps could leave the mark of a folder that is gone, and the next folder of that name would have had no day (as b8, `e0dc410`). By reading only: there is no test.

### What nobody tried

- Windows and macOS by hand. CI runs the tests on Windows; macOS only on the shared branch. On Windows there is no limit for memory, and `taskkill` stops the family of a process.
- Real servers over `https` and `ssh`: the network here doesn't allow it.
- Git 3, or one older than 2.43. NFS or SMB. A real power cut, and a clock that goes back.
- A real editor with the language server while files are broken.
- A long chain of deltas that needs more than 15 minutes to unpack.
- What `git` writes is read by another thread, which gets one more second after `git` has ended. If a computer is so busy that this isn't enough, a list of tags could be cut without a word. It didn't happen in 15 runs of all tests with the lowest priority and a load of 25 to 31.
- A `mosaic.lock` of 16 MB with a mistake in each line gives 2.7 million messages and takes 1.1 GB. Whoever shows them should stop earlier.

## Questions

None. The five that stood here were answered, and *What was decided* says what is built.

## For others

- **The code `package.moved`** isn't registered yet, so `mosaic explain package.moved` doesn't know it. A test wants the rule in the specification and the entry in `mosaic_check` at the same time, so they have to come together:
  1. In chapter 7 under *The lock*, after "wherever the tag is by then.": "When a tool fetches a version that has an entry, it also asks for the tags of the repository, and it warns if none of them for this version names that commit. If the files are there already, it doesn't need to ask, and warns again about what it heard last."
  2. After it: `#error-rule("package.moved", severity: "warning")[The commit in ``mosaic.lock`` for a version isn't the one that a tag for this version names, or there is no such tag any more. This is found out when the version is fetched.]`, with single backticks.
  3. In `crates/mosaic_check/src/codes/packages.rs`, between `package.file` and `package.refused`, a `warning(…)` with the title "The tag of a version names another commit than `mosaic.lock`" and the text "A version comes from the commit in `mosaic.lock`, also if somebody moves its tag later. Then others may get something else under the same number. Either the author has changed a version that was published already, or somebody has changed the lock, and the commit there is one that the author never published. Ask the author, or look at who changed the lock. To take the commit that the tag names now, remove the entry from `mosaic.lock`." The examples can be those of `package.changed`.
  4. `package.moved` in `NOT_SHOWN` in `codes/tests/mod.rs` ("it needs a repository on the network"), in `ELSEWHERE` in `codes/tests/checked.rs` if the test asks for it, and in the list in `mosaic_fuzz/src/mistake/codes.rs` ("it needs a repository of versions"). Then `python3 spec/diagnostics.py`.
- **Sentences for chapter 7 that the other decisions need:**
  - Under *Dependencies and versions*, in the point about `git`: "It begins with `https://` or `ssh://`, has the form `git@host:path`, or begins with `file:///` for a folder on the same computer. Other addresses are mistakes, also in packages from a repository." And after the list: "While fetching, a tool doesn't follow a server from `https://` to `http://`."
  - In the last rule of *The files of a version*, `file:///` in place of `file://`.
  - Under *The lock*, before the example: "It begins with `format = 1`. A lock without this line means the same. One with a larger number comes from a newer tool: that is an error, and the file stays as it is." The example gets the line `format = 1` and an empty line at the top.
  - Where chapter 7 says that `mosaic.toml` is a TOML file: "It is TOML 1.0, and as in TOML 1.1, a table in braces can have line breaks, comments, and a comma after the last entry. The same holds for `mosaic.lock`."
  - The rule of `package.file`: "`mosaic.toml` or `mosaic.lock` can't be read, …", because mistakes in the lock have this code.
- **`mosaic_locale`** reads files with translations with the same reader, so tables in braces can have several lines there, too. By reading: when it changes such a translation, it writes the whole table anew on one line, and comments in it are lost. Its tests pass.
- **`mosaic_check`**: one place in the test `the_lock_keeps_the_commit` expected no message after a tag has moved, and expects the warning now (`a20d8ec`).
- **Specification, chapter 7, from the first round** (nothing was changed there): at most 80,000 files, folders and links in a commit; `mosaic.toml` at most 256 kB; a program at most 5,000 versions, 4 GiB and 50,000 dependencies; paths in `link.x` of a package from a repository stay inside of it, which is `package.refused`, also for a folder of the system such as `/usr/local/lib`: a package that only wraps a library of the system can't say where it is, and the package that is built has to; `source` stays inside of the package.
- **`mosaic_check`**: if two types in a message have the same name, say the package, version and address of each. `locate` in `package/load.rs` reads `mosaic.toml` without a limit, and takes the one of a folder above for a single file, also if it belongs to another user.
- **`mosaic_cli`**: `SIGTERM` could end the `git` that runs. While it waits for another process, nothing is shown; "waiting for process 123" would help.
- **Commands that will build or run a program**, such as `run` or `try`, have to show the warnings about packages, and not only errors. Today `check`, `fix` and `update` do.
- **`mosaic_mcp`**: on a computer that is busy, two of the tests in `tests/server/http.rs` get the answer 503 in place of the one that they expect, and not the same two each time: all of them ask one server at once.
- **The machine of the reviewers**: a test made the folder `/nonexistent`, with a small cache, as root. A person should remove it.

## To go on

- **Finished**: the 55 corrections of the first two rounds, and the decisions of the board (a warning when a tag has moved, addresses, `format = 1` in the lock, braces over several lines). All of it is read and tried by somebody who hadn't written it, and the shared branch is taken in. Nothing is half done.
- **Next**: a merge. Nothing is left to do in this crate. The sentences for chapter 7 and the code `package.moved` under *For others* belong to whoever writes the specification.
- **Red, not because of this**: tests of `mosaic_tools`, `mosaic_cli`, `mosaic_lsp` and `mosaic_mcp` that came red with the shared branch. They are under *The state now*. All tests of this crate pass.
