# The C side of a Mosaic program

What generated C looks like and what it stands on. This file is written for the author of the code generator: it says how each part must be used. Meaning comes from the specification, the reasons from [native.md](../../../docs/design/native.md) and [runtime.md](../../../docs/design/runtime.md).

| | |
|---|---|
| `include/mosaic/*.h` | what generated code includes: numbers, strings, collections, functions, tasks, frames, JSON. `program.h` includes all |
| `include/mosaic.h` | the interface with the runtime library: scene, platform, description of the program. Also C++17 |
| `include/mosaic/abi.h` | numbers of properties, events and enum cases, made by `tools/abi.py` from `crates/mosaic_abi` |
| `src/*.c` | the core: the slow halves of the headers, turns, updating, tasks. Compiled into the library, or together with the program |
| `examples/*.c` | the output to aim for |
| `tests/` | `run.py` builds and runs everything everywhere. `fake_scene.c` stands in for the library and prints what the program does |
| `bench/` | measurements against C and Rust, and `cycles.c`: whether memory grows while things come and go |

```sh
tests/run.py                                                      # needs python3 and clang or gcc; uses qemu, wine, zig and node when they are there
cc -Iinclude examples/todo.c tests/fake_scene.c src/*.c -lm -o todo && ./todo   # then type `help`
```

## 1. Rules for all code

**Flags.** C11 with `-ffp-contract=off`, without which some targets round differently. Never `-ffast-math`. The output must compile without warnings with `-Wall -Wextra`.

| Macro | |
|---|---|
| `MOS_COUNT_BLOCKS` | counts blocks, checks the sizes given back, and that functions on the stack aren't kept. For tests |
| `MOS_DEVELOP` | reports equal keys |
| `MOS_PLAIN_MALLOC` | `malloc` for every block instead of pools. For tools that look for wrong use of memory, such as AddressSanitizer; `MOS_COUNT_BLOCKS` does so too |
| `MOS_NO_BUILTINS` | uses the code for compilers without overflow builtins |

All files of a program must be compiled with the same ones.

**Names.** The runtime uses `mos_…` and `MOS_…`. Generated code must not: `Type`, `Type_function`, `Component_LINE_event`, `t1`, `t2` for temporaries. Every other scheme works too. Everything but `main` is `static`.

**Order.** C leaves the order of arguments, operands and `{…}` open, and compilers really differ. When more than one part of an expression can have an effect or stop the program with another code or line, all but the last go into temporaries first. `mos_add_i32(mos_mul_i32(a, b, at), c, at)` is fine; `f(g(), h())` isn't.

**Loops.** `continue` in a `for` with a range must not skip the step: `for (int32_t i = a; i < b; i++)`. For `a..b` with an end that can be the greatest `int`, count with `int64_t`.

**Lines.** `#line N "file.mos"` before code of a line, and `#line N "file.c"` before what has no source. `mos_at` is `MOS_AT(file, line)`, with the number of the file in `mos_app.files`. It is only data: no cost until the program stops.

**Stopping.** Checks call `mos_stop_…`, which never return and free nothing. `panic(text)` is `mos_stop_str("program.panic", text, at)`, which gets an owner of the text. A function that can call itself, also through others or a function value, starts with `MOS_CHECK_DEPTH(at);`. That includes what is made for types that contain themselves: `T_eq`, `T_hash`, `T_write`. (`T_drop` needs none: it works through long chains without the stack.)

**Empty structs** and `void` as a type argument don't exist in C: use a `uint8_t`.

## 2. Who owns what

Everything counted is a pointer to a block that starts with `uint32_t owners`. Literals and empty values are static: their count is `MOS_STATIC`, and counting leaves them alone, so nobody has to know.

1. **Arguments are borrowed.** The caller keeps an owner until the call returns. A function that stores an argument adds an owner: `T_keep`.
2. **Results are owned.** The caller must store, give away or drop them.
3. **`given` in a name means that the callee takes the owner over.** `T_push(&xs, given)`, `mos_set_str(node, slot, given)`, `T_concat(given, other)`. Pictures, fonts and paints are only lent: a node keeps an owner of its own for each picture that it shows or that its `draw` has painted, until it shows another one or goes.
4. **A variable's last use gives it away** instead of keeping and dropping. This is what makes changes happen in place: with a second owner left over, the first change copies everything.
5. **`T_drop` ends an owner**, at the end of the scope, last variable first. `T_set(&slot, value)` stores a value that is given and drops the old one afterwards, so that the new one may come from the old one.
6. **What is assigned to can change meanwhile**, so the order of the language is kept: indexes and keys of the place first, into temporaries; with an operator, the old value next, kept; then the value on the right; and only then the way down to the place, as it is by then. `xs[i()] += f()` becomes `int32_t t1 = i(), t2 = *Ints_at(xs, t1, at), t3 = f(); *Ints_change(&xs, t1, at) = mos_add_i32(t2, t3, at);`. When the right side can't change the variable, `s += part` is one call. Arguments of `push`, `insert` and the like are evaluated before the variable is touched in the same way.
7. Reading from a cell or a field borrows. **Keep it first when the code after it can change that place**, which any call of a function that changes state, an event, a function value and `await` can: `Fn_void t1 = Fn_void_keep(b->toast.run); t1->call(t1); Fn_void_drop(t1);`. The same goes for an argument that comes from a cell that the callee changes.

Structs and enums with counted parts have `T_keep(const T *)`, `T_drop(T *)`, `T_copy`, `T_set` and `T_eq`, written out for each field; `MOS_TYPE(T)` makes the `mos_type` out of the first two that collections of them need. Structs are borrowed as `const T *`, and given and returned by value.

```c
typedef struct Todo { mos_str id, text; bool done; } Todo;
MOS_INLINE void Todo_keep(const Todo *x) { mos_keep(x->id), mos_keep(x->text); }
MOS_INLINE void Todo_drop(Todo *x) { mos_str_drop(x->text), mos_str_drop(x->id); }
MOS_TYPE(Todo)                       // Todo_type
MOS_LIST(List_Todo, Todo, Todo_type) // List_Todo, a pointer
```

