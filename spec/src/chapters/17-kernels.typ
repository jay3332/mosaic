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
  impl simd {
    let from = a.to_int()
    let change = b.to_int().wrapping_sub(from).wrapping_mul(t)
    let sum = from.shift_left(8).wrapping_add(change).wrapping_add(.all(128))
    return sum.shift_right(8).to_uint8_clamped()
  }
  verify exhaustive
  keep if self.speedup >= 1.05x
}

/// The picture in the middle between two others.
func half_way(old: List<uint8>, new: List<uint8>) -> List<uint8> =
  fade.over(old, new, 128)
```

`kernel f(…) -> R { … }` declares a function of the module with the name `f`. It is called like any other (#sec("expressions-calls")), and it is pure.
The #term[reference] is its definition: the value of a call is the value that the body of the reference gives, and the call stops if the reference stops.

Everything else in a kernel is about speed. A program has the same #t[observable behavior] if all of it is removed.

The types of the parameters and the result can't contain functions, `View` or handles.

#error-rule("kernel.type")[A parameter or the result of a kernel has a type that contains a function type, `View` or a handle.]

A kernel without `impl` is an ordinary function. `verify` and `keep` then have no meaning:

#error-rule("kernel.nothing_to_verify", severity: "warning")[A kernel has `verify` or `keep`, but no `impl`, not even `impl gpu`.]

=== Many values at once <kernels-over>

`f.over(e_1, …, e_n)` applies the kernel `f` to many sets of values. It has the parameters of `f`, with the same names, order and defaults.

- For a parameter of type $T$, the argument is checked against `List<T>`. If it doesn't fit, it is checked against $T$, and is one value that is used for all. At least one argument must be a list.
- All lists must have the same count $m$. The result is a `List<R>` with $m$ items. Item $i$ is the value of `f` for the items $i$ of the lists and the values that are used for all.
- A list that is used for all is read like any other, at each index and also in loops: with `field` of the type `List<int>`, item $i$ can be made of `field[at - 1]` and `field[at + 1]`. An index that it doesn't have stops the program (#sec("expressions-index")).
- If `f` stops for some $i$, the program stops as it does for the least one.

#error-rule("kernel.over")[A call of `over` has no list among its arguments, or `f.over` is used without being called.]
#stop-rule("kernel.counts")[Two lists in a call of `over` have different counts.]

== Implementations <kernels-implementations>

`impl x` gives another body for the kernel. `x` says where it can run, and whether it works on one set of values or on many:

#table(
  columns: (auto, 1fr, auto),
  table.header[Name][Runs on][Works on],
  [`portable`], [every target], [one set],
  [`simd`], [every target], [lanes],
  [`avx2` `sse4`], [x86-64 processors with AVX2, or with SSE4.1], [lanes],
  [`neon`], [64-bit ARM processors], [lanes],
  [`wasm_simd`], [WebAssembly with 128-bit vectors], [lanes],
)

The body is pure code in Mosaic, with the same rules as the reference. It can't call the kernel itself.
In `portable`, the parameters and the result have the types from the declaration.

#error-rule("kernel.itself")[The `reference` or an `impl` of a kernel calls the kernel, directly or through other functions.]

#error-rule("kernel.target")[The name after `impl` isn't in this table, or `gpu` has a body.]

=== Lanes <kernels-lanes>

A body that works on lanes gets several sets of values at once. A parameter of type $T$ has the type `Lanes<T>` in it, and the result is a `Lanes<R>`. If $T$ or $R$ is a refinement type, its base stands there instead.

A `Lanes<T>` holds one value of $T$ in each #term[lane]. The number of lanes is the same for all values in one run of a body. A program can't find it out, and it can't take a value out of a lane or compare two `Lanes`: `Lanes` is an `intrinsic type`, and its functions are the only way to use it.

#error-rule("kernel.lanes")[A kernel has an `impl` that works on lanes, and the type of a parameter or the result isn't one of `bool`, `uint8`, `int16`, `int` and `float32`, or a refinement type of one.]

Each function works on every lane by itself. $x$ is the value in a lane before the dot, and $y$ the one in the same lane of the argument:

#table(
  columns: (1.1fr, 0.9fr, 1.5fr),
  table.header[Function][For lanes of][Value in the lane],
  [`Lanes<T>.all(v)`], [any], [$v$],
  [`min` `max`], [any], [$y$ if $y < x$, otherwise $x$; #h(0.4em) $y$ if $x < y$, otherwise $x$],
  [`clamp(low, high)`], [any], [`max(low)`, then `min(high)`],
  [`equals` `is_less`], [any], [`x == y` #h(0.4em) `x < y`],
  [`c.select(a, b)`], [`bool`], [that of `a` where `c` has `true`, and that of `b` elsewhere. `a` and `b` are lanes of any one type],
  [`and` `or` `not`], [`bool`], [`x && y` #h(0.4em) `x || y` #h(0.4em) `!x`],
  [`wrapping_add` `_sub`], [`uint8` `int16` `int`], [the number of the type that differs from the exact result by a multiple of $2^n$, for a type with $n$ bits],
  [`wrapping_mul`], [`int16` `int`], [the same],
  [`saturating_add` `_sub`], [`uint8` `int16`], [the exact result, or the nearest end of the type],
  [`average`], [`uint8`], [$floor((x + y + 1) \/ 2)$],
  [`multiply_high`], [`int16`], [$floor(x y \/ 2^16)$],
  [`bit_and` `bit_or` `bit_xor`], [`uint8` `int`], [`x & y` #h(0.4em) `x | y` #h(0.4em) `x ^ y`],
  [`shift_left(n)` `shift_right(n)`], [`int16` `int`], [`x << n` #h(0.4em) `x >> n` with an `int` $n$],
  [`to_int16`], [`uint8`], [the same number],
  [`to_int`], [`uint8` `int16`], [the same number],
  [`to_uint8_clamped`], [`int16` `int`], [$x$, or the nearest end of `uint8`],
  [`to_int16_clamped`], [`int`], [$x$, or the nearest end of `int16`],
  [`to_float32`], [`int`], [the nearest `float32`],
  [`add` `sub` `mul` `div` `sqrt`], [`float32`], [the operation on `float32`],
  [`abs`], [`float32`], [$x$ without its sign; NaN stays],
  [`to_int_clamped`], [`float32`], [the nearest whole number, of two the even one; 0 for NaN; or the nearest end of `int`],
)

Only the argument $n$ of a shift can stop the program, with #code-ref("int.shift").
In 0.1, `avx2`, `sse4`, `neon` and `wasm_simd` have the same functions as `simd` and none of their own.

No function gives an ordinary value for a lane. So whether such a body stops, and how often its loops run, can't depend on the values: it stops for all of them or for none. And an implementation may use any number of lanes, also one, and fill lanes that aren't needed with any values.

=== Matching <kernels-matching>

An implementation $g$ #term("match")[matches] the reference $f$ if for every value $v$ of the types of the parameters one of these holds:

- $f(v)$ and $g(v)$ are #t[identical],
- both stop.

For a body that works on lanes, $g(v)$ is the value in a lane of the result when $v$ is in the same lane of the parameters. If $R$ is a refinement type, that value must be in $R$.
So such a body can match only a reference that never stops.

#judgment($g tilde.eq f$)[The implementation $g$ matches the reference $f$.]

"Identical" is stricter than `==`: `0.0` and `-0.0` don't match, and NaN matches NaN.
Values that a refinement type excludes aren't asked about.

If a call stops, the code, the message and the place are those of the reference. An implementation of the language that runs $g$ can then run $f$ with the same arguments to find them.

=== Graphics cards <kernels-cards>

`impl gpu` has no body. It says that a graphics card may compute the kernel for many sets of values, with code that an implementation of the language makes from the reference.

```mosaic
import std.threads.{in_background}

