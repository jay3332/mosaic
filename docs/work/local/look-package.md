# A second look at packages

Status: working
Updated: 2026-12-25 01:07 UTC
Paths: `crates/mosaic_package`, and this report

Three people read the crate as it was in `41435b3`: (a) as the owner of a hostile repository, (b) as somebody whose computer stops, fills up or does several things at once, (c) as somebody who compares versions, locks and `mosaic.toml` with the specification and with other readers of TOML. They had 73 findings, about 55 different ones. Each was seen again with a test that fails, or by hand where that is said, and then corrected in a commit of its own.

All commits are on `local/look-package`, and the test is in the same commit. The numbers (a1, b2, …) are the places in the three lists.

Afterwards a fourth person checked all of it without believing it. What that found is under *Checked again*, and corrected here where this report said something else.

## Done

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
- A table in braces over several lines got four messages, of which three weren't true, and a wrong fix (c13, `8bac1b8`). It gets one now, and keys below a broken header get none.
- The reader accepted 53 of the invalid files of [toml-test](https://github.com/toml-lang/toml-test) (c14, `f0b96e8`). Now all 709 files for TOML 1.0 give what they should, except the 19 with dates, which no file of Mosaic has.
- `add …@latest`, `@^2` or `@2.1.0-beta` said that the repository isn't there (c15, `cda09fd`). `add` with another spelling of an address moved the entry and lost its comments (c16, `d3d8458`). Dependencies that end with `}}` couldn't be changed (c17, `63d8826`). `git@GitHub.com:` and `git@github.com:` were two repositories (c10, `c63a75e`).
- Messages that named the wrong reason (b24): a file that can't be read had "`name` is missing" (`aa5298e`), a name that isn't Unicode was "on another drive" (`9c84725`), a cache that was removed was "its tag doesn't name a commit" (`e348286`).
- **"This is a `Dot`, and a `Dot` is expected"** (c9, `c018347`): one repository under two addresses is two packages. There is a warning now where the user can change one of the addresses. The message about the types is under *For others*.

### Corrected by others

- Names that are one file on macOS (a18): `686d9f8` and `6bae133`, with accents, `ß` and `ς`.
- The specification says that the lock has every version that is collected (c19).

### Not corrected

- **A lock can name a stranger's commit under a trusted address** (a12). Question 1.
- **Packages can name `http://` and `git://` addresses, also in the user's own network** (a20, first half). Question 2.
- **`git` goes on alone after `mosaic` is killed** (b15). It ends when the server has finished. Nothing in this crate can prevent that. For `SIGTERM`, see *For others*. The README says it.
- **The specification doesn't say that `source` stays inside of the package** (c20). See *For others*.

## How it was tested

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

1. **Should `mosaic` say when a lock names a commit that the tag doesn't?** In a pull request that changes two lines of digits, `github.com/ana/charts 2.1.0` can be anybody's code, and GitHub probably gives out commits of forks under the address of the original. Asking for the tags whenever a locked version is fetched costs one request for each repository in a fresh build, and nothing afterwards. A tag that was moved for a good reason would give the warning, too. I would do it. Meanwhile the commit in the lock is used without a word, as chapter 7 says.
2. **Should packages from the network only name `https://`, `ssh://` and `git@`?** Adding a package lets a stranger send simple requests into the user's network, and with `http://` somebody on the way can give other files the first time. The user's own `mosaic.toml` could still have them. I would do it, with a sentence in chapter 7. Meanwhile all are allowed.
3. **Should `GIT_ASKPASS` count in CI?** Some scripts give the token this way. It isn't used, because a package of a stranger could name the server that gets it. A credential helper is bound to a server. Meanwhile it stays off, and the README says so.
4. **Should a lock have a number for its form?** With `format = 1` at the top, an old `mosaic` could say "written by a newer one". Now it leaves out what it doesn't know in an entry when it writes the list again. It is cheap before the first release, and not afterwards. Meanwhile there is none.
5. **Are tables in braces over several lines fine?** TOML 1.1 allows them, and people write them. They are understood already and only reported as a mistake, so this is one line. Meanwhile they are refused, because editors that read TOML 1.0 refuse them.

## For others

- **Specification, chapter 7** (nothing was changed there): at most 80,000 files, folders and links in a commit; `mosaic.toml` at most 256 kB; a program at most 5,000 versions, 4 GiB and 50,000 dependencies; paths in `link.x` of a package from a repository stay inside of it, which is `package.refused`, also for a folder of the system such as `/usr/local/lib`: a package that only wraps a library of the system can't say where it is, and the package that is built has to; `source` stays inside of the package.
- **`mosaic_check`**: if two types in a message have the same name, say the package, version and address of each. `locate` in `package/load.rs` reads `mosaic.toml` without a limit, and takes the one of a folder above for a single file, also if it belongs to another user.
- **`mosaic_cli`**: `SIGTERM` could end the `git` that runs. While it waits for another process, nothing is shown; "waiting for process 123" would help.
- **The machine of the reviewers**: a test made the folder `/nonexistent`, with a small cache, as root. A person should remove it.