**With `MOS_THREADS`** a block can be known to several threads. `mos_mark(block)`, before another thread gets it, sets the highest bit of its count. From then on everybody counts it with atomics, `mos_is_only` is false for good, and so every change copies. What a marked block reaches is marked or static. So code asks `mos_is_only(block)` and never `owners == 1`, and whoever gives up an owner has to be ready to be the last one. The first call of a thread is `mos_thread_begins(stack_end)`, and the last one `mos_thread_ends()`.

**Works that are left.** What a work makes belongs to its `mos_own` (`src/own.h`). When nobody waits for it any more, `mos_apart_cancel` sets `mos_stack_end` of its threads to `MOS_ALL_STACK`. `MOS_LOOK()` in a loop, `MOS_CHECK_DEPTH` and a stop see that and call `mos_leave()`, a `longjmp` to the beginning of the work. Then its handles are closed, and `mos_own_drop` frees all of its blocks. So code that a work can reach may hold only memory of `mos_alloc` while it calls code of the program, and no lock. While `mos_mine` is set, `mos_keep` and `mos_left` don't touch marked blocks but add up what has changed, and `mos_own_keep` tells them at the end. This needs an owner of each such block for as long as the work runs: its function value. Whoever lets other threads help marks what they get, calls no code of the program before they have ended, and then calls `mos_own_unmark()`.

## 3. Values

| Mosaic | C |
|---|---|
| `int`, `int64`, `uint8`, … | `int32_t`, `int64_t`, `uint8_t`, … |
| `float`, `px`, `Angle`, `Ratio`, `Duration` (ms) | `double` |
| `float32` | `float`. Every result is rounded with a cast |
| `bool`, `char`, `Color` | `bool`, `uint32_t`, `uint32_t` as 0xRRGGBBAA |
| `string` | `mos_str`, never null |
| struct, tuple | `struct` with the fields in order |
| enum without payloads | `uint8_t` and numbers of the cases |
| enum with payloads | `struct { uint8_t tag; union { … } as; }`. When only a part of `as` is filled, start with `= {0}`: compilers warn otherwise |
| a part of a type that contains the type itself | `MOS_BOX(Box_Expr, Expr)`, a counted pointer. Also makes dropping long chains safe for the stack |
| a type with a condition | its base. `MOS_TRY` makes a test out of a condition that could stop: then the value isn't of the type |
| `T?` | null for pointers, `MOS_NO_CASE` for enums without payloads, `MOS_NO_BOOL` for `bool`, null `kind` for `View`, and else `MOS_OPTIONAL(Opt_T, T)` with `has`. `mosaic.h` has those of numbers |

**Numbers.** `mos_add_i32(a, b, at)` and so on for `add sub mul neg div rem shl shr` and `i8 i16 i32 i64 u8 u16 u32 u64`. Leave the check out where the ranges prove it, and write C's operator then. `float` uses C's operators; `%` is `mos_fmod`. `round`, `floor`, `ceil` and `truncate` give an `int`: `mos_round`, `mos_floor_i32`, `mos_ceil` and `mos_truncate`, which stop when it is out of range. `floored` is `mos_floor`, `multiply_add` is `mos_fma` and `mos_fmaf`, `to_float32` a cast. `int.from(x)` is `mos_i32_from`.

**Two kinds of equality.** `==` is `T_eq`: NaN differs from itself, and maps ignore order. Whether a cell *changed* compares exactly: `mos_same_f64`, maps with order (`MOS_MAP_SAME`). For types without `float`, maps and sets inside they are the same function. A list or map with `float` in it uses `MOS_LIST_EQ_FLOAT` and `MOS_MAP_EQ_FLOAT` for `==`, because `xs == xs` is false when there is NaN in it.

Functions and views have no `==`, and a cell that contains one always counts as changed: what a function does can be another thing although it is the same code. So a type with a function in it has a `T_same` of its own, made with `MOS_NEVER_SAME`, and a cell that is only a function needs no comparison at all. What an `async computed` depends on compares the other way: functions never count as changed there (`MOS_ALWAYS_SAME`, `MOS_MAP_SAME_WITH`).

**A third one for keys.** NaN is the same key as NaN, and `0.0` as `-0.0`: `mos_same_key_f64`. A type with `float` in it that is a key needs such a function beside `T_eq`, made of the same macros (`MOS_LIST_COMPARE`, `MOS_MAP_COMPARE`), for `SAME` of the map.

**Hashes** are made of `mos_hash_u32`, `mos_hash_u64`, `mos_hash_f64`, `mos_str_hash` and `mos_hash_and`, the same on every target. They are never 0. Collections have `MOS_LIST_HASH`, `MOS_MAP_HASH` and `MOS_SET_HASH`; the last two don't depend on the order.

## 4. Strings

```c
static MOS_LITERAL(s_left, 5, 5, " left");                     // bytes, characters, text
mos_str t1 = MOS_FORMAT(MOS_I(count), MOS_S(MOS_STR(s_left))); // "$count left": measures, allocates once, writes
MOS_EXTEND(&self->log, MOS_S(t1), MOS_C('\n'));                // log += "$t1\n": in place when there is room
mos_str_drop(t1);
```

`mos_str_of_i64` is the short form for `"$n"`. `slot += part` is `mos_str_append(&slot, part)`. `s = "$s…"` is `MOS_EXTEND` too, and parts may be `s` itself; appending n times costs time in proportion to the result. Each kind of number has its own `MOS_…` part, because `16px`, `7%` and `120ms` print with their unit.

A string has no 0 at its end. `s->chars` is `s.count`, and positions are in characters: `slice` and `index_of` are fast for ASCII and walk otherwise. `for c in text` is described at `mos_char_next`. A constant string never needs a temporary; equal literals should share one.

## 5. Lists

A `MOS_LIST(Name, T, type)` for every element type. `type` is `mos_plain1`, `2`, `4`, `8` or `16` for elements of that size without counted parts, `{sizeof(T), NULL, NULL}` for other sizes, `mos_strings`, and `T_type` for the rest.

