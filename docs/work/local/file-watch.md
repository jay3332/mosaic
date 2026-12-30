# The system tells when a file changes
Status: ready
Updated: 2026-12-30 00:50 UTC
Paths: `crates/mosaic_watch` (new), `crates/mosaic_tools/src/watch.rs`, `Orders` in `crates/mosaic_preview/src/source.rs`, one line in `docs/design/architecture.md`

Point 2 of [the report of `race`](https://github.com/jay3332/mosaic/blob/local/race/docs/work/local/race.md#for-others): `mosaic run` and `mosaic check --watch` looked at all files again and again, with a pause that is 50 times as long as a look. So they began up to a second and a half after a file was saved with 1,000 files, up to 7 seconds with 5,000, and they used the processor while nothing happened.

## Done
**A new crate, `mosaic_watch`**, without other dependencies than `libc` and `windows-sys`, which the repository has already. It gets a list of files and folders, sleeps, and says at which paths something may have happened:

- Linux: inotify, with a watch for each folder below a place and for the folders above it. Folders and not files, because editors replace files.
- macOS: FSEvents, with one stream for everything, and kqueue for links on the way to a place, which a stream follows without a word.
- Windows: `ReadDirectoryChangesW`, once for each place and for the folder around it, on one completion port.

**`Watcher` keeps its outside**, with one more function: `waker()`, for whoever wants to end its sleep. Before, it asked `go_on` at every look; now it asks before each sleep. `Orders::give` in the preview uses that, so an order such as "make all fixes" is taken at once as well.

**What is told is only a reason to look.** The looks and what they compare are the same as before. So:

- Before each sleep it looks at everything once, after it has begun to listen. What happens in between is told.
- After a message it only looks at the files that the message names, and at everything below those that are folders. That is safe if the whole way to the file is followed under the names that the program uses, if no message was lost, and if everything on this disk is told. When one of these isn't so (a folder above has another name, the queue of the system ran over, a link leads somewhere else), it looks at everything.
- Where not everything is told, it goes on looking again and again as before: on network disks, FUSE, folders that a virtual machine shares with its host, with fewer watches than folders, and for files with a second name (hard links). `Listener::hears_all` says it.

**The pauses.** 5 ms after a file was closed or replaced, the change counts as complete. When more than one file changes, or a file isn't closed yet, 30 ms must pass without a message, as before: version control writes many files. An empty file still waits up to 250 ms for its text.

**Folders of which only the names count** (`asset.names`, `markdown.files`) came after this was written. The listener follows them as a whole, and when something in one is told, its names are read again. What leads out of such a folder by a link isn't told, and is found by the rare look.

## How it was tested
On Linux, on the state of 29 December: all 28 tests of `mosaic_watch`, those of `watch` and `workspace` in `mosaic_tools` (34, one of them new: names in a folder), and those of the preview about files that are watched.

On macOS (runs 52625784887 and 52628608480): all 27 of `mosaic_watch` pass, also `another_folder_takes_the_name_of_a_place`, which failed on 25 December, and all of `mosaic_tools` but `a_file_is_told_when_it_is_closed`. That one asked for more than macOS gives, see below, and is corrected.

On Windows (run 52625788315): all 26 of `mosaic_watch` and all of `watch` pass. 24 others of `mosaic_tools` failed there. They had never run on Windows, and have nothing to do with this. Corrected here, since this branch runs them:

- `mosaic diff` said of every package that it "isn't in the repository around it", because Git writes the folder in another way than the rest (21 tests).
- A program for a device couldn't be linked for this computer (2).
- A test wrote a file with a name that Windows doesn't allow (1).
- Two builds at the same time that need the same compiled file stopped with "Access is denied" (found by the next run).
- What a linked program doesn't use was looked for all the same, because that linker reports missing names before it leaves out unused code.

With these, all of `mosaic_tools` passes on Windows (run 52639174641).

**A limit of macOS.** It puts what has happened to a file into one message, also what was some time before. So only a new file, or one that wasn't written for a while, is known to be open. A program that writes one again in pieces, with pauses of more than 30 ms, causes a build that comes too early, and another one when the file is complete. Without this branch that is so on macOS for all files.

## Questions
None yet.

## For others
