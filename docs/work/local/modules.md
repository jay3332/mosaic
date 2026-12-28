# The first modules of the library: CSV, paths, hashes, searching in sorted lists

Status: working
Updated: 2026-12-28 08:42 UTC
Paths: std/core/{csv,hash,paths,collections}.mos, crates/mosaic_check/src/library.rs, crates/mosaic_interp/tests/library

Step 4 of [next.md](../next.md), on top of `local/tasks` and with it of `local/bits`. All of it is Mosaic, so every target has it.

## Done

- `std.csv`: `decode`, `encode`, and `records`, which gives a map for each row by the names in the first one. Errors have the line.
- `std.paths`: `name`, `stem`, `ending`, `with_ending`, `folder`, `join`, `clean`, `between`, `is_from_top`, and `inside(folder, path)` for names from others: `none` when the path leads out.
- `std.hash`: `sha256`, `hmac_sha256`, `is_same`, `sha1`, `crc32`.
- `list.partition_point(test)` and `list.binary_search(item)`, known without an import like the other members of lists.
- Messages for `hashlib`, `createHash`, `Papa`, `DictReader`, `basename`, `dirname`, `extname`, `bisect_left`.

The three modules have to be imported, because `decode`, `name`, `join` and `clean` are too common to be known everywhere.

## How it was tested

Here, with the command of `local/argument-warnings`: CSV and paths with their tests, 300 random tables written and read again, 500 random pairs of paths, and 400 random paths against Python's `posixpath`, which found one mistake (the folder of an empty path). Searching against `index_of` and `count_where` in 300 random lists. The values for the hashes in the tests are from Python's `hashlib`, `hmac` and `zlib`. Nothing has run on GitHub yet, and the hashes nowhere.

## Questions

None.

## For others

Not begun: compression, and programs for the command line, which [reach.md](../../design/reach.md) describes.
