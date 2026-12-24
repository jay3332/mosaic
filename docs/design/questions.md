# Questions for Jay

Decisions I made to keep moving. Each says what I chose; tell me if you want it otherwise.

1. **License.** Answered on 24 December 2026: MIT for the whole project.
2. **32-bit `int`.** Kept from the handoff: same behavior and speed everywhere, checked for overflow. `int64` when needed.
3. **Web output.** HTML and CSS by default, with Mosaic's layout rules defined so that CSS can express them exactly. `.exact` fidelity renders with WebAssembly instead.
4. **Release builds go through C** and the system's C compiler (clang, gcc, MSVC, zig cc), linked with a prebuilt Rust runtime. Answered on 24 December 2026: C first. When everything else is done, generators for [Cranelift and LLVM](native.md#later-without-c) follow for the targets where they make sense.
