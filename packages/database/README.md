# `database`

Tables in a file, in Mosaic. It is SQLite with an interface of a few functions: questions are SQL, values never become a part of the text, and rows are structs. Questions run beside the views, so the window goes on, and a question that nobody waits for any more ends.

Why it is as it is stands in [the design](../../docs/design/database.md), and what was tried in [the report](../../docs/work/local/database.md).

```mosaic
import database.{Database, DatabaseError, TestDatabase, database, values}

struct Note { id: int64, title: string, done: bool }

service notes {
  consume database

  async computed all = open()
  watch database.changes["note"] { all.reload() }

  async func open() -> Result<List<Note>, DatabaseError> =
    await database.rows("select id, title, done from note where not done order by title")

  async func add(title: string) -> Result<void, DatabaseError> {
    await database.run("insert into note (title) values (?)", values(title))?
    return .ok
  }
}

component NoteList {
  consume notes
  Column {
    match notes.all {
      case loading => Text("One moment")
      case ready(all) => for note in all key note.id { Text(note.title) }
      case failed(why) => Text(why.message)
    }
  }
}

app Notes {
  provide database = Database("notes.db", steps: [
    "create table note (id integer primary key, title text not null, done boolean not null default false)",
  ])
  window Main(title: "Notes") { NoteList() }
}

test "an open note is on the list" {
  let database = TestDatabase()
  database.answer("from note", [Note(1, "Milk", done: false)])
  let view = render NoteList() with { database }
  expect view.text.contains("Milk")
}
```

In `mosaic.toml` it is a folder for now: `database = { path = "…/packages/database" }`. `mosaic build` needs a C compiler and compiles SQLite once. `mosaic run` can't run C: it shows the views, and stops at the first question. Pages have no `Database` either.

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

[`examples/notes`](examples/notes) is a list with a search in the texts (FTS5). [`native`](native) is a program that tests the package with SQLite itself:

    sh packages/database/native/try.sh

It says what is wrong, and ends with 1 then. `mosaic test packages/database` tests the rest.

`sqlite/` has [SQLite 3.55.0](https://sqlite.org/download.html) as it was published. It is in the public domain. If it isn't there, `sh packages/database/sqlite/get.sh` fetches it.