| Mosaic | C |
|---|---|
| `[1, 2, 3]` of constants | `MOS_LIST_LITERAL` and `MOS_LIST_OF`: static, copied when changed |
| `[a, b]` | `Name xs = Name_new(2); xs->at[0] = …; xs->at[1] = …; xs->head.count = 2;` |
| `[]` | `Name_new(0)`: static |
| `xs.count` | `(int32_t)xs->head.count` |
| `xs[i]` | `*Name_at(xs, i, at)`, borrowed |
| `xs[i] = v` | `i`, then `v`, then `T_set(Name_change(&xs, i, at), v)` |
| `xs.push(v)`, `insert`, `remove` | `Name_push(&xs, given)`, `Name_insert(&xs, given, i, at)`, `Name_remove(&xs, i, at)`: the result is owned |
| `a + b` | `Name_concat(given, other)`: in place when nobody else has `given`. Both may be the same list |
| `xs.slice(a, b)` | `Name_slice(given, a, b)` |
| `for x in xs` | `MOS_EACH(T, x, xs) { … *x … }`. When the body can change where `xs` came from: `Name t1 = Name_keep(xs);` and drop it after |
| `.filled(n, v)` | `(Name)mos_list_repeat(&v, n, &type)`, which borrows `v`; empty when `n` is below 0 |
| `==`, hash, `sorted_with` | `MOS_LIST_EQ`, `MOS_LIST_HASH`, `MOS_LIST_SORT`: functions made when needed |

`map`, `filter`, `fold`, `any`, `count_where` … are loops. `remove_where` moves what stays to the front of `Name_own(&xs)`, drops the others and ends with `Name_cut`.

**Changing deep inside.** `xs[i].name[j] = v` goes down with pointers, and makes each block on the way the only owner of itself:

```c
int32_t t1 = …;                                     // the indexes, then v, are evaluated first
Row *row = List_Row_change(&self->xs, i, at);       // copies the list if someone else has it too
*List_int_change(&row->name, j, at) = t1;           // copies this inner list if someone else has it too
mos_changed(&self->inst, APP_XS, …);
```

A pointer into a block is only valid until the next thing that can change or drop the variable. `xs[i].text += "a"` is `mos_str_append(&List_Row_change(&xs, i, at)->text, s_a)`: with one owner nothing is copied.

**In loops** that only change elements, take the pointer and the count out: `int32_t *items = List_int_own(&row); uint32_t count = row->head.count;` and `items[mos_index(j, count, at)]`. This is most of what separates tight loops from C (section 13), and compilers can't do it themselves, because a store through the pointer could change the header.

**Where all positions are known before a counted loop**, one check stands before it, and the loop is there twice: `if (mos_span_within(…, count)) { … at[mos_sure_index(…)] … } else { … at[mos_index(…)] … }`. A `mos_span` is the smallest and the largest value that a number can have in the loop, worked out from the ends of the loops around it. The second loop stops where the program says it, with everything that it did before. Programs for development and with `--optimize size` have only the second one.

**A part that is only read** is no list: `mos_cut row = mos_cut_of(cells->head.count, a, b);`, then `cells->at + row.from` and `row.count`, or `MOS_EACH_OF(double, x, cells->at + row.from, row.count)`. The list has to keep an owner and may not change meanwhile.

## 6. Maps and sets

`MOS_MAP(Name, K, V, HASH, SAME, KEEP_K, DROP_K, KEEP_V, DROP_V)` and `MOS_SET(Name, K, HASH, SAME, KEEP, DROP)`. The parameters take *pointers*; `MOS_STR_HASH`, `MOS_HASH_INT`, `MOS_SAME`, `MOS_KEEP`, `MOS_NOTHING` … are ready. Keys are always borrowed, values given.

- `m[key]` is `Name_get(m, key)`: a pointer or null, borrowed.
- `m[key] = v` is `Name_put(&m, key, v)`. `m.remove(key)` moves the value out.
- `m[key] = (m[key] ?? 0) + 1` looks for the key once: `bool found; int32_t *v = Name_open(&m, key, &found); *v = mos_add_i32(found ? *v : 0, 1, at);`. When `found` is false the place is empty, and must be filled before anything else happens, also before the program can stop.
- `for (k, v) in m` is `MOS_ENTRIES(Name, e, m) { … e->key, e->value … }`. `break` and `continue` work. As with lists, keep `m` first when the body can change where it came from.
- Keys with `float` in them take `MOS_F64_HASH` and `MOS_F64_SAME`, or a function for the same key (section 3).
- A map in a type that contains itself: declare `static void T_drop_all(…)` or `T_drop` before the macro, and give that as `DROP_V`.

## 7. Functions

`MOS_FN(Fn_int_bool, bool, int32_t)` for a type of functions, `MOS_FN0` without parameters. A lambda is a struct that starts with `struct Fn_int_bool_data` and goes on with what it captured.

| | |
|---|---|
| captures nothing | `static const struct Fn_int_bool_data f = {MOS_FN_STATIC, f_call};`, used as `(Fn_int_bool)&f` |
| passed to a function that doesn't keep it | on the stack with `MOS_FN_BORROWED`, captures borrowed. Better: specialize the callee and need no function value |
| kept | captures owned: `mos_fn_new(&(Name){{MOS_FN_OWNED(&Name_kind), Name_call}, …}.fn.head)`, where the kind has the size and a `drop` for captures |

Calls are `f->call(f, x)`. Which parameters are kept must be known from the callee: storing, returning, capturing and passing on to a parameter that is kept count.

**A lambda in a component captures frames, not cells**: the instance (`self`), and each item or shown block around it whose variables it reads, each kept with `mos_frame_keep` and dropped with `mos_frame_drop`. It sees later changes in this way, and a function can still be called after its component was removed: the cells stay until the last owner is gone.

## 8. Frames

What comes and goes as one is a *frame*: an instance of a component or service, an item of a `for`, or a block shown through a view value. The branches of `if` and `match` are part of the frame around them. `inst.h` describes every function; this is how they fit together.

