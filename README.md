# `database`

Tables in a file, for programs in [Mosaic](https://github.com/jay3332/mosaic). It is SQLite with an interface of a few functions: questions are SQL, values never become a part of the text, and rows are structs. Questions run beside the views, so the window goes on, and a question that nobody waits for any more ends.

    mosaic add github.com/jay3332/mosaic-database

```mosaic
import database.{Database, database, values}
import std.ui.{TextField}

struct Note { id: int64, title: string }

app Notes {
  provide database =
    Database("notes.db", steps: ["create table note (id integer primary key, title text not null)"])
  window Main(title: "Notes") { NoteList() }
}

component NoteList {
  consume database
  state title = ""
  async computed notes = database.rows<Note>("select id, title from note order by id")
  watch database.changes["note"] { notes.reload() }

  Column {
    TextField(
      label: "New note",
      value: bind title,
      on submit {
        if await database.run("insert into note (title) values (?)", values(title)) is .ok { title = "" }
      },
    )
    for note in notes.value ?? [] key note.id { Text(note.title) }
  }
}
```

It works in programs for Linux, macOS and Windows. `mosaic build` needs a C compiler and compiles SQLite once. `mosaic run` can't run C: it shows the views, and stops at the first question. Pages have no `Database`, and nobody has tried phones yet.

## What there is

| | |
| --- | --- |
| `Database(path, steps:)` | The database in a file, or in memory without a `path`. `steps` is the SQL that makes the tables. Those that the file hasn't seen run when it is opened |
| `database.rows<Note>(sql, values)` | All rows as structs. A column goes into the field with its name |
| `database.first<Note>(sql, values)` | The first row, or `none` |
| `database.column<int>(sql, values)` | The first column of all rows |
| `database.run(sql, values)` | Writes. Gives the number of `rows` and the `id` of the last new one |
| `database.all_or_none<T>(async (work) => …)` | Several statements, of which all are kept or none. `work` has the same four functions |
| `database.changes["note"]` | How often a table has changed |
| `values(…)` | One value, a tuple for several `?`, or a struct for `:title` |
| `Blob` | Bytes in a value or a row |
| `DatabaseError` | `.refused`, `.busy`, `.newer`, `.wrong` and `.failed`, each with a `message` |
| `TestDatabase()` | For tests: `answer`, `fail`, `change`, and what was `asked` |

- **Another form of the tables** is a new step at the end: `"alter table note add column due text"`. A step that people have never changes. All new steps run, or none.
- **Never put values into the text.** `"… where title = '$title'"` lets whoever writes the title write SQL. `?` with `values(title)` doesn't.
- **`rows`, `first` and `column` only read**, because they end when nobody waits for them. For `insert … returning id` there is `work.column` in `all_or_none`.
- **In `all_or_none`, use `work`** and not `database`: that would wait for its own end, and gives `.busy` after five seconds. Everybody else waits meanwhile, so don't wait for the network in it.
- **Types.** A column that is declared as `boolean` is a `bool`, and one declared as `json` a list or a struct. `exists (…)` is 0 or 1. Dates and cases of enums are text as in JSON, so they are sorted as text.
- **Each place needs a value.** `:titel` with a struct that has `title` is `.wrong`, says so, and writes nothing. A field that is `none` is `null`. Fields that the SQL doesn't name are no mistake: `"update note set title = :title where id = :id"` takes a whole `note`. So a field that somebody forgets in an `insert` isn't noticed. With a tuple or a map, the number and the names have to be the same.
- **Foreign keys count**, and `"text"` in double quotes is a column and never a text.
- **Any of several values** are a list in a struct: `where id in (select value from json_each(:ids))`.
- **Long lists.** The rows of a question come at once, so write `limit`.

Why it is as it is stands in [the design](https://github.com/jay3332/mosaic/blob/main/docs/design/database.md).

## Tests

A test of a program gets a `TestDatabase`, which gives what the test says:

```mosaic
test "a note is on the list" {
  let database = TestDatabase()
  database.answer("from note", [Note(1, "Milk")])
  let view = render NoteList() with { database }
  expect view.text.contains("Milk")
}
```

[`examples/notes`](examples/notes) is a list with a search in the texts (FTS5), and its tests. `mosaic test` tests the package without SQLite, and `sh native/try.sh` builds [a program](native) that tests it with SQLite and ends with 1 if something is wrong.

## Licenses

The package has the [MIT license](LICENSE).

**SQLite is in the public domain**: nobody has to ask for it, pay for it or name it ([its authors say so](https://sqlite.org/copyright.html)). `sqlite/` has two files of version 3.55.0, unchanged from [`sqlite-autoconf-3550000.tar.gz`](https://sqlite.org/2026/sqlite-autoconf-3550000.tar.gz). The SHA3-256 of that archive is the one on [the page of SQLite](https://sqlite.org/download.html), `21ba795069fe2197759d1622c281c299e1953c6640c327bc5604e2b0a8367a27`. The SHA-256 of the files:

    d16663a4682aed21b2e595c68d94758b94c1efba655636093cf18f12b4c1df5a  sqlite3.c
    40f64c4288bb9ec835d5f8926bfcbb610e715af625d4041a4d82beaaa3945ed6  sqlite3.h
