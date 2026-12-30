# Shaders of programs ready before the first frame (for nvidia-2, after the painter with Vulkan)

**What a person sees today.** The first frame of an effect (`examples/glass.mos`) takes 2.2 to 3.3 s on this card if the driver hasn't kept the shader, and 19 to 31 ms if it has. The window stands still for that time, because `Programs::get` (`mosaic_gpu/src/programs.rs`) compiles on the thread that paints. The shaders of the interface itself are ready by then: `Preparation` in `mosaic_shell/src/gpu.rs` makes them on another thread while the window paints with pixels.

**Smallest change that solves it.** Programs know all their shaders from the beginning (a table in C, the drawings with `pixel` in the interpreter).
1. `Graphics::shaders(&[&'static PixelShader])` (or a function that gives them), before the first window. `Prepared::new` compiles them after those of the interface, in the order in which they were painted so far, the ones of the first frame first. The window goes on with pixels until those that it shows are ready. The others follow on the same thread.
2. OpenGL: the second context has to share with the first (EGL and WGL can; ANGLE too). Metal: `newLibraryWithSource:completionHandler:` or the same thread. Vulkan: a second `VkDevice` with a `VkPipelineCache` whose bytes go to the painting one, because this driver loses the card if one device makes a pipeline and submits at once (findings/nvidia-vulkan-threads.md).
3. A shader that comes up later and isn't ready: the frame paints that view without it (an effect shows what is behind it as it is; a `draw` with `pixel` is painted by the processor if it is small, else left clear), and asks for another frame when it is ready. `Runner::refused` stays as it is.
4. Browsers: `KHR_parallel_shader_compile` in WebGL 2 (`COMPLETION_STATUS_KHR`), `createRenderPipelineAsync` isn't needed as pages paint with WebGL.

**What decides whether it's worth it:** how long all shaders of a program with ten effects take if the driver has kept them (about 0.2 s of another thread at each start, to be measured), and memory (one more context: measured with `bench start`).
**Tests:** a pretended device whose `pipeline` takes 300 ms: no frame takes longer than before, and the picture is right as soon as it is ready. On the card with an empty cache (`__GL_SHADER_DISK_CACHE_PATH` in a new folder): the longest frame of the first 5 s.