kernel light(red: uint8, green: uint8, blue: uint8) -> int {
  reference = (int(red) * 77 + int(green) * 151 + int(blue) * 28) >> 8
  impl gpu
}

async func measure(red: List<uint8>, green: List<uint8>, blue: List<uint8>) -> int needs { } =
  await in_background(() => light.over(red, green, blue).max_by(x => x) ?? 0)
```

A card is only asked by `over` in a work of `in_background` (#sec("async-background")). Nothing waits for it but this work.

*What a card can compute.* The reference, and all that it calls, use what `pixel` of a `draw` can use (#sec("drawing-pixel")): numbers, `bool`, `Color`, enums whose cases hold nothing, structs and tuples of these, and lists with a known count. A parameter can also be a `List` of such values, which every item reads. Anything else is the error #code-ref("gpu.unsupported"), which says what it is, and which calls lead to it.

*Results.* Where nothing but whole numbers, `bool`, `Color` and enums take part, the result of a card is #t[identical] to that of the reference. If an item stops there, the reference is run, and the program stops as it does.

Cards don't all round numbers of the types `float` and `float32` in the same way, and compute both with 32 bits. A kernel with such numbers says how far a result may be off:

#error-rule("kernel.within")[A kernel has `impl gpu`, something in it computes with `float`, `float32` or a dimension, and it has no `within`.]

`within n` stands behind what follows `verify`, on the same line, where `n` is a whole number from 1 up. A number $y$ of the result may stand in place of $x$, that of the reference, if there are at most $n - 1$ values of `float32` between $y$ and the value of `float32` that is nearest to $x$. This is the only place where two runs of a program may give different results, so it is asked for.

#choice[Whether a card is used for a call, and which. An implementation may never use one.]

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

#error-rule("kernel.verify")[What follows `verify` is none of these three forms, or `n` isn't a positive constant. Or what follows `within` isn't a whole number from 1 up, or the kernel has no `impl gpu`.]

`impl gpu` alone needs no `verify`, because its code comes from the reference.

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

`mosaic bench` measures, and writes the outcome of each `keep if` to `mosaic.lock` (#sec("declarations-dependencies")). An `impl` that isn't kept is left out of builds.

#choice[Which body runs, how `self.speedup` is measured, with which inputs, and what is assumed where it hasn't been measured. An implementation may also use the reference only, or change its choice between two calls.]

None of this can be observed except as time, because all bodies that may run give identical results, except where a kernel allows something else with `within`. With `verify sampled(n)` this is only as sure as the samples. If an `impl` differs for an input that wasn't tried, a call with this input gives the result of one of the bodies, and the text doesn't say which.
