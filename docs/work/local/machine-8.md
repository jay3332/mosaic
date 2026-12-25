# An eighth machine, with a card of NVIDIA
Status: ready
Updated: 2026-12-25 06:04 UTC
Paths: docs/work/local/machine-8.md

## Done

A workstation that others use as well, for 15 to 24 hours. It keeps to `docs/work/graphics-card.md`: at most 12 of 32 threads, a third of the card and 12 GB of memory.

| | |
| --- | --- |
| System | Ubuntu 22.04.5, Linux 6.8, x86-64 |
| Processor | Intel Xeon w5-2465X, 32 threads, with AVX-512 (also FP16, BF16, VNNI) and AMX |
| Memory | 125 GB, of which about 19 were available at the start |
| Card | NVIDIA RTX PRO 6000 Blackwell Max-Q, 96 GB, of which about 16 were free at the start |
| Driver | 580.159.04 |
| Displays, phones | None that may be used |

| Without a screen | Finds the card |
| --- | --- |
| EGL (`EGL_EXT_platform_device`) | Yes: OpenGL ES 3.2 on the card. Mesa 23.2.1's llvmpipe is there as well |
| Vulkan | Yes: 1.4.312. Mesa's lavapipe, 1.3.255, is there as well |
| CUDA | Yes |
| `/dev/dri` | Not permitted, so GBM and Mesa's hardware drivers can't be used |

| Tool | Version |
| --- | --- |
| Rust | stable 1.101.0 |
| C, C++ | gcc 12.3, CMake. No clang |
| CUDA | nvcc 12.8.93 |
| Node, Python | 20.20.2, 3 |
| Browsers | Firefox 162. Chromium, Firefox and WebKit of Playwright, older; not tried yet |
| Missing | `glslang`, `dxc`, SPIR-V's tools, Vulkan's validation layers, `Xvfb` |

## How it was tested

`ci/share.py` sees programs on this card. A CUDA program with pieces of work of at most 37 ms, which would keep the card busy all the time, ran for 35 s under it: the meter said 99 % while it ran, paused it for 26 s, and let it use 22.8 % on average and 26.6 % at most in 30 s. The processor was limited to 12 threads. Programs with OpenGL and Vulkan are still to be checked in the same way.

EGL and Vulkan were asked for their devices by two small programs, and a context for OpenGL ES 3 was made on the card.

## Questions

None.

## For others

- Numbers about speed from here are measured under these limits, while others use the machine.
- The machine goes away. What is pushed is all that remains.
