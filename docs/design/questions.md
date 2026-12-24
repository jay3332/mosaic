# Questions for Jay

Decisions I made to keep moving. Each says what I chose; tell me if you want it otherwise.

1. **License.** The repository is AGPL-3.0. The runtime and standard library end up inside people's apps, so as things stand every app built with Mosaic would have to be AGPL too. I left the license
   alone. My suggestion: keep the compiler AGPL if you like, and put `std/` and the runtime crates (`abi layout text paint image scene tui shell rt`) under MIT or Apache-2.0, or add a linking exception.
2. **32-bit `int`.** Kept from the handoff: same behavior and speed everywhere, checked for overflow. `int64` when needed.
3. **Web output.** HTML and CSS by default, with Mosaic's layout rules defined so that CSS can express them exactly. `.exact` fidelity renders with WebAssembly instead.
4. **Release builds go through C** and the system's C compiler (clang, gcc, MSVC, zig cc), linked with a prebuilt Rust runtime.
