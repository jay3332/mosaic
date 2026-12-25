# nvidia-2

Status: working

Corrections to `nvidia-pictures` and `nvidia-dashes`, which are on the shared branch. Somebody who hadn't written them read both and tried about 120 programs, and found what is below.

## Done

Nothing is tested yet.

## Being done

- **Pictures that are read outside of `pixel`**, in `mosaic_check/src/shaders.rs`:
  - One function that nobody calls and that can't be made for a type, and the second look, which knows the types, was left out without a word. A wrong program passed `check`. The same for constants, in `consts.rs`.
  - A component or a view for many types was marked inside, where it is right for other types. Now the place that uses it with a picture is marked.
  - The name of a function as a value, and functions that change something, were marked inside of the function, which is right for a shader.
  - A default that reads a picture was an error also where a call gives another value.
  - The condition of a refinement type, `provide` in `app`, `test … with`, the defaults that `json.decode` uses, and `vary` in `explore` weren't looked at.
- **Dotted and dashed borders**, in `mosaic_paint/src/border.rs`: with some lengths, such as 2,200 px, and in views with a `scale` like 1.1, they still changed when they were moved by whole pixels.

## To do

- The random pictures of `mosaic_gpu` on the card with both corrections.