```c
typedef struct Row {
  mos_inst inst;             // first: mos_inst, mos_block for items, mos_shown for blocks of view values
  const Row_events *on;      // events that its use listens to, and `cx` for them
  void *cx;
  Todo todo;                 // cells
  mos_node text_8;           // nodes that are set later
  uint8_t if_9;              // branch that exists; 0 is none
  Button *button_10;         // children
} Row;
enum { ROW_TODO_TEXT = 1, ROW_TODO_DONE = 2 }; // one bit for each cell, or field of a cell, that something reads
```

At most 32 bits: when there are more cells, those that are read by the fewest share the last bit.

**The functions of a component.** `X_new(up, pos, parent, before, on, cx, properties…)` makes it, with properties given. It makes the frame, sets the cells, makes the nodes from the outside in, and ends with `X_show(self, UINT32_MAX)`, which fills in everything that can change. `X_show(self, dirty)` tests bits in the order of the source. `X_update` calls it. `X_remove` sets `on` to null, because nothing hears what happens from then on, and removes the children, *last to first*. `X_drop` ends the links to services and contexts, then releases them and the cells, and may run much later: until then functions that somebody kept can still read and change cells, and computed cells still follow.

**A new frame starts with zeros**, so branches, nodes and children need no setup. A string cell must be set before anything reads it, to `MOS_EMPTY` if need be.

**Changing a cell** is a store and `mos_changed(inst, bits, computed)`, where `computed` has the bits of all computed cells that depend on it, also through others. Compare first when a comparison is cheap (numbers, bool, enums); for strings and lists the update does it. Nothing else happens until the turn ends.

**A computed cell** is a function that computes when its bit is in `stale`, and sets its bit in `dirty` when the value differs. Update functions call it before they look at `dirty`:

```c
static List_Todo App_shown(App *self) {
  if (self->inst.frame.stale & APP_SHOWN) {
    self->inst.frame.stale &= ~(uint32_t)APP_SHOWN;
    mos_look(&self->link_todos);               // for each service or context that it reads
    List_Todo value = …;
    if (!List_Todo_eq(value, self->shown)) self->inst.frame.dirty |= APP_SHOWN;
    List_Todo_set(&self->shown, value);
  }
  return self->shown;
}
static void App_update(mos_frame *f, uint32_t dirty) {
  App_shown((App *)f), dirty |= f->dirty, f->dirty = 0;
  …
```

### Positions

Every component, `if`, `match`, `for` and slot in a frame gets a number, rising in source order, contents of branches included. One whose nodes can change also gets the next number, for what follows it, before the positions of what is in it. A component that is always one node needs only one. So `if` 1 (and 2), the button in it 3, a `for` after it 4 (and 5).

Two things need them:

- `mos_walk(f, pos)` before a piece makes, removes or updates frames, and before its condition or list is evaluated. The runtime updates what comes earlier in the tree and changed by itself first, so everything observable happens in tree order. Pieces that only set values of nodes don't call it.
- `at(f, pos, index)` of the frame, which gives the first node at or after a position in the same parent node: 0 when nothing follows, `MOS_END` at the end of the outermost list. It is a `switch` that falls through from each piece to the next one. `mos_node_after(f, pos)` uses it to find the place for new nodes.

A frame with always one outermost node stores it in `root`. Others leave `root` 0 and have `nodes`, which calls `each` with every outermost node in order.

### `if` and `match`

```c
mos_walk(f, 1);
uint8_t branch = self->draft ? 1 : 2;
if (branch != self->if_9) {
  Row_if_9_leave(self);                     // only if something in it has an `exit` to compute: see below
  Row_if_9_remove(self, true);              // contents last to first; sets if_9 to 0; `nodes` says whether to remove nodes too
  mos_node before = mos_node_after(f, 1);
  if (branch == 1) { … } else { … }         // makes the contents, filled in
  self->if_9 = branch;
} else { … }                                // updates what depends on `dirty`
```

**The `exit` of what leaves** is computed once more right before it goes, because what a handler has just changed may say how. `X_leave(f)`, the member `leave` of the `mos_kind`, sets every slot with an `exit` in the frame again, whether something has changed or not, in the order of the tree: `Row_if_9_leave(self)` for a branch, `mos_each_leave` for a `for`, `mos_frame_leave` for the instance of a component and for what a slot shows. The code above calls it, and `mos_each_update`, `mos_lazy_update` and `mos_slot_change` do so for all that go, before the first of them is removed. A `let` has the value of its function there, not its field, which is as old as the last update. A program that computes no `exit` has none of this.

A value bound by `if let` or a pattern is a cell of its own, because handlers in the branch read it. The remove function of a branch says that `on disappear` of its nodes has to run, after its contents are gone: `if (mos_appeared(&self->wait_12)) mos_ending(f, App_12_disappear);`, because a node that never had a layout gets neither `appear` nor `disappear`. `mos_appear` fills that cell when the node is made.

### `for`

A `mos_each`, a `mos_each_kind` with functions, and a struct `cx` that holds the new list. `make` copies the item into its frame, `set` compares, stores and updates. Items get their list from a variable that is kept during `mos_each_update` when making or updating items can run code of the program with effects:

```c
mos_walk(f, 7);
List_Todo t1 = List_Todo_keep(self->shown);
mos_each_update(&b->for_65, &App_65_each, &(App_65_cx){self, b, t1}, t1->head.count, f, 7);
List_Todo_drop(t1);
```

When the list is the same but items read other cells, `mos_each_changed(&each, dirty, f, pos)` calls `update` of each. Bits of an item's own cells must then differ from those of the frames around it that it reads: the example `rows.c` numbers both together. Without `key`, leave `hash` null and let `same` give true.

`Column(lazy: true)` with a `for` directly in it uses `mos_lazy` and `mos_node_lazy`; only the items that the library asks for exist. An item in which the focus or a press is stays, however far away it is: `X_items` gets a range for the part that is near and one for each of those. `mos_lazy_update` only keeps items that exist, by their keys and wherever they are now, and tells the library with `mos_node_exist` which ones these are. New ones are made when the library asks for them.

