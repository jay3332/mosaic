# The first modules of the library: CSV, paths, hashes, compression, searching in sorted lists

Status: ready
Updated: 2026-12-29 05:31 UTC
Paths: std/core/{compression,csv,hash,paths,collections}.mos, crates/mosaic_check/src/library.rs, crates/mosaic_interp/tests/library

Step 4 of [next.md](../next.md), on top of `local/tasks` and with it of `local/bits`. All of it is Mosaic, so every target has it.

## Done

- `std.csv`: `decode`, `encode`, and `records`, which gives a map for each row by the names in the first one. Errors have the line.
- `std.paths`: `name`, `stem`, `ending`, `with_ending`, `folder`, `join`, `clean`, `between`, `is_from_top`, and `inside(folder, path)` for names from others: `none` when the path leads out.
- `std.hash`: `sha256`, `hmac_sha256`, `is_same`, `sha1`, `crc32`.
- `std.compression`: `pack` and `unpack` for gzip, zlib and deflate, with a limit against few bytes that stand for very many. The packed size is that of `zlib -6` to within 1%.
- `list.partition_point(test)` and `list.binary_search(item)`, known without an import like the other members of lists.
- Messages for `hashlib`, `createHash`, `Papa`, `DictReader`, `basename`, `dirname`, `extname`, `bisect_left`.

The four modules have to be imported, because `decode`, `name`, `join` and `clean` are too common to be known everywhere.

## How it was tested

*Whole* 52447904835 passed in all its parts on deb91a294 of `local/joined`, with all of this in it.

Here, with the command of `local/argument-warnings`: CSV and paths with their tests, 300 random tables written and read again, 500 random pairs of paths, and 1616 random pairs of paths against Python's `posixpath`. An earlier round found one mistake, the folder of an empty path. Two differences are left, both meant: `join` goes on from the first path also when the second begins with `/`, and `name` is empty for `../..`. Searching against `index_of` and `count_where` in 300 random lists. The values for the hashes in the tests are from Python's `hashlib`, `hmac` and `zlib`. The tests of all four modules pass here with the command of Tool 52262967490. 71 streams that Python packed, with stored, fixed and own codes, were unpacked right, and Python read all 30 of ours. 450 damaged streams and 600 random ones stopped nothing and gave no wrong result. This found one mistake: gzip without its last zeros was accepted. No test has run on GitHub yet.

## Questions

None.

## For others

Not begun: programs for the command line, which [reach.md](../../design/reach.md) describes.
