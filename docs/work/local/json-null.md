# A cleared optional stays cleared in JSON
Status: working
Updated: 2026-12-25 09:29 UTC
Paths: crates/mosaic_ir/src/json.rs, the writers of JSON in mosaic_ir/src/opt, mosaic_interp, mosaic_js and mosaic_c, chapter 4

## Done
From the answer to `review`: a field that is `none` is written as `null` when it has a default other than `none`. There are four writers, as the optimizer has one too, and all ask `JsonForms::leaves_out_none`. The IR remembers whether a field has such a default, because `mono` drops the defaults of programs that only write. A `Json?` stays as it was, because `null` is a value there.

The test for all of them is "what was cleared stays so" in `mosaic_interp/tests/library/json.mos`.
