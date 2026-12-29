# Machine code without a C compiler, brought back

Status: working
Updated: 2026-12-29 22:34 UTC
Paths: `crates/mosaic_low`, `crates/mosaic_cranelift`, `docs/design/machine-code.md`

By the eighth machine, on `local/machine-code`, from `local/joined`. It brings back [`machine.patch`](../unfinished/machine.patch), which was made on 47f2c00dc and stopped on 25 December.

## Done

- The patch is applied and compiles on today's typed IR and runtime. Only `Cargo.lock` collided.
- What changed in the language since then is followed: files as lists of bytes, sums that wrap or stay in range for every type of whole numbers, conditions of types that stop (they count as not true), names and dates in JSON, `Json` itself, defaults of parts of cases, dates and bits of numbers.
- Works in the background, and values that belong to views or specs, are refused as missing.

## Next

Run the tests, count the functions of the examples again, then objects and linking behind a flag.
