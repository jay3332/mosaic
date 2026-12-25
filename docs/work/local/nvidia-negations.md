# Comparisons with NaN, on cards of NVIDIA and in Mesa
Status: working
Updated: 2026-12-25 11:50 UTC
Paths: `crates/mosaic_shader`

`!(a < b)` is true if one of both is NaN, and `a >= b` isn't. Two compilers for OpenGL make the second of the first. This looks for a way to write comparisons that is right
with both.

## Done
Nothing in the code yet. The first part is to know which forms are right.

## How it was tested
`docs/work/local/negations/negations.c`, wrong of 384 results for each form:

| Form, `X` is `a < b` | NVIDIA 580.159.04 | Mesa 23.2.1 | Mesa 26.2.4 |
| --- | --- | --- | --- |
| `!X` | 60 | 0 | 60 |
| `((uint(X) ^ 1u) != 0u)`, also in a function, and with a number that the compiler doesn't know | 0 | 0 | 0 |
| `X == false`, `X ? 0 : 1` in all its forms, `if`, an early `return`, a loop, `X ^^ true` | 0 | 0 | 60 |
| `precise bool t = !X` | 60 | 0 | 0 |

A second program has 26 ways to use a comparison (negated, in `if`, `else if`, `&&`, `||`, a loop's end, stored, passed on, `mix`, as a number), six operators, and 256 pairs of
numbers with two different NaN, for each way to write the comparison itself:

| How the comparison is written | NVIDIA 580.159.04 | Mesa 23.2.1 | Mesa 26.2.4 |
| --- | --- | --- | --- |
| `a < b` | wrong in 7 uses | right | wrong in 14 uses |
| `precise bool r = a < b; return r;` in a function | wrong, as without `precise` | right | right |
| The same, and `return uint(r) != 0u;` | right | not tried | right |
| `return uint(a < b) != 0u;` | right | right | wrong |
| The bits say that neither is NaN, `&& a < b` | right | right | right |
| `!isnan(a) && !isnan(b) && a < b` | right | right | right |

These are the same in OpenGL ES 3.1 and 3.2, in OpenGL 4.3 and 4.6, and in fragment shaders of 3.3.

## Questions
None yet.

## For others
Nothing yet.
