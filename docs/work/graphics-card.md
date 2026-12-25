# The machine with the NVIDIA card

For an agent on a Linux computer with a large NVIDIA card, which Jay has for 15 to 24 hours. Read [`README.md`](README.md) first: branches, reports and commits work as they do for everybody. This file has what is different here, and the tasks.

## Rules for this computer

Others work on it. These rules come before every task, and no measurement is worth breaking one.

| | At most | How |
| --- | --- | --- |
| Processor | 40 % of the whole computer: 12 of 32 threads | [`ci/share.py`](../../ci/share.py) before **every** build, test, browser and compiler |
| Graphics card | 33 % of its time, on average over 30 seconds | `ci/share.py` stops the program until it is below that again. So keep each piece of work on the card under 50 ms |
| Memory | 12 GB for all your programs together | `ci/share.py` ends the largest one above that. **Little was free when Jay looked, about 22 of 128 GB**: look at `free -g` before each large build, and wait while less than 16 GB are available |
| Memory of the card | 8 GB, and never more than half of what is free | Look at `nvidia-smi` first |

```sh
python3 ci/share.py --report ~/mosaic-work/use.jsonl -- cargo test -p mosaic_gpu
```

1. **Try the meter first**: run something that keeps the card busy for 20 seconds under `ci/share.py`. It must say more than 0 % and pause. If it says 0 %, it doesn't see your programs (in a container, for example): then nothing runs on the card for longer than a few seconds until you have corrected it.
2. Several commands at once share the same 12 threads and the same limits. No more than two builds at a time.
3. **No administrator's rights**: no `sudo`, no packages of the system, no other driver, no settings of the card (clocks, power, persistence, MPS), no restart of anything.
4. Never stop, slow down or look into programs of others. If the computer is out of memory or somebody needs the card, you wait, not they.
5. No windows on the screen, and no use of an X server that is running. Paint into textures, and use `Xvfb` if it is there.
6. **Everything of yours is in one folder**, `~/mosaic-work`: the clone, `CARGO_HOME`, `RUSTUP_HOME`, the target folder, compilers, downloads. Look at the free space and at quotas first, and keep it under 60 GB.
7. The repository is public. **Nothing about the computer, its owner or the people on it goes into a commit**: no name of the host or a user, no paths of the home folder, no lists of processes, no other programs that run there. The models of the processor and the card, the driver and the versions of compilers are fine.
8. At the end, or when Jay says so: everything is pushed, all your programs are stopped, access to GitHub is removed. Then ask Jay before you delete `~/mosaic-work`.

## Rules for the time