### Components in it

The parent sets a property with `X_set_name(child, given)`, which compares, stores and calls `mos_props_changed`, and after all of them calls `mos_frame_update(&child->inst.frame)`. What the use of a component adds to its outermost node (attributes, handlers) is a layer: `mos_node_layer(root, &style)`, and slots with `MOS_AT_SLOT(1, slot)`. Handlers of the use are added after those of the component.

A layer's number is a constant: 1 more than the layers that the component itself puts on its root. **When a component has another root view in each branch** (an `if` or `match` as its root, or an empty box that stands in while a size is unknown), its use passes a function instead, which the component calls with each new root, and which adds the layer, the values of its slots and the handlers. `mos_node_layer` gives the number of the layer, which can then differ from branch to branch. Such a component stores the current root in `f->root`, and needs `at` even when that only returns `MOS_END`. `tests/roots.c` shows all of it.

Events are a table of functions: `static const Row_events App_66_on = {App_66_toggle, NULL};`. Sending is `if (self->on && self->on->toggle) self->on->toggle(self->cx);`. `on` is null after removing, so events of removed components go nowhere. Two-way `bind` is an event that stores.

### View values

`View` is a kind and what it is about. A string is `mos_view_text(given)`; a block in braces is a frame kind that starts with `mos_shown`, and `(mos_view){&App_55_view, mos_frame_keep(f)}`. Show it with a `mos_slot`: `mos_slot_change(&slot, view, f, pos, parent)` borrows the view and does nothing when it is the same. The frame where blocks are written has one `mos_shows`, and calls `mos_shows_changed(&self->shows, dirty)` *first* in `update`. A name that a pattern gives gets its new value later than that, so those are told again where it is set.

### Services, contexts, the window

A service is an instance without nodes, made at first use (`todos_use`), and a `mos_source`. When it is complete, `todos_use` ends with `mos_global_add`: only then it takes its place in the tree, after the services that it uses and before the windows. The checker makes sure that no service needs itself to be made. Where it can't know, as with those that a test gives, `todos_use` notes that it has started, and stops the program with `service.cycle` when it is called again. Its kind has `tell` (some cells may have changed) and `spread` (which really did, after computing). A consumer keeps the frame, has a `mos_link`, and a table that says which of its bits each cell of the source means. Provided values are found with `mos_provided(up, pos, id)`, through `provided` of the kinds above; facts of the window with `mos_around_of`, which gives an owner: `X_drop` ends it with `mos_around_drop`. A service that asks for `window.visible` or `window.active` follows `mos_around_everywhere()` instead, where they are true if they are for any window. A component sets what it provides as a context while its views are updated, behind `mos_walk`, and tells its followers with `mos_source_stale` and `mos_source_changed`. So code reads the old value until then. `tests/views.c` has a context that depends on another.

### Taking away

`mos_frame_remove(f, nodes)` takes a frame away with its contents, and runs no code of the program. What the program does then waits for the next round of `mos_settle`, which begins with `mos_end_removed`: for each frame, in the order of removal, tasks, `on disappear`, `defer`s of `mount`. A frame that never had a layout gets none of the last two. `undress` of a `mos_kind` runs at once: it tells the use of a component that the root which it dressed is gone. Its cells stay until nothing refers to the frame any more. So handlers and tasks that are running may still use `self`, also after they removed it. Only what goes to nodes must stop, because numbers of nodes are used again: `mos_set_…` stands only in `show`, which doesn't run any more, and `focus.to` and `claim` have functions that look (section 11).

**Circles.** A function or view in a cell can keep the frame that has the cell: `state undo = () => {}` … `undo = () => count += 1`. Such frames would never be freed, so the runtime looks for them, if their kinds have a `visit`. Which need one is described at "Circles" in `inst.h`; few programs have any.

## 9. Async functions

One struct with a `mos_task` first, the result, the arguments that are needed after a wait, and the locals that live across one. One function with a `switch` over the state. The caller of `f(x)` gets a `mos_task *`: null when it finished at once, with the result in `out`.

```c
typedef struct load_frame { mos_task task; mos_str result; mos_str url; mos_http_result t1; } load_frame;
static bool load_run(mos_task *task) {
  load_frame *f = (load_frame *)task;
  switch (task->state) {
    case 0:
      mos_wait_start(task, 1);
      mos_wait_for(task, 0, offsetof(load_frame, t1), http_get(f->url));   // `await (a(), b())`: number 1 for the second, in the same state
      if (task->waiting) return false;
      MOS_FALLTHROUGH;
    case 1:
      f->result = …;                        // releases url and t1
  }
  return true;
}
static void load_cancel(mos_task *task);    // releases what lives in `state`; `task->got` says which results have arrived; then runs `defer`s, last first
static const mos_task_kind load_kind = {sizeof(load_frame), offsetof(load_frame, result), sizeof(mos_str), load_run, load_cancel, drop_str};
static mos_task *load(mos_str url, mos_str *out) {
  load_frame f = {.task = {.kind = &load_kind}, .url = mos_str_keep(url)};
  mos_task *call = mos_task_go(&f.task);
  if (!call) *out = f.result;
  return call;
}
```

