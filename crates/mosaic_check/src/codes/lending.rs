//! `lend`: places that a function changes for its caller.

use super::{Entry, error};

pub const ENTRIES: &[Entry] = &[
    error(
        "lend.missing",
        "The call doesn't say that the function changes something",
        "A `mutating` parameter changes what the caller has. The `&` at the call shows it to everybody who reads the call.",
        r#"
func add_all(from: List<int>, mutating into: List<int>) { for x in from { into.push(x) } }
func joined(a: List<int>, b: List<int>) -> List<int> {
  var all = a
  add_all(b, into: all)
  return all
}
"#,
        r#"
func add_all(from: List<int>, mutating into: List<int>) { for x in from { into.push(x) } }
func joined(a: List<int>, b: List<int>) -> List<int> {
  var all = a
  add_all(b, into: &all)
  return all
}
"#,
    ),
    error(
        "lend.needless",
        "This argument is only read",
        "`&` stands in front of a place that a function changes. This parameter isn't `mutating`, so the function gets the value and the place stays as it is.",
        r#"
func total(prices: List<int>) -> int = prices.sum()
func cost(prices: List<int>) -> int = total(&prices)
"#,
        r#"
func total(prices: List<int>) -> int = prices.sum()
func cost(prices: List<int>) -> int = total(prices)
"#,
    ),
    error(
        "lend.parameter",
        "Nothing can be lent for this parameter",
        "A `mutating` parameter belongs to a function that is called by its name. Traits, services, templates, kernels and libraries of other languages get values. Such a parameter has no default value either, because there would be no place to change.",
        r#"
trait Filter { func apply(mutating samples: List<float32>) }
"#,
        r#"
trait Filter { func apply(samples: List<float32>) -> List<float32> }
"#,
    ),
    error(
        "lend.place",
        "This can't change",
        "After `&` stands a `var`, a `state`, a part of one, `self` of a `mutating func`, or another `mutating` parameter. A `let`, a new value and an entry of a map aren't places that a function could change. A state can only be lent to a function without effects, because an effect could change the state meanwhile.",
        r#"
func twice(mutating x: int) { x *= 2 }
func eight() -> int {
  let n = 4
  twice(&n)
  return n
}
"#,
        r#"
func twice(mutating x: int) { x *= 2 }
func eight() -> int {
  var n = 4
  twice(&n)
  return n
}
"#,
    ),
    error(
        "lend.twice",
        "Two arguments may be the same place",
        "A function that gets two places changes both of them, so they must be different ones, and none may be a part of the other. `&a.x, &a.y` are different. `&xs[i], &xs[j]` aren't if `i` is `j`, and two parts of one list may overlap.",
        r#"
func move_one(mutating from: int, mutating to: int) { from -= 1; to += 1 }
func shift(counts: List<int>, i: int, j: int) -> List<int> {
  var now = counts
  move_one(from: &now[i], to: &now[j])
  return now
}
"#,
        r#"
func shift(counts: List<int>, i: int, j: int) -> List<int> {
  var now = counts
  now[i] -= 1
  now[j] += 1
  return now
}
"#,
    ),
    error(
        "lend.value",
        "This function can only be called",
        "A function with a `mutating` parameter needs a place, and one that is passed on as a value gets values.",
        r#"
func double(mutating x: int) { x *= 2 }
func all(xs: List<int>, change: (int) -> void) { for x in xs { change(x) } }
func f(xs: List<int>) { all(xs, double) }
"#,
        r#"
func double(x: int) -> int = x * 2
func all(xs: List<int>) -> List<int> = xs.map(double)
"#,
    ),
    error(
        "lend.waits",
        "Nothing can be lent while a program waits",
        "While an `async` function waits, others go on and could change the same place. So it takes a value and gives one back.",
        r#"
async func pause(mutating count: int) { count += 1 }
"#,
        r#"
async func pause(count: int) -> int { return count + 1 }
"#,
    ),
];
