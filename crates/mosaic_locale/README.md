# mosaic_locale

Numbers, dates, plural and lists as people write them in their language: 118 languages with 259 regions, from Unicode's CLDR 48. The same text on every
system, because nothing is asked of it.

```rust
// While the program is built, with the feature `data`: only the languages and the parts that it uses.
let table = data::pack("de", &[Use::Plural, Use::Numbers, Use::Dates, Use::Ago]);
let rules = data::rules(&["en", "de", "zh-Hant"]);

// In the program.
let choice = choose(&rules, &["en", "de", "zh-Hant"], &["gsw-CH", "en"]);   // index 1, tag "de-CH"
let locale = Locale::new(table, &choice.tag);
locale.number("1234.5");                              // 1'234.5
locale.date(day, DateStyle::Long);                    // 24. Dezember 2026
locale.dates(first, last, DateStyle::Medium);         // 24.–26.12.2026
locale.ago(-260_000, then, now, Width::Long);         // vor 3 Tagen
locale.form("5");                                     // Form::Other
```

[`docs/design/languages.md`](../../docs/design/languages.md) says what programs see of it, and why there are tables of our own.

| Module | Has |
| --- | --- |
| `choose` | Which of a program's languages somebody gets, and with which region |
| `plural` | The form of a text for a number (`one`, `few`, …) or a place (1st, 2nd) |
| `number` | Numbers, percent, prices, short numbers (1.2M), and reading what people type |
| `date` | Dates in eleven styles, times, both together, from one to another, names of days and months |
| `words` | "3 days ago", durations, units, lists |
| `region` | The first day of the week, the weekend, whether hours go to 24 |
| `data` | The tables of all languages, and making those of a program. Only with the feature `data`, for tools |

`web/locale.js` has the same functions for browsers, over the same tables. Each stands alone: number, date and time are 3.5 kB of JavaScript, 1.7 kB
compressed, and everything is 10.3 kB, 4.6 kB compressed.

**Numbers come in as decimal text**, because the caller has it already, and so there is no doubt about rounding. `fixed` makes it from a `float`.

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
- `tests/web.rs` compares `web/locale.js` with the crate: 457,000 texts.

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

`tools/cldr.py` makes the files in `data/` and `web/shared.js`, and says how. It stops at everything that the functions can't do. After that, `tests/icu.rs`
needs a Node with the same CLDR. Data and rules are Unicode's, under the license in [`data/LICENSE-UNICODE`](data/LICENSE-UNICODE).

Haitian isn't there: where CLDR has nothing for it, it has French.