- The struct moves from the stack to memory at the first real wait. Nothing may point into it, except through `task` in `run`.
- Each block has a function for its end, which runs its `defer`s, last first, with the drops of what was made between them, and goes on with the block around it. `break`, `continue`, `return`, `?` and `cancel` call the one of the innermost block they are in; `tests/flow.c` shows all of them. The value of a `return` is computed before.
- `out` of a call inside `await` is a place in the caller's struct: pass the same place to `mos_wait_for`.
- Arguments can wait too. In `await (a(), b(await c()))`, `a` runs already while `c` is waited for: `mos_wait_inside` puts it aside, and `mos_wait_rest` waits for what is left of the outer `await`. `mosaic/task.h` shows the code. All calls of one `await`, with those in their arguments, have their own bit in `got`.
- Arguments must be kept, because the caller only lends them until the call returns; with a last use they are given.
- An operation never finishes inside the call that started it: `mos_finished` comes later, also when the result is known at once.
- An async function in a component stores `self` without keeping it: its tasks end with the instance. When it is started from an item or a block, or from a function value, it keeps those frames.
- A call from code that doesn't wait is `mos_task_own(inst, call)`: the instance owns the task, and a service owns those of its own functions. When `call` is null, drop the result.
- `spawn f()` as a value is a `mos_handle`, with `mos_handle_wait` to await it.
- `clock.sleep(ms)` is `mos_sleep`. Platform services: `mos_task *op = mos_op_new(&kind); mos_files_read(op, path);` with `MOS_OP_KIND(mos_file_text, drop)`.
- `xs.map_async(change, at_once: n)` is `mos_map_async`, and `first(a, b)` of `std.tasks` is `mos_first`.
- `in_background(work)` is `mos_background_apart(&kind, fn, mark)` where the generator finds that the work can be on another thread: only data and handles of C go in and come out, and it reaches no `image`, no function of Rust and nothing of the window (`mosaic_c/src/background.rs`). `mark` marks what the function has captured (`T_mark`, one block after the other and not inside of each other), and then the library runs it on a thread (`mos_background_start`). One that can call C has lines, as an async function of C has: `mos_mark_calls` gives it one for the handles that it makes, and `mos_mark_foreign` adds that of a handle that it gets. What it prints and its stop are kept until it arrives. `print` is `mos_say` in such programs. The driver compiles the program and the core with `MOS_THREADS`; without it, as with the compiler of Visual C++, this is the same as the next one.
- All other works are `mos_background(&kind, fn)`: a task that waits for a timer without time, and then calls the function value, so it runs in a turn of its own. The value has everything that it reads. In tests it is `mos_test_work(owner, &kind, fn)`, which asks the `TestClock` around the owner how long works take. An `async computed` that only computes has a `mos_late` beside its `mos_run`: `mos_may_go_on` says whether a run that is outdated goes on (`mosaic/work.h`).

**What can't be worked out now** waits: `items[3]` when two items are left, and the views are about to take away what asks for it. Where the value of a `watch`, an input or an argument of an `async computed` could stop the program, `watch` and `fetch` ask `mos_has_value(i, code, &now)`. When it has none they call `mos_put_off(i, start)` and go on. The next round looks again, and `start` runs when nothing else is left to do. For a `watch` that is the same code, which then stops the program; an `async computed` starts, and stops only if it reads the value. A computed cell whose code can stop is out of date until it has a value, so its bit is cleared after the code. `put_off` in `tests/turns.c` shows a `watch`.

**A stop that is caught** (`mos_has_value`, `MOS_ATTEMPT_BEGIN`, `MOS_TRY`) is a `longjmp` over the functions that were running. Its message is freed. What else they had stays until the program ends: lists, texts and function values that they had made, and an owner of what they had kept. Nobody can free it from outside: a function that stops may have stored a computed value or a constant just before, which is in use, and counting an owner leaves no trace. Only works can do it (`mos_own`, section 2), since nothing that they make is known to others before they end. A stop that nobody catches ends the process, also in a test, and `defer`s don't run.

**`watch`** is one function for all of a component, `watch(inst)`. For each, in source order, it compares with the value seen last (exactly, section 3), stores the new one, calls `mos_due(at)`, which stops a program that never settles, and runs the block; true when one ran. Blocks that wait have a `mos_run`: `mos_run_stop` before, `mos_run_go` after the call. The new value is stored before `mos_run_stop`, because `defer`s of the block that is cancelled can change cells. **`async computed`** is the same in `fetch`, with `mos_due_load(at)` and a `told` that stores the result, and also clears the cell for `reload()` before anything else. **`mount`** starts in `mounted`, in source order; with `defer`s in its outermost block it ends with `return mos_rest(task, state);`, and they run in `cancel`. **`on appear`** is `mos_appear`, when the node is made. **`self.width`** needs `mos_node_watch_size(root, self, width, height)`, which says what of the two the component uses, and `resized`; until then the size is unknown, and what depends on it doesn't exist. **`self.hovered`**, `self.pressed` and `self.focused` are fields like a `state`. They need `mos_node_watch_state(root, self, wants, holds)` for each new root view, and `states`, which sets those that are different. `holds` is what the fields say: with the first root nothing, and later what the last one had.

## 10. JSON

`json.encode` and `decode` need `T_write` and `T_read` for each type in it, made from the parts in `json.h`; `examples/todo.c` has both for a struct with a default value, `tests/json.c` for enums, tuples, maps and types that contain themselves. There is no table of types at run time.

```c
mos_writer w;
mos_json_begin(&w, pretty), Todo_write(&w, &todo);
mos_str text = mos_json_text(&w);

mos_reader r;
bool ok = mos_json_start(&r, text) && List_Todo_read(&r, &todos); // the whole text is checked first
mos_json_stop(&r);                                                // without ok, r.error is the caller's
```

The error to give is the first one in the order of the text, so a struct is read by a loop over the fields as they stand there: `mos_json_fields`, and a `switch` on what `mos_json_field` gives. Then the ones that are missing get their default or `mos_json_no_field`. `T_read` that gives false leaves nothing to release. Collections have `MOS_JSON_LIST`, `MOS_JSON_SET` and `MOS_JSON_MAP`. A struct with a `Rest` has a loop over all entries, with `mos_json_fields_and_rest` and `mos_json_entry`, and the map of the rest has `MOS_JSON_REST`. Writing stops the program when more than 1000 brackets are inside each other, and reading refuses such a text.

## 11. Styles and nodes

A `mos_style` is static data: properties in order of their number, then rules with conditions. Values are constants, tokens of the theme, or slots. `mos_node_new` takes a pointer to it; there is nothing to do at the start of the program. A property that changes gets a slot, set in `X_show` with `mos_set_…`; when it only switches between tokens, `mos_set_token` keeps following the theme. When it depends on an interaction or a width, it is a rule and needs no code. Setting what is already there does nothing, so generated code only tests `dirty`.

