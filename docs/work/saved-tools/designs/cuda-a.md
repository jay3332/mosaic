# Kernels through CUDA: design A

*Measured* on an RTX PRO 6000 Blackwell (driver 580.159.04) and 12 threads of a Xeon w5-2465X. Programs and working prototypes: `~/mosaic-work/scratch/cuda-design/a` (`ws/crates/mosaic_shader/src/ptx.rs`, `library64.txt`, `ws/crates/mosaic_compute/src/cuda.rs`). *Manual*: read, not tried.

**In short.** Somebody builds a photo editor on a Mac and ships it to people of whom one in three has a card of NVIDIA. The program carries PTX, the text that NVIDIA's driver compiles, and Mosaic writes it itself: nobody installs anything, and nothing of NVIDIA is shipped. For two of three people CUDA is a library that isn't found (0.2 ms). For the third it isn't faster in itself, since OpenGL needs the same time. It is *exact*: kernels with floating-point numbers stay on the processor today, and through CUDA they have the interpreter's bits. So CUDA starts when such kernels have cost more than its start, and then does everything.

| *Measured*, ms | 12 threads | OpenGL | CUDA | Wrong through OpenGL |
| --- | --- | --- | --- | --- |
| `checked`: 8M items, whole numbers | 138 | 0.23 | 0.13 | none |
| `pull`: 16,384 particles, all pairs, `float32` | 167 | 3.7 | 4.0, by hand 1.6 | 35 % |
| `rounds`: 1024², up to 500 rounds, `float` | 73 | 0.10 | 1.8 | 0.2 %, by up to 400 rounds |
| `wave`: 4M sines, powers, logarithms, `float` | 198 | 0.04 | 3.4 | 70 % |

Of a million random bit patterns each for `+ * / sqrt`, CUDA gets none wrong, with 32 and 64 bits; OpenGL 0.07, 4.6, 27 and 8.7 %.

## 1 The place in `mosaic_compute`

```rust
pub struct Compute { card: Option<Box<dyn Card>>, candidate: Option<Candidate>, /* … */ }
/// CUDA, while it isn't there. In nanoseconds: what the processor did because the card isn't exact, and what the start takes.
struct Candidate { missed: f64, start: f64, coming: Option<Receiver<Result<Cuda, String>>> }
trait Card {                                                                    // only what changes
    fn exact(&self) -> bool;                                                    // the interpreter's bits; a `float` has two words in lists
    fn program(&mut self, shader: &Shader) -> Result<Option<Program>, Trouble>; // `None` while a helper thread compiles it
    fn write(&mut self, buffer: Buffer, from: usize, words: &[u32]);            // long lists come in pieces of 8 MB
    fn canvas(&mut self, canvas: &Canvas) -> Result<Buffer, Trouble>;           // memory of the painter, for a picture
}
pub enum Canvas { OpenGl(u32), Vulkan { memory: OsHandle, bytes: u64, order: OsHandle } }
```

- **One card at a time**, and one change from OpenGL or Vulkan to CUDA. Rejected: both at once, which moves lists between them and makes nothing faster.
- **Start:** a helper thread opens `libcuda.so.1`, or `nvcuda.dll` from the system's folder, finds about 40 functions, calls `cuInit` (9 ms) and makes the context (120–155 ms). If anything is missing or refused, there is no card.
- **The primary context**, pushed and popped around each entry (0.13 µs), since other libraries may use it. Rejected: our own, for another 107 ms and 574 MB of the card.
- **One stream**, whose order says when memory is free again. Rejected: one per kernel, since each fills the card. **Memory** is a pool over `cuMemAlloc`. `cuMemFree` waits for running kernels (4.7 ms beside one of 5), so memory goes back only when nothing runs. 8 MB are pinned for what comes back. Rejected: managed memory, which "can migrate … at any time" (`cuda.h`). Lists stay on the card until nobody has them, as today.
- **Pictures** (1920×1080): the kernel writes into a buffer of OpenGL, which fills the texture from it: 0.01 ms of the calling thread, 0.19 until it's done. With memory and a timeline semaphore of Vulkan 0.01 and 0.39. Over the computer's memory, which always works, 1.7 and 2.1.

## 2 Who makes machine code, and when

