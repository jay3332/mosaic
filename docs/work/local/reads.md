# Files straight into their list
Status: ready
Updated: 2026-12-29 06:45 UTC
Paths: crates/mosaic_rt/src/{core,ops,abi}.rs, crates/mosaic_rt/src/services/files.rs, the hosts in crates/mosaic_rt/src that end an operation, crates/mosaic_c/runtime (`mos_alloc_aside`)

*Whole* 52447904835 passed in all its parts with this in it, on deb91a294 of `local/joined`.

By the eighth machine, on top of `local/command-line` and `local/works`. **Taken from the list:** what was left of step 4 of [low-level.md 10](../../design/low-level.md#10-order-of-building).

## Done

- **A wrong size.** `files.read_bytes` of a file with more than 4 GB made a list for its size modulo 4 GB and then wrote all of the file into it, over other memory. The same for files that the user drops or chooses. Now a file of more than 2 GB is `FileError.failed`, before anything is read, and one that was dropped is left out with a warning. A list can't have more items than that.
- **No second copy.** A file of 64 kB or more is read by the other thread into the block that the program gets, and a text is checked and counted there, too. Before, the thread of the window copied it when it arrived.
- `mos_alloc_aside` in the core gives such a block to every thread, also without `MOS_THREADS`: blocks of more than 256 bytes don't come from the pools. Test builds that count blocks have none, and copy as before.

A program for the command line that reads 400 MB, x86-64, three runs each:

| | before | now |
| --- | --- | --- |
| `read_bytes` | 0.35 s, 821 MB | 0.19 s, 412 MB |
| `read` | 0.51 s, 821 MB | 0.32 s, 412 MB |

## How it was tested

Unit tests of `mosaic_rt`: sizes around the limit, characters of 1 to 4 bytes, wrong bytes, a file of 5 GB, one that says it is empty. The 21 programs of the core. Type-checked for macOS, Windows and the web.

## For others

`MOS_INTERFACE` is 23 here.
