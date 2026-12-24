#import "../lib/spec.typ": *

= Kernels <kernels>

A kernel is a function with a simple definition, and perhaps faster ones that must give the same results.
This chapter says what "the same" means, how it is established, and which of the definitions runs.

== Reference <kernels-reference>

```mosaic
/// How far a fade is, from 0 to 256.
type Weight = int where self >= 0 && self <= 256

/// One channel on the way from `a` to `b`.
kernel fade(a: uint8, b: uint8, t: Weight) -> uint8 {
  reference {
    let sum = int(a) * (256 - t) + int(b) * t
    return uint8.clamped((sum + 128) >> 8)
  }
  impl portable = uint8.clamped((int(a) * 256 + (int(b) - int(a)) * t + 128) >> 8)
  verify exhaustive
  keep if self.speedup >= 1.05x
}
```

`kernel f(…) -> R { … }` declares a function of the module with the name `f`. It is called like any other (#sec("expressions-calls")), and it is pure.
The #term[reference] is its definition: the value of a call is the value that the body of the reference gives, and the call stops if the reference stops.

Everything else in a kernel is about speed. A program has the same #t[observable behavior] if all of it is removed.

The types of the parameters and the result can't contain functions, `View` or handles.

#error-rule("kernel.type")[A parameter or the result of a kernel has a type that contains a function type, `View` or a handle.]

A kernel without `impl` is an ordinary function. `verify` and `keep` then have no meaning:

#error-rule("kernel.nothing_to_verify", severity: "warning")[A kernel has `verify` or `keep`, but no `impl`.]

== Implementations <kernels-implementations>

`impl x` gives another body for the same parameters and the same result type. `x` says where it can run:

#table(
  columns: (auto, 1fr),
  table.header[Name][Runs on],
  [`portable`], [every target],
  [`avx2` `sse4`], [x86-64 processors with AVX2, or with SSE4.1],
  [`neon`], [64-bit ARM processors],
  [`wasm_simd`], [WebAssembly with 128-bit vectors],
)

The body is pure code in Mosaic, with the same rules as the reference. It can't call the kernel itself.

#error-rule("kernel.target")[The name after `impl` isn't in this table.]

#open[The design writes `impl avx2 { … }`, but names no vector types or operations. There are none in 0.1: such a body is ordinary code, which a compiler may turn into the instructions of the processor. The extensions in `gpu.md` (`impl gpu`, `within`, `f.over(…)`) aren't part of 0.1 either. The kernel `blend` in the design uses `+`, `*` and `/` on a `Pixel`, which can't be declared; it must work on single channels or on fields.]

*Matching.* An implementation $g$ #term("match")[matches] the reference $f$ if for every value $v$ of the types of the parameters one of these holds:

- $f(v)$ and $g(v)$ are #t[identical],
- both stop.

#judgment($g tilde.eq f$)[The implementation $g$ matches the reference $f$.]

"Identical" is stricter than `==`: `0.0` and `-0.0` don't match, and NaN matches NaN.
Values that a refinement type excludes aren't asked about.

If a call stops, the code, the message and the place are those of the reference. An implementation of the language that runs $g$ can then run $f$ with the same arguments to find them.

#open[The design doesn't say what happens where the reference stops, for example by an overflow in an extreme value that `g` avoids. `g` must stop as well here. Otherwise it would depend on the processor whether a program stops. A refinement type, as in the example above, leaves out inputs that nobody needs. In the example `kernels.mos`, `t` is a plain `int`; there the two bodies overflow for different `t`, so they don't match, and there are $2^48$ inputs to try.]

== Verification <kernels-verification>

`verify` says how it is established that every `impl` matches.

#error-rule("kernel.unverified")[A kernel has an `impl` and no `verify`.]