Handlers are tables: `static const mos_handler Row_12_on[] = {{MOS_ON_CLICK, Row_12_click}};` and `mos_node_on(node, Row_12_on, 1, cx)`, where `cx` is the innermost frame whose variables they read. `block.self` of an item is the frame around it. They give true, except key handlers, whose result says whether the key was used.

Themes are lists of token values. A theme that is computed is computed by the compiler. Tokens that no style and no code uses are left out, and the rest numbered. `theme` in a view is `mos_node_theme`. A transition without a motion of its own takes that of `mos_app.enter_motion` or `exit_motion`. `surface_token` and `settle_token` there name `color.surface`, which fills the window behind everything, and `motion.settle`. `color_token`, `font_token` and `focus_token` name `color.text`, `font.body` and `color.focus`, for everything in a window that says nothing else. All of them are the number of the token plus 1, so that 0 is none.

`draw` and `layout` are functions given to `mos_node_draw` and `mos_node_arrange` once; `mos_node_redraw` and `mos_node_rearrange` in `X_show` when a cell changed that they read. A gesture (`use`) is an instance without nodes: its handlers are put on the node with the gesture as `cx`, `claim()` is `mos_claim(&self->inst)`, and its own state is only reset after a `pointer_cancel` when `mos_has_press` says no. `focus.to(id)` is `mos_focus_in(&self->inst, id)`. It finds only views that belong to this instance, so in a program with it, `mos_node_named(node, self)` follows after making a node that may have an `id`, and after the use of a component whose root view may have one. Both do nothing after removing.

`pixel` of a `draw` becomes a constant `mos_shader`: the texts for graphics cards, and the same function in C, whose text comes from `mosaic_shader` too. The `paint` of such a drawing gathers what the function reads as `float`s, whole numbers and colors as two halves, and calls `mos_canvas_pixels`. The function only gets these numbers and a `mos_sight`, never the instance, because the library calls it after `paint` and on several threads. It doesn't call `mos_stop_…` but says where it stopped.

Code that reads a token, not a style, depends on the theme: it needs the cell `MOS_AROUND_THEME` of `mos_around_of`.

## 12. The program

`mos_app` describes it: files, constants, themes, windows; `main` returns `mos_main(&app, argc, argv)`. The library calls `open` of the first window. All calls into the program are turns: the library calls a handler, then `mos_settle`, lays out, calls `mos_resized` for sizes that changed, and `mos_mounted`. Before the events of the pointer, a press or the focus it calls `mos_state_changed` for the components that ask about their root views. `mosaic.h` says when each is due, and `fake_layout` in `tests/fake_scene.c` is a complete example.

- **Turns don't nest.** Whatever happens while the program runs (an event caused by `focus.to`, a size, a result that is there at once) waits until the turn is over. `mos_settle` inside a turn does nothing, and stops the program in builds with `MOS_COUNT_BLOCKS`.
- An event goes to the nodes that were under it when it came, each handler in a turn of its own. A node that was removed in between gets nothing.
- `mos_finished`, `mos_mounted`, `mos_wake` and `mos_window_closed` are whole turns, without a `mos_settle` after them. `mos_end` is one for each window that is left and one for all services, which are removed from the last to the first.
- `mos_stack_end` is the address where `MOS_CHECK_DEPTH` stops the program: the library sets it in `main`, with room left for itself. For WebAssembly it comes from `__stack_low`, and the linker needs `--stack-first`: otherwise recursion that is too deep writes over the program's data before anything notices.

The library must provide everything declared in `mosaic.h` above "What the library calls in the program", and allocate what programs free with `mos_alloc(size)`: a string of n bytes has exactly `mos_str_size(n)`, which has room for one byte more, a list `sizeof(mos_list) + room * size`.

## 13. What things cost

`bench/` measures this. In short:

- An overflow or index check is one compare and one branch that is never taken. When list pointers are taken out of loops, most parts of `compute.mos` take 0.9 to 1.2 times as long as handwritten C without checks; the next two points are about the exceptions. The average is the same as that of Rust with checks.
- What remains is a value that one step of a loop writes to a list and the next one reads back, as in `distance`: every check is another way out of the loop, and GCC then stops keeping such values in registers (twice the time; Clang 1.2 to 1.5 times). Only leaving out *all* checks of the loop changes that. So proving ranges pays off when it gets rid of the last check in a loop, and hardly before.
- A program that builds many small boxes after others were freed in another order gets them scattered over memory: `tree` takes 1.1 times as long as C alone, and 1.7 times after the other parts.
- Keeping and dropping is one load, one compare and one store each; a block is one `mos_alloc`, which takes blocks up to 256 bytes from lists of free ones by size.
- A frame is one allocation. An update is one function call with bit tests for each frame that changed; frames that didn't change cost nothing. An unchanged item of a `for` costs one comparison of its value.
- JSON takes 19 instructions for each byte to write and 50 to read when texts are a few characters long, and 7 and 14 when they are long.
- `clang -O2` compiles about 4,000 generated lines a second, `tcc` 250,000. `MOS_LIST` as a macro and as a header that is included for each type make the same code; the macro compiles faster.

## 14. Kernels

`lanes.h` is included only by files that have a kernel. `Lanes<T>` is `mos_lanes16_i32` and so on: 16 values, whatever the registers hold, with a function for each operation of `std/core/simd.mos`, such as `mos_lanes16_saturating_add_u8(x, y)`. Clang and GCC get vectors and know the best instruction; other compilers get loops over 16 values.

```c
MOS_LANES mos_lanes16_u8 f_add_light_simd(mos_lanes16_u8 a, mos_lanes16_u8 b) { return mos_lanes16_saturating_add_u8(a, b); }
```