| *Measured* with nine kernels | Time for one | Size of one | Speed | Needs |
| --- | --- | --- | --- | --- |
| **Mosaic writes PTX 6.0 for `sm_50`** | – | 2–43 KB, packed 1–7 | as nvcc, `blur` 1.4 times as long | nothing |
| nvcc 12.8 to PTX | 214–364 ms | 2–75 KB | 1 | the toolkit: not on Macs; 13 has no cards before Turing |
| clang 21 to PTX | 27–53 ms | 2–62 KB | 0.7–1 | 88 MB for each developer |
| nvcc, machine code for 7 generations | 1.6–3.9 s | 29–247 KB | 1 | as nvcc; later cards can't run it |
| NVRTC in the program | – | 104 MB | 1 | NVIDIA's library: not allowed |

The driver compiles a text on the helper when its kernel is first wanted: 6–90 ms, later 0.04–0.23 from its own cache, so we keep none. It gets it through `cuLinkAddData`; with `cuModuleLoadDataEx`, launches of other threads waited up to 98 ms. Cards from Maxwell (2014) and drivers from 384 (2017) take it (*manual*); nvcc 12.8 writes a version that needs driver 570. The C++ text of the branch (`Kernel.cuda`) stays for tests: nvcc checks our writer.

## 3 The same bits

- **Numbers:** always `.rn`, which the driver never fuses (*manual*); never `.ftz`, `.approx`, `.full`; `fma.rn` only where the library asks for it. Overflow, `/ 0` and shifts are checked by the dialect's text, as for all cards.
- **Stops, also for an index outside:** `atom.global.min.u32` keeps the least position. The processor runs the reference for that item, which knows message and place.
- **Functions:** for `float` the interpreter's own in 64 bits (`library64.txt`), for `float32` the pairs that others build in `cuda.txt`. NVIDIA's change 7 % of the words of `wave`.
- *Measured* with the tests of `mosaic_shader` without tolerance (50,075 runs, 279 stops): the prototype has one width for all numbers. With 64 bits only functions of `float32` differ, with 32 only those of `float`. Step 1 below joins the two.

