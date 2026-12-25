# mosaic_locale

Numbers, dates, plural and lists as people write them in their language: 118 languages with 259 regions, from Unicode's CLDR 48. The same text on every
system, because nothing is asked of it.

```rust
// While the program is built, with the feature `data`: only the languages, and of their tables only what the functions read that it calls.
let packed = data::packed(&["en", "de", "zh-Hant"], &["date_text", "unit_text"], &["km"]);

// In the program. The tag of the locale comes with every call, and the last ones stay ready.
let languages = Languages::new(rules, tables);
let tag = languages.choose(&["gsw-CH", "en"]);           // de-CH
languages.date_text(2026, 12, 24, 2, &tag);              // 24. Dezember 2026

// One locale by itself, with everything that a table can say.
let locale = languages.locale(&tag);
locale.number("1234.5");                                 // 1'234.5
locale.dates(first, last, DateStyle::Medium);            // 24.–26.12.2026
locale.ago(-260_000, then, now, Width::Long);            // vor 3 Tagen
locale.form("5");                                        // Form::Other
```

[`docs/design/languages.md`](../../docs/design/languages.md) says what programs see of it, and why there are tables of our own.

| Module | Has |
| --- | --- |
| `program` | `Languages`: those of a program, with a method for each function of the standard library |
| `choose` | Which of a program's languages somebody gets, and with which region |
| `plural` | The form of a text for a number (`one`, `few`, …) or a place (1st, 2nd) |
| `number` | Numbers, percent, prices, short numbers (1.2M), and reading what people type |
| `date` | Dates in eleven styles, times, both together, from one to another, names of days and months |
| `words` | "3 days ago", durations, units, lists |
| `region` | The first day of the week, the weekend, whether hours go to 24 |
| `data` | The tables of all languages, and making those of a program. Only with the feature `data`, for tools |
| `files` | Files with translations: reading, checking, comparing and changing them. Only with the feature `files`, for the checker and tools |

[`locale.js`](../mosaic_js/runtime/src/locale.js) of the runtime for browsers has the same functions, over the same tables. A program gets those that it calls. This
is what `cargo test -p mosaic_js --test locale -- --ignored --nocapture` prints for whole scripts with choosing the language, in bytes after compression:

| | English | and German | 20 languages |
| --- | ---: | ---: | ---: |
| Nothing for people | 61 | 61 | 61 |
| `n.text()` | 1,930 | 1,968 | 2,576 |
| `n.unit(.kilometer)` | 2,389 | 2,441 | 3,445 |
| `date.text()` | 2,690 | 2,903 | 6,550 |
| `price.money("EUR")` | 3,112 | 3,179 | 4,784 |
| Numbers, dates and times | 3,234 | 3,435 | 7,495 |

A native program gets them the same way. This is how much larger `examples/hello.c` of the core becomes, stripped, on Linux for x86-64 with the library of
`crates/mosaic_rt/tools/build.py --optimize size --features desktop,x11,wayland,accessibility` and the command in the README of `mosaic_rt` (clang 18). The
program has 1,372 kB:

| | English | and German | 20 languages |
| --- | ---: | ---: | ---: |
| `n.text()` | 21 kB | 21 kB | 22 kB |
| `date.text()` | 22 kB | 23 kB | 33 kB |
| Both | 25 kB | 26 kB | 36 kB |
| Numbers, dates, times, "3 days ago", prices, units and lists | 42 kB | 43 kB | 79 kB |

About 9 kB of it are for finding the language and the region of somebody.

**Numbers come in as decimal text**, because the caller has it already, and so there is no doubt about rounding. `fixed` makes it from a `float`.

## Files with translations

With the feature `files`, the crate reads `languages/de.toml`. The texts of the program come from the checker, and nothing here knows the language Mosaic.

```rust
let (german, mistakes) = File::read("de", file, text, &texts);
let state = compare(&texts, &german, &all);              // what is missing or not used
let said = translation(&all, "de-AT", &used);            // from de-AT.toml, then from de.toml
let changed = set(text, &[New { scope: None, text: message, said: Said::Text(Message::read("Sichern")?) }]);
```

`set` and `remove` change only the lines that they are about. Comments, order, spaces and line breaks of the rest stay, and the result is read again before it is
given to anybody. A file with 5,000 texts and 646 kB is read in 29 ms and compared in 12 ms; adding all of them takes 76 ms, and removing half 85 ms. If all 5,000
have changed, finding the old text that is nearest to each takes 0.4 s. (`cargo test --release -p mosaic_locale large_files -- --ignored --nocapture`, the same machine.)