- A function on lanes is always inline (`MOS_LANES`). It is written a second time for 32 lanes and AVX2, with `mos_lanes32_` and `MOS_WIDE_LANES`, inside of `#if defined(MOS_WIDE)`.
- `Kernel.over(…)` is a loop on 32 lanes where `mos_has_avx2()` says yes, else on 16, and then the reference function for what is left at the end. `mos_stop_counts` stops the program when lists aren't equally long.
- `MOS_NARROW` leaves AVX2 out, and `MOS_NO_BUILTINS` the vectors too. Tests use both.

## 15. Foreign libraries

`foreign.h` has what crosses the border.

**C.** A library gets a C file of its own, which includes its header, so that its names can't clash with those of the program. That file has a small function for each foreign one with types that need no header, and the program declares these. Before the call `mos_foreign_text` checks for zeros in a text and writes one after its end, for which `mos_str_size` always leaves room. After the call `mos_foreign_string` copies and checks what came back. `mos_stop_result` says what is wrong.

**Handles** are `mos_foreign`: a counted block with the pointer. It is closed when the last owner is gone, when the program closes it itself (`mos_foreign_take`), or at the end of the program, the newest first: `mos_end` calls `mos_foreign_end`.

**Rust, Swift and JavaScript** get their arguments packed, one after the other in a block of bytes, and give a `mos_answer` with the packed result or a message:

```c
mos_pack args, *p = &args;
mos_pack_start(p);
mos_pack_str(p, text);
mos_answer answer = {0};
mos_rust0_decode(args.at, args.count, &answer);   // or mos_js_call(&mos_js0_parse, args.at, args.count, &answer)
mos_pack_end(p);
mos_unpack given = mos_answer_given(&answer, "decode", "Bitmap", at), *u = &given;   // stops unless there is a result
if (!Bitmap_unpack(u, &result)) mos_stop_result("decode", "a value", "Bitmap", at);
mos_answer_end(&answer);
```

`rust/border.rs` is the other side for Rust, and `swift/border.swift` for Swift. A function in Swift that ends the program with a signal is a stop: `mos_swift_calls` says before the call which one it is, and `mos_swift_waits` counts the async ones. For JavaScript, whoever brings an engine provides `mos_js_call`, `mos_js_start` and `mos_js_release`; the signature in `mos_js_function` says which types the bytes are.

**Async functions.** Functions in C and Rust are ordinary ones that run on another thread, and one waits there for those in Swift. Everything that such a call needs is in a block of its own, which starts with a `mos_foreign_call`, and so with a `mos_work` of `mosaic.h`:

```c
static void take_run(mos_work *work) {   // on another thread: it touches only the block, and counts no owners
  take_call *c = (take_call *)work;
  c->given = take(c->s_c);
}
static void take_done(mos_work *work, mos_op *op) {   // on the thread of the program, later. `op` is null when nobody waits any more
  take_call *c = (take_call *)work;
  int32_t given = c->given;
  mos_foreign_drop(c->s);
  mos_foreign_call_free(&c->call);
  if (op) mos_finished(op, &given);
}
static mos_task *store_take(mos_foreign s, mos_at at) {
  take_call *c = (take_call *)mos_foreign_call_new(sizeof *c, take_run, take_done, at);
  c->s = s;
  mos_foreign_keep(c->s);
  c->s_c = (Store *)mos_foreign_lend(c->s, &c->call, at);   // the call gets the number of the handle
  return mos_foreign_call_start(&c->call, &int_op_kind);
}
```

Calls with the same handle run one after the other. A function that isn't async, and the end of a handle, wait for them in `mos_foreign_get`. A text that a library gives is copied on its thread, because the library may change it as soon as something else runs. When nobody waits any more, `done` closes the handles that came and checks nothing. In JavaScript the function starts at once in `mos_js_start`, and the engine calls `done` when the promise has a value.

If a handle of the call, or one above it, has a function for `cancel:` (`mos_foreign_with`), the call knows it from `mos_foreign_lend` on. `mos_op_dropped` calls it on the thread of the program while `run` goes on, under the lock that also ends calls. If `run` hasn't begun, it never does: `done` finds the block as it was at the start, so what the function gives has to be zero there.

**What C keeps.** `mos_foreign_hold_str`, `_list` and `_callback` make a handle one more owner of a value. It lets go after it was closed.

**Function values** go to Rust and JavaScript as a `mos_callback *`. The library can keep it, call it on every thread with packed arguments, and must end it. During the call that it was given to and on the thread of the program, it runs at once. Otherwise `mos_work_post` brings the arguments to the program, and it runs in a turn of its own; then it can't give a result, and the program stops with `extern.callback` if it should. `T_called` takes the arguments out of their bytes, checks them, and calls the function.

C gets a function that is made in the file for its library, which has the parameters that the header wants, and a number as the `void *`: `mos_callback_for_c` and `mos_callback_number`. That function lists its arguments as `mos_from_c` and calls `mos_callback_from_c`. During the call, and on the thread of the program, the function value runs at once. Otherwise the arguments are packed, and it runs in a turn of its own. The number of one that is gone is found nowhere: then nothing happens if C has kept it, and otherwise the program stops. `mos_callback_over` ends the call. If other threads have called something meanwhile, it waits for their news first.

## 16. Tests and libraries

**`test` blocks.** With `MOS_TESTS` the program has a table of tests instead of windows. `mosaic/test.h` and `src/test.c` run them, and the library built with the feature `test` finds nodes, presses, types and moves the time. Generated code only fills the table.

**Libraries.** With `MOS_LIBRARY` there is no `main`. `mosaic/library.h` has what generated code needs for a component that C holds, a `mos_guest`: a bit for each property that was set, a bit for each that is still needed, and functions that make, update and drop its frame. `mos_guests_do` does what waits, before anything else happens. `mosaic/view.h` is copied into the header of each library, so it includes nothing of the core. `tests/library/use.c` of the generator uses all of it.

## 17. Not here

- An engine for JavaScript.
- Text that isn't ASCII in `upper`, `lower`, `graphemes` and `is_letter`, colors as people see them, and everything of the scene and platform: the library provides them. `tests/fake_scene.c` has simple ones that aren't right for all languages.
