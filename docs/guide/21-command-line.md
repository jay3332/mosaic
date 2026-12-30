# 21 The command line

Not every program needs a window. A tool that counts, renames or converts gets a few words, reads a file or a pipe, writes lines and ends.

## A function instead of a window

`mosaic new greet --template tool` makes a package for one, with options, a question and tests. The smallest is this:

```mosaic
import std.cli.{cli}

app Count {
  run = main
}

async func main(args: List<string>) -> int needs { cli } {
  var count = 0
  while await cli.line() != none { count += 1 }
  cli.print("$count")
  return 0
}
```

`run` names the function that is the whole program. It gets the words after the name of the program, and what it gives is the exit code: 0 when everything went well, and another number up to 255 when not. Everything after `--` is for your program:

```sh
ls | mosaic run src/main.mos
mosaic run src/main.mos -- --most 5
```

`mosaic build` makes one small file for the system that you are on. It needs nothing else, and is started like any other command.

## Words with a meaning

Nobody wants to take `--most 5` apart by hand. Write down as a struct what your program wants to know, and `cli.parse` reads it:

```mosaic
import std.cli.{TestCli, cli}

app Names {
  run = main
}

/// Lists what is in a folder.
struct Options {
  /// The folder to look in
  folder: string
  /// How many names at most
  most: int = 100
  /// Also what begins with a dot
  hidden: bool = false
}

async func main(args: List<string>) -> int needs { cli, files } {
  let options = match cli.parse<Options>(args) {
    case ok(options) => options
    case error(code) => return code
  }
  let names = match await files.entries(options.folder) {
    case ok(all) => all.map(file => file.name)
    case error(problem) {
      cli.complain("${options.folder}: ${problem.message}")
      return 1
    }
  }
  let shown = names.filter(name => options.hidden || !name.starts_with("."))
  for name in shown.take(options.most) { cli.print(name) }
  return 0
}

test "a mistake" with { cli: TestCli() } {
  expect await main([".", "--mots", "5"]) == 2
  expect cli.complaints.contains("Is it `--most`?")
}
```

- A field without a default has to be there, in its place: `names photos`.
- A field with a default is an option: `--most 5` or `--most=5`. A `bool` is on with `--hidden` alone, and off with `--no-hidden`.
- A list takes several words, and a field like `string?` can be missing. `--` alone says that no more options come.

Your comments are the help:

```text
$ names --help
Lists what is in a folder.

Usage: names [options] <folder>

Arguments:
  <folder>  The folder to look in

Options:
  --most <number>  How many names at most (100 without it)
  --hidden         Also what begins with a dot
  --help           Shows this help
```

If somebody writes something wrong, `cli.parse` has already said so, with the nearest name that exists. Then you only give the code back that it gives you: 2 after a mistake, and 0 after `--help`.

**Several commands in one**, as `git add` and `git commit`, are an enum whose cases have values. [`later.mos`](../../examples/command_line/later.mos) is a list of things to do with `add`, `list` and `done`.

## Lines in and out

| | |
|---|---|
| `cli.print(text)`, `cli.write(text)` | To the output, with and without a line break |
| `cli.complain(text)` | For mistakes, and all that isn't the result. It stays visible when the output goes into a file |
| `await cli.line()` | The next line of the input, or `none` at the end |
| `await cli.input()` | All that is left of it |
| `cli.styled(text, .red, bold: true)` | In a color, but only where somebody sees it: not in a file or a pipe |
| `cli.is_terminal`, `cli.is_typed` | Whether the output goes to a person, and whether the input comes from one |

`print` without `cli` is for you while you look for a mistake. It writes beside the output, so that it doesn't get into the result.

Paths for `files` begin in the folder in which the program was started. `files.read` also takes what a shell gives in place of a file, as in `names <(sort a.txt)`.

## Ask with a view

A program can show a component between two of its lines, and wait for an answer:

```mosaic src/pick.mos
import std.cli.{cli}

component Picker {
  property names: List<string>
  event choose(name: string)
  Column(focus_group: .vertical) {
    for name in names { Button(name, on click => choose(name)) }
  }
}

export async func pick(names: List<string>) -> string? needs { cli } =
  await cli.show<string>(answer => Picker(names, on choose(name) => answer(name)))
```

It takes as many lines as it needs, not the whole window, and stays there when the answer has come. If somebody presses Escape, the result is `none`. It is the same in a script that runs at night, where nobody can be asked, so say what happens then.

A view that only shows something has no answer, so `cli.show` gets no type for one:

```mosaic src/report.mos
import std.cli.{cli}

component Report {
  property lines: List<string>
  event done()
  Column {
    for line in lines { Text(line) }
    Button("Close", on click => done())
  }
}

export async func report(lines: List<string>) needs { cli } {
  if await cli.show(close => Report(lines, on done => close())) { return }
  for line in lines { cli.print(line) }
}
```

It stays until it calls `close()` or somebody presses Escape. The result is `false` where there is nobody to show it to.

The view doesn't get into the result: in `cd "$(pick)"`, the list is in the terminal and only the name goes to `cd`. [`pick.mos`](../../examples/command_line/pick.mos) picks one of the lines that it reads.

In a test, `render CliView()` is what is shown at the moment. `TestCli(at_terminal: true)` is a command line where somebody can answer:

```mosaic src/pick_test.mos
import pick.{pick}
import std.cli.{CliView, TestCli, cli}

test "the second one" with { cli: TestCli(at_terminal: true) } {
  let view = render CliView()
  let name = spawn pick(["Ada", "Bob"])
  view.find(.button, "Bob").click()
  expect await name == "Bob"
}
```

## The end

When `main` is done, the program ends, also if tasks are still running. If somebody presses Ctrl+C, everything with a `defer` still runs, for at most a second. The same happens when nobody reads the output any more, as in `names . | head -1`.

## Try it

A test gives the program a command line of its own, as above. `TestCli(reads: "a\nb\n")` has an input. `cli.written` and `cli.complaints` are what came out.

[`tally.mos`](../../examples/command_line/tally.mos) counts how often each line comes. Try `mosaic test` on it, and then change something.

---

[A finished app](20-finished-app.md) · [Contents](README.md)