- The computer can be gone at any moment, and after 15 hours that becomes likely. So the five tasks below are planned for 15 hours, and [what comes after](#after-15-hours) for the rest. **Push every 15 minutes**, also what isn't finished. Each branch has a report from its first commit on, so that somebody else can go on.
- Unlike on the seven other machines, **tokens don't have to be saved here**. So use them where they make the result better: several agents at once, two independent designs before a large part is written, somebody who attacks each finished part and hasn't written it, reading all of a crate instead of searching in it. Thinking and writing need hardly any of the computer.
- Four or five agents at once is a good number: each has a branch and a worktree of its own. Building is what is scarce: `cargo check -p <crate>` while you write, tests for the crate that you changed, nothing for the whole workspace, because GitHub does that.
- Every number that you publish was measured under these limits, so say so beside it. Compare only what ran on the same day in turns, and give the time that the card itself measured (`GL_TIME_ELAPSED`, timestamps of Vulkan, events of CUDA), because the clock on the wall also has the pauses.

## Before the first task

The report `docs/work/local/machine-8.md` on the branch `local/machine-8`: the card, its driver and memory, the processor with its instruction sets, what `ci/share.py` said, whether EGL and Vulkan find the card without a screen, and which of `nvcc`, `clang`, `glslang`, `dxc`, Vulkan's validation layers and a browser are there. What is missing can usually be had without administrator's rights: packages of `pypi.org` and conda have CUDA's compiler, LunarG has an archive with the layers.

## The tasks

In this order. The first is for everybody at once, then the others go on side by side. `live` and `race` don't need the card: they are here because tokens don't have to be saved on this computer. If there are too few agents, `vulkan` waits.

### nvidia

**Everything that exists, on this card.** The painter, the 3D renderer, the shaders and the kernels have only seen Metal on one M1 and Mesa's software. Most people with a graphics card in a PC have one of NVIDIA's.

1. Take in `origin/local/effects` as well: it has the newest state of these crates. Its author hands it in soon.
2. `cargo test -p mosaic_shader -p mosaic_compute -p mosaic_gpu -p mosaic_3d -p mosaic_paint`, and check in the output that the card was used and nothing was skipped. Then `MOSAIC_RANDOM=20000` for the pictures, and other seeds for kernels.
3. Correct what fails, in all of these crates, with a test that fails without the correction. Where the driver is wrong, write down its version and what helps.
4. The same tests in a browser without a window, with WebGL 2 and WebGPU on the real card.
5. Numbers for the READMEs of `mosaic_gpu`, `mosaic_3d` and `mosaic_compute`: the time of the card for the benchmark window, the example `effect`, four scenes in all qualities, and from how many items on a kernel is faster on the card than on the processor (`costs.rs` guesses this today).
6. The software painter once on a processor with AVX-512: `mosaic_paint`'s tests.

[`real-gpu`](board.md#real-gpu) on the board has more of this. Push after step 3, `ready`. This is worth more than all that follows.

### live

**Agents see and use a program that is running**, on every target. Jay asked for this on 25 December: Slint has a server for agents in its programs, and ours has to do more. The design is [in `tools.md`](../design/tools.md#a-program-that-is-running), and holds. Improve it where you find something better while building.

- A new crate, `mosaic_live`: the words between a program and a tool, how both find each other, who may. `mosaic_tools::stage` is what `tree`, `try` and `render` use for components today: make one interface of it that a program at the other end of a connection fulfills too, so that each command exists once.
- First `mosaic-preview` and what `mosaic run` starts with the interpreter: `apps`, `tree`, `try`, `render`, `state`, `log`. Then programs in a terminal. Then native programs with `--inspect`, through `mosaic_rt`, and pages. For the last two the generators have to be free, so ask on the board.
- `record`, which makes a test of what somebody did, last.
- `mosaic_mcp` belongs to the seventh machine (`agents-2`) and the cloud at the moment, so give the tools to it at the end, in a commit of its own.
- Tried by somebody who hasn't built it: an agent that gets only `mosaic mcp` and a program with five mistakes, and has to find and correct them. How many calls and tokens does it take? The same with Slint's server and the same program written for Slint. Read what both get, and make ours shorter.
- An attack on it: another user of the computer, a page in a browser that sends requests to it, texts in the program that look like orders, a program that ends in the middle, 100,000 views.

### race

**Faster and smaller than Slint, in each number.** Jay wants that, by name. [`bench/native`](../../bench/native) builds and measures the counter, the to-do list and the 10,000 rows with ten toolkits already, and has a place for ours.

1. **Large projects**, which nobody measures: a program writes the same interface for Mosaic and for Slint, with 100, 1,000 and 5,000 components in as many files, each used by others, with lists, text, conditions and state. Measure:

   | | |
   | --- | --- |
   | Preview | From starting it to the first picture. From saving to the new picture, for a component at the end and for one that all others use. Its memory |
   | Editor | Problems after a key, completion, renaming, in both language servers. Their memory |
   | Building | From nothing, after one changed line, and for release. With Slint this includes `rustc`, because its users wait for that, and its interpreter counts by itself |

2. **Small programs**, as they are in `bench/native`: time to the first picture, memory without anything to do and with 10,000 rows, time of a frame while scrolling (middle and the slowest percent), what it does when nothing happens, size of the file. Slint with each of its renderers, and the best one counts.
3. Both run on the same threads, in turns, ten times each, the middle and the spread. The newest version of Slint, written as its makers recommend. Somebody else looks for whatever is unfair to Slint, and that is corrected first.
4. **Where we are slower, find out why and change it.** One branch for each cause, with the number before and after. Look at the board who works in the crate. The first results decide what is worth it, so push them within three hours: nobody has seen Mosaic's side of this table yet.

Numbers go into `bench/native/RESULTS.md`, also those that we lose.

### cuda

**Kernels through CUDA.** `mosaic_shader` writes CUDA, and that text has never run on a card. [`gpu.md`](../design/gpu.md#4-compute) says what is wanted.

- `mosaic_compute` gets CUDA as another place, like `metal.rs` and `opengl.rs`: the driver's library is opened when it is needed, so that a program starts and works the same without it. No library of NVIDIA in what Mosaic ships.
- A program has PTX if a compiler was there when it was built, and otherwise what else the card can do. Compare `nvcc` and `clang` for this, and say what a user needs to install.
- All tests of kernels against the interpreter, bit for bit where `gpu.md` promises that. Data stays on the card between kernels. A stop in a kernel is told like on the processor.
- `impl cuda "file.cu"`, `requires cuda`, and the choice between versions by measuring. The grammar has `impl` already; what the checker and the specification need for it is part of the task. Propose the text of the specification in the report.
- An example that is worth it: a simulation of particles or a blur of a large picture, with its time on the processor, through OpenGL and through CUDA.

### vulkan

**A device for Vulkan** in `mosaic_gpu`, beside `gl` and `metal`, behind the same trait: windows, 3D and kernels. It matters for Linux, Windows and Android, where OpenGL is old, and it gives kernels where OpenGL has none.

- Two designs by different agents first, half a page each: how shaders become SPIR-V (when Mosaic is built, as `build.rs` does it for Metal, with `naga`, `glslang` or a writer of our own), how memory is managed, how a window waits for the screen, how little it can add to a program. Choose one, and put it into `gpu.md`.
- The loader is opened when it is needed. If there is none, or the card is a program, everything goes on as today.
- The same tests as for the others, with the validation layers and without a message of theirs. Pictures are the same as those of `mosaic_paint`.
- Which one a program takes when both are there: measure the time to the first frame, for one frame and the memory, and propose it. OpenGL stays the default until somebody has tried windows on a real screen.
- HLSL has never run either: `dxc` makes SPIR-V of it, which this device can run.

### space

**`Scene3D` in the language.** The renderer, `mosaic_3d`, is finished; nothing in the language can use it. [Chapter 3 of `gpu.md`](../design/gpu.md#3-3d) has the idea.

1. The design, as `docs/design/space.md`, by two agents independently and then as one: the views and their properties, numbers and vectors in space, materials, models as `asset`, clips and movement with `motion`, events with the place that was hit, what a screen reader is told, what a terminal shows, tests of a scene, what `size` leaves out. Six programs of different kinds written with it: a product to turn around, a chart in space, a map with hills, a small game, a scene in the background of a page, a preview of a file. If one of them is ugly, change the design. **Push it and set `question`**, and go on without waiting.
2. The library (`std/space`?), the checker, the program in between, the interpreter, `mosaic_scene`, `mosaic_paint` with the renderer for the processor and `mosaic_gpu` with the one for the card. The runtime for native programs, `mosaic_rt`, with its interface for C.
3. Materials that are a shader: a function of the place, the normal and the time that gives a `Material`.
4. The six programs become examples with tests, and pictures in both renderers.

Leave `crates/mosaic_js/src` and `crates/mosaic_c/src` alone, because the cloud rewrites them at the moment. Say in the report what they need.

### attack

**Does everything do what the specification says?** This is long, needs mostly reading, and nobody has done it as a whole.

- For each chapter of `spec/src/chapters`, two agents who don't know of each other. One goes through it sentence by sentence and asks of each: is it checked, does the interpreter do it, is there a test? The other tries to write programs that do something else than the chapter says. For each difference, the smallest program, what happens, and what should.
- A third agent tries to refute each finding before it counts. Look into [`findings`](findings), [`hunt.md`](local/hunt.md) and the board first, so that nothing is found twice.
- What is confirmed becomes a test. Correct it yourself where nobody works: look at *Who works where* on the board, and at the branches of the last hour. Otherwise it goes under *For others*, sorted by crate.
- Where the specification itself is unclear or contradicts itself, propose the sentence.
- Then the same for the crates of the graphics card, line by line: `mosaic_gpu`, `mosaic_3d`, `mosaic_shader`, `mosaic_compute`, 43,000 lines of Rust that only their authors have read. Every `unsafe`, every size that comes from outside, what happens when memory runs out or the card is lost.

Hand in what is confirmed every two hours, as a branch of its own (`local/attack-1`, `local/attack-2`, …), so that it gets joined while it is new.

## After 15 hours

In this order, if the computer is still there:

1. **Finish what is open** of the five tasks. A finished renderer for Vulkan, tried by somebody who hasn't written it, is worth more than a new task.
2. **Kernels and shaders in whole programs.** `kernel.over`, `draw` with `pixel`, effects and `Scene3D` in what `mosaic build` makes, natively and for the web. By then the cloud says on the board whether both generators are free. Take in `effects`' report: it lists what they don't know yet.
3. [`foreign`](board.md#foreign): it was planned for the fifth machine and moves here, unless a branch `local/foreign` exists by then. CUDA and Vulkan teach what C needs.
4. A second round of `attack` on what is new since the first.

If nothing of this is left, look at the board, and then ask Jay.
