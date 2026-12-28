# Products that NVIDIA's compiler for Vulkan loses

Status: working
Updated: 2026-12-25 16:18 UTC
Paths: crates/mosaic_shader, docs/work/findings/nvidia-vulkan-branch.md

This branch has `local/nvidia-arms` in it, which is `ready`. Whoever merges this one gets both.

## Done

**What was wrong.** With `x = b * c + 8`, `((x * x) & 255) + x` was `x` in Chrome's WebGPU and everywhere else where NVIDIA's compiler for Vulkan (driver 580.159.04) gets the shader. The product isn't in
the machine code at all: the compiler thinks that it is 0. No branch is needed for that.

**It can also hang the card.** In `for i in 0..<1000 { sum = sum.wrapping_add((x.wrapping_mul(x) & 255).wrapping_add(i)) }` the compiler takes `(x * x & 255) + i` for `i` and goes on counting from there, so
the loop misses its end. One of my random programs lost its device this way. A loop with a fixed number of rounds has no guard in what we write.

**When it happens.** Both factors are a sum with a constant, and the constants end with n1 and n2 zero bits. Then up to 2 * (n1 + n2) of the lowest bits of the product are taken for 0, whatever the rest of the
sums is: up to 8 bits for `+ 4` twice, all 32 for `+ 256` twice. The compiler also makes such products itself, which is why looking for `x * x` in our text isn't enough:

- `y * c + y * 8` becomes `y * (c + 8)`.
- After `if e == 8`, `(e ^ 8) == 0` or `e > 7 && e < 9`, `e` is the constant 8 in the branch.
- A sum of the same value over all rounds of a loop becomes `(rounds - 1) * v + v`. That only happens to loops without a bound: `naga` and Tint give them one, and so does our `mo_round`.

**The cure.** In a product of whole numbers for WebGPU, each factor that may be a sum gets `^ mo_zero()`, the number that is always 0 and that the compiler can't know. `Body::factors` does it. A factor stays as it is

- if one of the two is a constant, because such a product was never wrong, or
- if it is data as it was read: a parameter of the function that is called from outside, an item of a buffer, a field of one of these, or a product, a shift, `&` or a conversion of such values.

Everything else is hidden: sums, variables that change, counters, and what a function or a condition gives. The other languages keep their text. Native Vulkan kernels get the cure too, because
`mosaic_spirv` makes them from the text for WebGPU. Who calls `translate` for WGSL has to give `mo_zero` besides `mo_keep`. Without it the shader doesn't compile, so nobody can forget it.

What else was tried:

| Written instead | What came out |
| --- | --- |
| `^ mo_zero()` on one of the two factors | Right for `x * x`, but 6 of 24 forms with a common factor or a comparison stay wrong, and 6 of 13 random programs with common factors |
| Only where a constant can reach both factors | The same: the compiler makes constants and sums where the text has none |
| On both factors, always | Right. It costs more where data is multiplied |
| `^ mo_zero()` on the product | Right, but a product and the sum after it are no longer one instruction |

**Tests.** Seven functions in `cases.mos` (`square_and_added`, `square_and_masked`, `square_and_checked`, `square_without_sign`, `products_with_the_same_factor`, `product_after_comparisons`,
`products_of_products`), `products_of_data_stay_as_they_are` in `check.rs`, and the random functions make such products now, also with a common factor.

**For NVIDIA:** the second part of [`nvidia-vulkan-branch.md`](../findings/nvidia-vulkan-branch.md) has the rule, more forms, and the loop.