Rejected: `float` with 32 bits and `within`, since no number of units describes 400 rounds. Kernels that have `within` get both, and the faster one runs. 64 bits take 69 times as long as 32, as [on GeForce cards](https://www.storagereview.com/review/nvidia-geforce-rtx-5090-review-pushing-boundaries-with-ai-acceleraTion). By that table an RTX 5070 has about a third of this card's speed: 10 ms for `wave` (estimated).

## 4 Files, `requires cuda`, and the choice

```cpp
struct Pixel { float r, g, b, a; };                          // mosaic.h, which Mosaic writes beside the file
namespace mo { struct Kernel : Items<Pixel> { Each<Pixel> pixel; Same<float> exposure; }; }
extern "C" __global__ void tone_map(mo::Kernel k);

extern "C" __global__ __launch_bounds__(64) void tone_map(mo::Kernel k) {      // tone_map.cu
  unsigned i = k.item();
  if (!k.has(i)) return;                                     // blocks are whole, lists needn't be
  Pixel p = k.pixel[i]; float e = k.exposure[i], r = p.r * e, g = p.g * e, b = p.b * e;
  k.out[i] = {r / (r + 1.0f), g / (g + 1.0f), b / (b + 1.0f), p.a};
}
```

- `float32` is `float`, `float` is `double`, structs keep their fields. `Each` and `Same` are read alike, so one file serves every call of `over`. A list for all is a `mo::List<T>` with `count`, `has(j)`, `[j]`; `k.stop(i)` stops an item. Wrong names or parameters are errors of the compiler (*tried*).
- Files are there for shared memory: `pull` in tiles takes 1.6 ms instead of 3.8, with the same bits. Rejected: a function for one item, which can't do that. nvcc, or else clang, compiles it in `mosaic build` with `CUDA_OPTIONS`. The PTX is saved beside it, with hashes of file and options in `mosaic.lock`, so the Mac needs neither. Clang also needs `-mllvm -nvvm-reflect-add=` with `__CUDA_PREC_SQRT=1` and `__CUDA_PREC_DIV=1`; without them 14 % of `pull` was wrong.
- **Grammar:** `Impl = "impl" <same-line> name (<same-line> string | Body)?`, and `Requires = "requires" <same-line> name` in `App`. **IR:** `Kernel.files` with target, path, PTX. **Checker:** `gpu`, `cuda` in `TARGETS`; `kernel.file` (no such file, `cuda` with a body, another name with a file); `kernel.verify` for `solver` with a file, because it is "tested on" a card and driver, never "proved"; `app.requires` (not `cuda`, or no target `windows` or `linux`). **Specification:** "`impl cuda "file.cu"` names a file in C++ for CUDA beside the module. An implementation may leave it out. What it does beyond giving its results is undefined, as with a foreign function."
- **`requires cuda`:** the program counts cards at its start (10 ms). Without one it says so in words, in its window or on the command line, and ends.

**The choice, without a late frame:** (1) `keep if` decides in `mosaic bench` which versions the program has. On the user's computer the clock decides, and `costs.rs` remembers. Rejected: the developer's times. (2) Nothing waits: until library and kernel are ready, the processor goes on. A list can change its place in the middle, because the bits are the same; with `within`, one version does a whole list. (3) A new version first computes the items that the processor began with (`GLANCE`, 0.3 ms). If one bit differs, or more than `within` allows, it stays off on this computer and is reported. (4) CUDA starts when `missed > start`, which costs at most twice as much as knowing it before; never for whole numbers or kernels with `within` while OpenGL runs. It takes 100 MB of memory and 579 MB of the card.

## 5 Many kernels, a busy card, no memory, losses, two cards

- **Many kernels:** today each job has two pieces of 6 ms on the card (`job.rs:20`). `Compute` counts them for all jobs, two at most, the least work left first. *Measured:* the card shares its time in turns of 2 ms, so beside kernels of 6 or of 1.5 ms a small piece of OpenGL's work takes 2.0 ms instead of 0.1. Shorter pieces don't help. While CUDA starts, one call of OpenGL waits up to 11 ms.
- **Others use the card** (*not tried*): pieces take longer, so they become smaller, and by the clock the processor may win. **No memory:** `cuMemAlloc` says so within 1 ms, and all goes on (*measured* with 400 GB). The pool goes back, one more try, then the job is `Refused`. We take at most half of what is free.
- **Lost:** after errors 700, 702, 714 and 719 "any further CUDA work will return the same error" until the process ends (`cuda.h`). So no second try: OpenGL or the processor computes the lists again, and a file that ran then stays off. *Not tried*, since others use this card.
- **Two cards:** the one that paints (`cuGLGetDevices_v2`, or the UUID of Vulkan's device; both *tried* with one card), else the first. Rejected: a list on both.

## 6 Order and risks

(1) `float` with 64 bits beside `float32` in `mosaic_shader`, about 700 lines, tested on the processor with the C++ text. (2) `ptx.rs`, 1,057 lines, against the interpreter and nvcc. (3) `cuda.rs` and the helper, about 600, for programs without a window; the example with times. (4) The change from OpenGL and the choice, about 350. (5) Pictures, about 200. (6) Files, `requires cuda`, specification, about 700; needs `mosaic bench`, which doesn't exist yet.

**Risks:** a mistake in our writer or a driver's compiler on a card that nobody here has, hence the comparison in the choice. Small programs gain nothing, hence the rule for the start. A file that writes elsewhere changes lists silently; only tests stand against it. Drivers will drop old PTX some day; this one takes 4.0.

**Not tried:** Windows, other cards, laptops with two, lists with two words for a `float`, `tests/{lists,whole,painting}.rs` through CUDA.

**For others:** (a) `exact` is decided from the GLSL text for all languages (`kernel.rs:181`). (b) OpenGL can do better, which helps the other two of three people: with `precise` numbers, and `/` and `sqrt` corrected by an `fma`, `tone_map`, `blur` and `pull` have the interpreter's bits and take 0 to 7 % longer (`alt/vary.py`). Numbers under 1.2e-38 still become 0 (`alt/random.py`), so it needs `within` or a check of the range. (c) `write` copies whole lists on the calling thread, 6 ms for 64 MB. (d) `mo_quotient` and `mo_left` are for Metal's compiler; with plain `/` and `%`, `checked` takes a fifth less through OpenGL.