## Sizes and speed

What a program gets for a language with all its regions, in bytes:

| | Plural | Plural, numbers, dates, times | Everything but units |
| --- | ---: | ---: | ---: |
| Japanese | 0 | 418 | 1,707 |
| German | 24 | 614 | 2,258 |
| French | 114 | 808 | 3,603 |
| Russian | 114 | 1,002 | 4,458 |
| Arabic | 124 | 2,513 | 8,442 |
| English, with 115 regions | 369 | 2,159 | 10,154 |

With brotli, English with everything is 2,406 bytes and German 875. The crate itself, with all languages, has 0.6 MB of text, which only the `mosaic` command
contains.

Reading a table takes 4 to 6 µs, a number 40 ns, a date 110 to 160 ns, a price 170 to 260 ns, and choosing a language 7 µs. In Node, reading English takes 24 µs
and a date 0.5 µs, while a new `Intl.DateTimeFormat` takes 38 µs. (`cargo run --release --example speed`, Linux, 4 cores of a Xeon at
2.1 GHz, and nothing else running.)

## Tests

- `tests/icu.rs` compares 119,000 texts of all languages and regions with ICU 78.3, which Node 22 and 24 have inside. 1,642 differ, each for a reason that
  is written there. It does nothing if Node has another ICU.
- `tests/web.rs` compares the functions for browsers with the crate: 468,000 texts, and 12,600 answers about which language somebody gets and about days,
  times and numbers that nobody should ask for.

`MOSAIC_NODE` names the Node to take. `MOSAIC_LOCALE_DIFFERENCES` names a file for the differences.

## The table of a language

Text, one line for each part: a letter, then its fields with `|` between. In a field, forms of plural have `~` between, in the order zero, one, two, few, many,
other, without those that the language doesn't have. If all are the same, there is one. In patterns, `#` is the number or the first text, and `@` the second.

```
po:i=1&v=0
n,|.|-|%||||# %
ddd.MM.yy|dd.MM.y|d. MMMM y|…
@CH
n0=.
n1='
@LI<CH
cEUR=EUR
```

After the language come the regions. `@CH` begins one, or several that are the same, and `<` says which region it follows. `n0=.` puts another field in a part,
`n=…` replaces the part, and `cEUR=…` replaces what has a name. A region that isn't there gets `001`, the world, if the language has that.

| Letter | Fields |
| --- | --- |
| `p` `o` | Rules for plural, for numbers and for places. `o:i=1&v=0;f:n%10=2..4,9` is `one` for a whole 1, else `few` if … . `/` is "or" |
| `n` | Decimal mark, mark between thousands, minus, percent, the digit 0, `2` if groups have two digits after the first, how many digits must stand before the first mark, pattern for percent |
| `$` | Pattern for prices, the same for currencies in letters, and the first, second and sixth field of `n` where prices differ |
| `c` | Signs of currencies, without a mark behind the code: `EUR€`. With a `#`, the pattern for this currency |
| `k` | Short numbers from 1,000 to 100 trillion: how many digits stand before the point, and the pattern. Nothing: as the one before, with one digit more. `-`: no short one |
| `m` `s` | Months, whole and short. `M` `S` where they stand alone, if that differs |
| `w` `x` `y` | Days from Monday, whole, short, one letter. `W` `X` where they stand alone |
| `d` | Patterns of the eleven styles, then those that join a date and a time in the first four |
| `t` | `h` for 12 hours or `H`, patterns for 12 hours without and with seconds, the same for 24 hours, AM, PM, parts of the day with the hour when each begins |
| `r` | What stands between two dates, then patterns for each style with other days, other months, other years |
| `R` | Patterns for two times: AM and PM, both the same, 24 hours |
| `f` | First day of the week, first and last day of the weekend, as numbers from Monday, 0. Other regions are in `data/shared.txt` |
| `a` `A` | "now", the day before yesterday to the day after tomorrow, then minutes, hours, days, weeks, months, years ago and ahead. `A` is short |
| `l` | What joins two things, the first two, others, and the last two of a list, with "and", then with "or" |
| `h` `H` `J` | The same for durations, then days, hours, minutes, seconds, milliseconds: long, short, narrow |
| `u` `U` | Units by name, short and long: `km=# km` |

## New data

`tools/cldr.py` makes the files in `data/`, and says how. It stops at everything that the functions can't do. After that, `tests/icu.rs`
needs a Node with the same CLDR. Data and rules are Unicode's, under the license in [`data/LICENSE-UNICODE`](data/LICENSE-UNICODE).

Haitian isn't there: where CLDR has nothing for it, it has French.
