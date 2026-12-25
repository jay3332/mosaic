# nvidia-2

Status: working

Corrections to `nvidia-pictures` and `nvidia-dashes`, which are on the shared branch. Somebody who had written neither read both and tried about 120 programs, then a second time what I had corrected.

## Done

- **Pictures that are read outside of `pixel`**, in `mosaic_check/src/shaders.rs`:
  - The second look, which knows the types, was left out without a word when one function couldn't be made for a type, also one that nobody calls. A wrong program passed `check` then. Now it tries everything, then what the components of this package use, then only what `app`, tests and `explore` use. The error is reported only if the last one fails too. So something impossible in a dependency doesn't refuse a program that never uses it, as my first correction did.
  - The same for constants, in `consts.rs`.
  - A component or a view for many types was marked inside, where it is right for other types. Now the place that uses it with a picture is marked. The name of a function as a value, and functions that change something, are marked where they are used, too.
  - A default that reads a picture was an error also where a call gives another value.
  - The condition of a refinement type, `provide` in `app`, `test … with`, and `vary` in `explore` weren't looked at.
  - `json.decode` uses the defaults of fields and checks the conditions of refinement types. Both are followed now, also in functions for many types. The message is at the `json.decode`, with the default or the condition and the reading as labels, because the type alone is right.
- **Dotted and dashed borders**, in `mosaic_paint/src/border.rs`:
  - With some lengths, such as 2,200 px, and in views with a `scale` like 1.1, they still changed when they were moved by whole pixels.
  - Older than both branches: from about 1,000 px down the window, one of 1,000 sides lost a whole dot, farther down more. The gap came from the exact ends of a side, and the dots from rounded ones.

## Being done

- The tests at home and on the card.

## To do

- A third look by the same reader.
