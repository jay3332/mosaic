# Things in space, in the joined state

Status: working
Updated: 2026-12-30 01:23 UTC
Paths: `std/ui/scene3d.mos`, `crates/mosaic_space`, `crates/mosaic_scene/src/space`, `crates/mosaic_abi/src/space.rs`, `crates/mosaic_check/src/body/view/space.rs`, chapter 21

By the eighth machine, on `local/scenes`. Builds [space.md](../../design/space.md) step by step. Steps 1 and 2 were made on 24 and 25 December and stood on branches of their own.

## Done

- **Step 1** (in `local/joined`): `Scene3D`, `Group`, `Mesh`, `Camera`, `Material` and `Environment`, in the checker, the interpreter and tests.
- **Step 3**:
  - `Light` with `.sun`, `.point` and `.spot`, the material `.shadow`, `opacity`, and the shapes `.rod`, `.triangles`, `.heights` and `.disc` with a hole. `Shape.land` makes land from a function.
  - `picture` on a `Mesh`. It may be larger than 4096 pixels; it is halved then.
  - Motion: `animate`, `enter` and `exit` on things, lights, the camera and the environment, also without end.
  - In a window, another thread paints, with at most half of the processor and eight threads. What moves without end gets ten pictures a second. Tests and tools paint at once, always with all pixels.
  - Messages for what people bring along from flat views and other libraries: `.slide_up` on a thing, `at: (1, 0, 0)`, `material: #ff0000`, `texture`, `shared` and more.
  - The page *Landing* of the design is a test, and a list of 10,000 rows with a scene each makes only those that are seen.
- **Step 4**, in the checker, the interpreter and tests:
  - Presses, the pointer, drags and the wheel on things, with `Hit` and `Drag3D`. `Pin` puts flat views at a place in space.
  - `label`, `role`, `focusable` and the ring of the focus on things. `self.hovered`, `self.pressed` and `self.focused` work in a component that is a thing.
  - With `on camera_change`, people turn, move and zoom the camera with a mouse, fingers, the wheel and keys. `follow` names a thing that the camera looks at.
  - During a press in a scene, a camera that sees everything stays as it is, and what the hand does to the camera is shown at once.
  - The chart and the tower of the design are tests, with their own checks as they were written.
  - Chapter 21 says what is hit, which events things have, where pins are, and what assistive technology finds.

## Different from the design

- `Shape.heights` takes a list of numbers, and not an `image`. A picture has 8 bits for each number, or is another kind of value, and nobody could compare two of them.
- Motion lives in `mosaic_scene`, not in `mosaic_space`.
- `Light` is a component around a built-in view that isn't exported, so its color is a `Color` and moves as one.

## What isn't there yet

- Steps 5 to 8: models; the card; lines, `surface`; native programs, terminals and pages. A build for one of these targets says so.
- A drawing (SVG) as a `picture` has the pixels of its own size, however large the thing is.
- `material` of a thing in tests can't be asked for.

## How it was tested

On Linux: all tests of `mosaic_scene`, `mosaic_space`, `mosaic_abi` and the scenes in `mosaic_interp`; the golden cases of the checker. On GitHub, before motion was added: `mosaic_3d` and `mosaic_space`.

What nobody looked at: a window on a real screen, where another thread paints. The tests ask that thread for pictures and compare them with those painted at once.

## Questions

None.
