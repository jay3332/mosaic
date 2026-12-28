# Questions for Jay

**[`for-jay.md`](../work/for-jay.md) is newer and has all of this**, with what to do next and each decision about the language. This list stays because other documents name its numbers.

Decisions I made to keep moving. Each says what I chose; tell me if you want it otherwise.

1. **License.** Answered on 24 December 2026: MIT for the whole project.
2. **32-bit `int`.** Kept from the handoff: same behavior and speed everywhere, checked for overflow. `int64` when needed.
3. **Web output.** HTML and CSS by default, with Mosaic's layout rules defined so that CSS can express them exactly. `.exact` fidelity renders with WebAssembly instead.
4. **Release builds go through C** and the system's C compiler (clang, gcc, MSVC, zig cc), linked with a prebuilt Rust runtime. Answered on 24 December 2026: C first. Generators for [Cranelift and LLVM](native.md#later-without-c) follow for the targets where they make sense. On 25 December: they don't wait for everything else, but are built beside it with less weight.
5. **What eight real programs asked for.** Eight programs of different kinds were written in Mosaic to find what is missing, and [`additions.md`](additions.md) says what gets built because of them. It ends with [nine decisions](additions.md#decisions-to-look-at), each with a recommendation. I follow the recommendations. The ones that you would notice most:
   - The control that has the keyboard gets its keys before handlers around it.
   - The words for dragging views are `carry`, `carried`, `targeted` and `grip`.
   - `int / int` isn't converted to `float` silently: it is an error that says what to write. (Not built yet.)
   - Sound stops while no window of the program is visible, unless a player has `background: true`.
6. **Shaders that don't end.** A pixel stops after 65,536 rounds of its loops. It is magenta while a program is developed, and clear in a finished one.
7. **The website** is served from `https://jay3332.github.io/mosaic/` for now, built from `main` only. A domain of its own can follow at any time.
8. **Programs in several languages.** [`languages.md`](languages.md) is the design. A program is written in one language and stays readable. Translations are files beside it, with the text itself as the key. A property for a text that people read has the type `Words`, which is `string` with this one meaning. `day.text(.long)`, `n.text()` and `price.money("EUR")` write dates and numbers as people do where the program runs.
9. **Programs that compute on a graphics card open it when they start.** That takes about 100 MB of memory. Opened later, it holds up a picture for 0.1 to 0.2 seconds, once. Only programs with `impl gpu` are concerned.
10. **Two mistakes in NVIDIA's compiler for shaders**, found by random programs. Mosaic goes around both. [`nvidia-vulkan-branch.md`](../work/findings/nvidia-vulkan-branch.md) describes one of them so that NVIDIA could correct it. Sending it is for you to decide: it would be in your name.

## Needed from you, but not yet

- **Certificates.** Programs that others install need a signature: an Apple Developer ID for macOS and iOS, and a certificate for Windows. Mosaic signs with whatever the programmer has, so this matters only when Mosaic itself, or a program of yours, is published. Until then test signatures are used.
- **Fifteen minutes at your Mac**, whenever you like: a trackpad with its momentum, VoiceOver, accents by holding a key, a Japanese input method, sleep and wake, pulling out a display, dragging files in, and an iPhone and an iPad. `docs/work/local/real-windows.md` gets a list to go through.
- **Accounts for publishing**: accounts at Open VSX and npm (the publisher in the Visual Studio Marketplace exists), when the packages for editors and the first release of Mosaic go out. The packages can be built today; they wait for the language server.
