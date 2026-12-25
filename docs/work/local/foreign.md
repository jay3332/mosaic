# C, second round
Status: working
Updated: 2026-12-25 07:54 UTC
Paths: crates/mosaic_c/src/code/externs, spec/src/chapters/18-interop.typ, docs/design/cores.md 13 and 14

## Done
- 118: an `out` number and a list with 64 bits fit both `long *` and `long long *` of a header. The C compiler is asked with `_Generic` about the type of the whole function, so nothing is compiled twice, and a pointer to 32 bits is still refused.
- Bytes in a text from C that aren't UTF-8 become U+FFFD, by the rule of browsers. The decoder gave the same as that of Python for 300,000 made-up inputs.
