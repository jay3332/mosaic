# Ray Weekend

The ray tracer from the book "Ray Tracing in One Weekend": balls of matte color, metal and glass, a camera with a lens, and the final scene with 484 balls. The original writes one picture into a file. Here it is in a window, gets better while one looks at it, and one can walk around in it.

## Where it comes from

- Original: [RayTracing/raytracing.github.io](https://github.com/RayTracing/raytracing.github.io), folder `src/InOneWeekend`, commit `0ab7db4` of 25 April 2025, written in C++. `aabb.mos` and `bvh.mos` come from `src/TheNextWeek`, the second book.
- By Peter Shirley, Trevor David Black and Steve Hollasch.
- License: CC0 1.0, see [`LICENSE`](LICENSE).

The scenes besides the final one are listings in the text of the book. No picture of the book is in this folder.

## Lines

| | Files | Lines of code |
| --- | --- | --: |
| Original | the 11 files of `src/InOneWeekend` | 507 |
| Mosaic, the same rules | the 11 files from `rtweekend.mos` to `scenes.mos` in the table below, and `rendering.mos`, `ppm.mos` | 436 |
| Original, boxes in boxes | `aabb.h`, `bvh.h` | 132 |
| Mosaic, boxes in boxes | `aabb.mos`, `bvh.mos` | 111 |
| Mosaic, the window | `main`, `workshop`, `finder`, `settings`, `studio`, `moving` | 410 |
| Mosaic, a picture for the screen | `png.mos` | 64 |
| Mosaic, tests | at the end of the same files | 772 |

Counted the same way on both sides: no blank lines, and no lines that are only a comment. The original has no tests and no window. `scenes.mos` has four scenes that aren't in `main.cc`.

## What became what

| Original | Mosaic | Why it has another shape |
| --- | --- | --- |
| `random_double` with `std::rand` | `struct Random` in `rtweekend.mos` | A generator that everybody shares is a hidden state. Here it is a value, so the same seed gives the same picture, and a test can begin in the middle. |
| `vec3` with operators | `struct Vec3` with `plus`, `minus`, `times`, `scaled` | Types of one's own have no operators. Formulas get longer and have to be read from the inside to the outside. |
| `degrees_to_radians` | the type `deg` | `20deg` can't be taken for a number, and `tan()` takes it as it is. |
| `random_in_unit_disk`, `random_unit_vector`, `scatter`, `get_ray`, `ray_color` | `extend Random { … }` in the file where each belongs | Arguments can't be changed, so what uses up random numbers is a function of `Random`. |
| `class hittable` with `virtual bool hit(…, hit_record& rec)` | `trait Hittable` with `hit(…) -> HitRecord?` | One result instead of a yes or no and a place to write to. Nobody can read a record that wasn't filled. |
| `class material` and three subclasses with `shared_ptr` | `enum Material` with three cases, and one `match` | All that a surface can do is in one place. Two materials can be compared. |
| `fuzz(fuzz < 1 ? fuzz : 1)`, `std::fmax(0,radius)` | `type Fuzz = float where self <= 1.0`, `type Radius = float where self >= 0.0` | A wrong number doesn't compile, and isn't repaired in silence. |
| `hit_record::set_face_normal` | `Sphere.record` | The record is made once, with everything in it, and only for the ball that is hit in the end. |
| 11 private fields of `camera` and `initialize()` | `struct Viewport`, from `camera.viewport()` | A camera can't be half ready, or have old numbers after it has moved. |
| the three loops of `camera::render` | `struct Rendering` in `rendering.mos` | They can stop after every pixel and go on later. That is what the window needs. |
| `write_color` | `to_byte` in `color.mos`, `ppm` in `ppm.mos` | The bytes go to the screen as well as into the file. |
| numbers in `main.cc` | `enum Scene`, and `settings.mos` | One chooses them while the program runs. |
| `std::clog << "\rScanlines remaining: …"` | `Studio.status` and a `Progress` | The words are a function of the value, so a test can read them. |
| `bvh_node` with two pointers, and calls of itself | `struct Bvh`, a list in which each box knows what comes after it | A ray goes through the list once, from the front to the end. That is one loop, and in the interpreter it is faster than calls of itself. |

## The window

- The first picture is 40 pixels wide, and then each is twice as wide, up to the size that was chosen. From there on, each pixel gets one more sample per round.
- Dragging turns the camera around what it looks at, the wheel goes nearer, and a click makes sharp what is there. The keys: arrows turn, with Shift they move, `+` and `-` go nearer and further away, `F` makes the middle sharp, `0` goes back to the start, Space stops and goes on, and Ctrl-S or ⌘S saves. A key that is held stops or saves only once.
- Scene, size, samples, bounces, distance, field of view, width of the lens and the distance of what is sharp can be chosen. A change begins a new picture, but more samples go on with the old one. So does another distance of what is sharp while the lens has no width: then everything is sharp, and the picture would be the same.
- "Save picture" writes the PPM file of the original.
- `next_portion` in `studio.mos` looks for the number of pixels per frame that takes between a 100th and a 25th of a second, so that the window answers.

## What was left out, and what is different

**Left out**

- `random_on_hemisphere`, `camera::sample_disk`, `interval::contains`, `size` and `universe`, and `hittable_list::clear`. Nothing in the first book's final program calls them.
- `vec3::operator[]`, and with it `aabb::axis_interval`. There is `.x`, `.y` and `.z`, and `enum Axis` for the longest side of a box.
- The programs of the earlier chapters, such as the picture that is only a gradient, or the one with colors for normals.
- `src/TheNextWeek` and `src/TheRestOfYourLife`, except for the boxes: no moving balls, no textures, no light sources, no smoke. The boxes are here because they were worth it, see the times below.
- In the boxes: corners in any order, moving a box, `universe`, and the padding for flat things, because there are only balls. A ball with the radius 0 is flat, so the tree can lose it where the original finds it. No scene has one.
- `hittable_list` can hold anything that can be hit. `HittableList` holds only balls, because there is nothing else.

**Different**

- *The order of the samples.* The original takes all samples of a pixel and then goes to the next one. Here every pixel gets one, and then every pixel gets another. With one sample per pixel and the same first random number, both are the same picture. With more, the noise falls differently. The order of the original is in a test, which compares whole files.
- *Which random numbers.* C++ leaves open what `std::rand` gives, and in which order the arguments of a call are worked out. So the original makes another scene with another compiler. This port has the generator of Microsoft's library and works out arguments from the last to the first. Of three generators and both orders, only this gives the balls of the final picture in the book.
- *The generator begins again* with each picture in the window. In the original it goes on after it has made the scene.
- *Field of view of 90 degrees.* The tangent of 45 degrees is 1.0000000000000002 here and 0.9999999999999999 in C++, so the last digits of positions differ. In the pictures that were compared, no byte does.
- *Samples and bounces.* The window begins with 100 samples per pixel and 320 × 180 pixels. `main.cc` has 10 samples and 1200 × 675, which can both be chosen.
- *Turning stops at the height of what the camera looks at*, so it doesn't get below the ground, and at 85 degrees above it. Right above, there would be no left and right.

## Kernels

**The program has no `kernel`.** Today, `mosaic check` doesn't look at what is in one, and a program that calls one stops. As they are planned, this is what they can do for a ray tracer.

*The step from light to bytes* fits: it is the same for each number, and no number depends on another.

```mosaic
kernel byte_of(light: float32) -> uint8 {
  reference {
    let brightness: float32 = if light > 0.0 { float(light).sqrt().to_float32() } else { 0.0 }
    let most: float32 = 0.999
    return uint8.clamped((256.0 * float(min(brightness, most))).truncate())
  }
  impl simd {
    let scaled = light.max(.all(0.0)).sqrt().min(.all(0.999)).mul(.all(256.0))
    // Lanes only round to the nearest number. Where that is above, the one below is right.
    let nearest = scaled.to_int_clamped()
    let is_above = scaled.is_less(nearest.to_float32())
    return is_above.select(nearest.wrapping_sub(.all(1)), nearest).to_uint8_clamped()
  }
  verify exhaustive
}
```

This has never run as a kernel. `mosaic check` finds no problems in the two bodies when they are ordinary functions. Written again in C, they agree for all 2³² values of a `float32`. For 102 of these values, `to_byte` with its 64 bits gives another byte, because a root with 32 bits is rounded up to the next step.

*The rays* don't fit. A kernel works on lanes of `bool`, `uint8`, `int16`, `int` and `float32`. The original counts with 64 bits. Its ground is a ball with a radius of 1000, for which 32 bits are few. A lane can hold one number, and a hit has seven, a yes or no, and a material. And how often a loop runs can't depend on a ray, but each ray bounces as often as it does.

## How it was tested

`mosaic check` finds no problems, and `mosaic fmt --check` nothing to format.

88 tests ran, and all of them passed. They cover the rules, the boxes, the files for pictures, the camera's movements and `Studio`. The numbers in them come from the code of the original: a model of it was written in C by reading it. The original itself was neither built nor run. The model isn't in this folder.

- `main.cc` with a picture of 4 × 2 and one of 32 × 18 pixels, 10 samples each: the file is the same, byte for byte.
- All five scenes with 40 × 22 pixels and two rounds: the same. Outside of the tests also with 80 × 45 pixels and three rounds.
- 780 random rays in 13 heaps of up to 12 balls: the tree finds exactly what the list finds. The final scene was compared as a picture. The one difference has a test of its own: a ray that runs along the side of a box, and only touches it, misses what is in it. By its code, the original does the same.

5 tests **have not run**: those that render `Workshop`, because Mosaic can't run such tests yet. Their types were checked as ordinary functions. One line couldn't be checked that way, the one that looks into the files of a test.

The window was painted and used with a small program around Mosaic's own engine, because `mosaic run` and `mosaic render` aren't there yet. This was done in 1280 × 800 and 390 × 844, light and dark, and in sizes from 360 × 480 to 1920 × 1080, also changing while a picture was made. It covered all scenes, dragging, the wheel, clicking, the keys, stopping and going on, more samples after the last one, another size, saving with files that only a test sees, and the message when there is nothing to save yet. It hasn't run as an app on a real system.

**Times.** All of these are times of **the interpreter without its optimizer**, three runs each, on a machine that was busy with other work. They say nothing about compiled programs, which weren't measured.

| | Interpreter |
| --- | --: |
| Final scene, 80 × 45 pixels, one sample, asking all 484 balls | 5.2 to 5.7 s |
| The same with boxes in boxes, with making the tree | 0.4 to 0.5 s |
| Final scene, 160 × 90 pixels, one sample, with boxes | 1.5 to 2.1 s |
| Final scene, 1200 × 675 pixels, one sample, with boxes, one run | 85 s |
| Hollow glass, 160 × 90 pixels, one sample, with boxes | 1.0 to 1.2 s |
| Hollow glass, the same without boxes: there are only five balls | 0.9 to 1.0 s |
| Making the tree of the final scene | 0.05 to 0.07 s |
| One PNG for the screen, 320 × 180 pixels | 0.02 s |
| One PNG for the screen, 1200 × 675 pixels | 0.24 to 0.30 s |
| The PPM file to save, 1200 × 675 pixels | 0.30 to 0.52 s |

So in the interpreter, the size of the original is for those who can wait, and the window stands still for at least a quarter of a second at the end of each round, and for longer when one saves. Below that, one can work with it.

## Worth reading

- [`src/material.mos`](src/material.mos): the three materials, as values and one `match`.
- [`src/bvh.mos`](src/bvh.mos): a tree in a list, 61 lines of code, with a test that asks the plain list whether each answer is right.
- `Studio.go_on` in [`src/studio.mos`](src/studio.mos) and `watch is_working` in [`src/workshop.mos`](src/workshop.mos): long work in a window that still answers. The first is a value that a test can run in any portions, the second is eleven lines.
