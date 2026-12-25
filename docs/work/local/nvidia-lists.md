# Copies of lists with some versions of Mesa
Status: working
Updated: 2026-12-25 15:13 UTC
Paths: `crates/mosaic_shader`, `crates/mosaic_gpu/src/gl/mod.rs`, `crates/mosaic_compute/src/opengl.rs`, `crates/mosaic_compute/tests/common/orders.rs`

**This branch comes after `nvidia-rounds` and contains it.**

[`nvidia-negations`](nvidia-negations.md) found that `for j in xs` sees items that the loop has changed since, with Mesa 23.2.1. That is one case of many, and not only that version.

## What is wrong
After `b = a` with lists, the compiler of Mesa reads `a` in place of `b`, also when `a` has changed since. It is its pass `nir_opt_copy_prop_vars`, from 23.1.0 to 26.1.4. Mesa 26.1.5
and 26.2.0 have "nir/opt_copy_prop_vars: kill stale entries when source deref is written". So Ubuntu 24.04 has it today (25.2.8), and so do most systems with Linux. All OpenGL
drivers of Mesa share this pass, also those for cards of AMD and Intel. It takes a copy that is made item by item for one of the whole list, too.

22 functions that change a list while they read a copy, as `mosaic` translated them before, for 256 pairs of numbers, against Python:

| Driver | Functions that are wrong | With this branch |
| --- | --- | --- |
| Mesa 23.2.1 (Ubuntu 22.04), 24.0.5, 25.2.8 (Ubuntu 24.04), software | 12 of 22, for 32 to 255 of 256 pairs, each version the same | 0 |
| Mesa 26.2.4, software | 0 | 0 |
| NVIDIA 580.159.04 | 0 | 0 |

Wrong are `for x in xs` that changes `xs`, `let old = xs` in a loop, matrices, neighbours, `let copy = xs` between two changes, also through a function, a struct or a tuple, and a list
that is copied in a loop. Right is what only moves single items, structs or rows.

## What was done
- **In GLSL only, and only in a shader in which a list changes**, lists have `mo_more` items more, and each copy of a stored list is `mo_apart(a)`. For everybody, `mo_more` is 0 and
  `mo_apart(a)` is `a`, so the compiler gets the same program as before. `aparts` in `shape.rs` writes this.
- **`mosaic_gpu` and `mosaic_compute` put `#define mo_more 1` before the text if `GL_VERSION` names Mesa 23.1.0 to 26.1.4.** Then each copy of a list gets something else in the one
  item more, which nothing reads. So no compiler can take the copy for the list, and a loop that copies items never reaches the last one.
- The texts for WGSL, Metal, HLSL and CUDA are the same as before.
- Native programs only. A browser hides the version of its driver, so a page can't know it. WebGPU doesn't come through this pass with OpenGL. Whether it is worth it to always define
  `mo_more` in pages on Linux is a question for `mosaic_js`: not measured.

## Ways that were tried
[`nvidia-lists/copies.py`](nvidia-lists/copies.py): 39 patterns, 256 pairs each. With the three wrong versions, the numbers of patterns that are wrong are the same.

| Way to copy | Wrong patterns with Mesa 23.2.1, 24.0.5, 25.2.8 |
| --- | --- |
| `t = x` | 21 |
| The same once more in a branch, or a known item once more | as many |
| One item more in each list | 18 |
| `t = (odd ? x : x)`, by something that no compiler can know | 5: a copy that goes through one more variable becomes a plain copy again |
| **One item more, with something else in each copy** | **0** |

## A mistake of NVIDIA's compiler
Driver 580.159.04 with OpenGL forgets a change ([`nvidia-lists/forgotten.py`](nvidia-lists/forgotten.py)): in `xs[p] = 1; t = xs; xs[q] = 2; y = t[r]`, the second change is lost if the compiler
knows how large `q` and `r` can be (`a & 3`, `min`, `% 4u`), for lists of 4 to 16 items. What Mosaic writes is right, because `mo_index` is a branch. A comment there says that it has
to stay one.

## Not done yet
- The tests with each driver, and what it costs.