#table(
  columns: (auto, 1fr, auto),
  table.header[Written][What is done][Reported as],
  [`verify exhaustive`], [all inputs are looked at], [proved],
  [`verify solver`], [a solver shows that no input exists for which $g$ doesn't match $f$], [proved],
  [`verify sampled(n)`], [$n$ inputs are tried; `n` is a constant from 1 up], [tested],
)

#error-rule("kernel.verify")[What follows `verify` is none of these three forms, or `n` isn't a positive constant.]

If an input is found for which an implementation doesn't match, the program isn't valid:

#error-rule("kernel.refuted")[An `impl` doesn't match the reference. The message names the input and both results.]

*`exhaustive`* needs types with finitely many values. The number of inputs is the product of the numbers for the parameters:

#table(
  columns: (1fr, auto),
  table.header[Type][Values],
  [`bool`], [2],
  [integers with $n$ bits], [$2^n$],
  [`char`], [1 112 064],
  [`Color`], [$2^32$],
  [`float32`], [$2^32 - 2^24 + 3$, with one NaN],
  [`float`, dimensions], [more than can be tried],
  [`T?`], [one more than `T`],
  [tuples, structs], [the product of the parts],
  [enums], [the sum over the cases of the product of their parts],
  [refinement types], [the values for which the condition holds],
  [`string`, lists, sets, maps, and types that contain them], [infinitely many],
)

#limit("Inputs of a kernel with `verify exhaustive`", "at least 2³²")[An implementation accepts `verify exhaustive` for every kernel with at most $2^32$ inputs.]
#error-rule("kernel.too_many_inputs")[A kernel with `verify exhaustive` has a parameter with infinitely many values, or more inputs than the implementation can cover.]

#choice[How all inputs are covered. An implementation may find out that parts of the input don't influence each other, and look at them one by one. So it may accept kernels with more than $2^32$ inputs.]

*`solver`* has three answers. _Proved_ is given only with a proof for all inputs. _Refuted_ is given only with an input for which running both bodies gives different results. Everything else is _unknown_:

#error-rule("kernel.unknown")[The solver neither proves that an `impl` matches nor finds an input for which it doesn't.]

#choice[For which kernels the solver finds an answer. It must find one for bodies without loops and calls that use only `+`, `-`, `*` by constants, comparisons, `if`, and operations on bits and shifts by constants, on integers with 32 bits in all.]

*`sampled(n)`* tries every combination of the least, the greatest, zero and one of each integer type, as far as there are at most $n$, and then others. The inputs are the same each time for the same kernel and the same version of the implementation.
"Tested" must not be called "proved" anywhere.

#choice[Which other inputs `sampled` tries.]

#example[This implementation forgets to round, which is the error #code-ref("kernel.refuted"): for `a` = 0, `b` = 1, `t` = 128 the reference gives 1, and it gives 0.
```mosaic-part
  impl portable = uint8.clamped(int(a) + (((int(b) - int(a)) * t) >> 8))
```]

*When.* A program is checked in full only if its kernels are. While developing, an implementation may leave this out, if it says so and runs only references.

== Selection <kernels-selection>

`keep if e` decides whether an implementation is worth having. `e` has the type `bool`, and is made of constants and `self.speedup`, the time that the reference takes divided by the time that the implementation takes, as a `Ratio`. It is measured for each `impl` on a machine where it can run. Where `e` is `false`, that `impl` isn't used.

#error-rule("kernel.keep")[The condition of `keep if` uses something other than constants, pure functions and `self.speedup`, or isn't a `bool`.]

When a program starts, it chooses for each kernel one body: the reference, or an `impl` that the processor can run, that has been verified, and that `keep` hasn't ruled out.

#choice[Which body runs, how and when `self.speedup` is measured, with which inputs, and what is assumed where it hasn't been measured. An implementation may also use the reference only, or change its choice between two calls.]

None of this can be observed except as time, because all bodies that may run give identical results. With `verify sampled(n)` this is only as sure as the samples. If an `impl` differs for an input that wasn't tried, a call with this input gives the result of one of the bodies, and the text doesn't say which.
