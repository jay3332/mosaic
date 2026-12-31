# A database

**A design of December 2026.** The package is in a repository of its own, [`mosaic-database`](https://github.com/jay3332/mosaic-database), and what it needed of `std` is described in [a report](../work/local/whole-path.md). It is row 8 of [what a first release needs](reach.md#7-what-a-first-release-needs).

`storage` keeps small values, and `files` whole files. A program with thousands of notes wants to find some of them, change one without writing all the others, and be sure that nothing is half done when the power goes. That is what SQLite is for, so the package `database` is SQLite with an interface for Mosaic. It is a package and not a part of `std`, so a program that doesn't import it has nothing of it.

```mosaic
import database.{Database, DatabaseError, database, values}

struct Note { id: int, title: string, done: bool }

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

app Notes {
  provide database = Database("notes.db", steps: [
    "create table note (id integer primary key, title text not null, done boolean not null default false)",
    "create index note_title on note (title)",
  ])
  window Main(title: "Notes") { NoteList() }
}
```

## What a program writes

**Open.** `Database("notes.db", steps: …)` is provided in the `app`. The file is in the folder of the app, as with `files`. It is opened when somebody asks for the first time. Without a path it is in memory. Nobody closes it.

**Change its form.** `steps` are texts in SQL, the oldest first. The file knows how many of them it has seen (`pragma user_version`), and the others run before the first question: all of them or none. A step that people have is never changed, only a new one added. A file that has seen more steps than the program knows was used by a newer version, and isn't touched: `.newer`.

**Ask.** The SQL is text, and values never are a part of it: they take the places of `?`, or of `:title`.

| | |
| --- | --- |
| `values(title)` | One value for the only `?` |
| `values((title, folder))` | A tuple or a list: one for each `?`, in order |
| `values(note)` | A struct: its fields for `:title`, `:done`, … |

What can be written as JSON can be a value. `bool` is 0 or 1, an optional that is `none` is `null`, `Date`, `Instant` and enums are texts as in JSON, and lists and structs inside are JSON, which SQLite can look into. Bytes are a `Blob`. If the number of values is wrong, that is an error, and so is a place without a field: "there is no value for `:titel`, and no place for `title`". So a slip in a name never becomes a silent `null`. A field without a place alone is no mistake, because one struct serves many statements, such as `update note set title = :title where id = :id`. A map is written for its statement, so all of its names need a place. `json.encode` leaves out a field that is `none`, so `json.fields_of<Note>()`, new in std, gives all names. A `float` without a fraction, such as `1.0`, is written as `1` and arrives as a whole number, which matters only where SQL divides: `? / 2.0`.

**Read.** Each function gives a `Result<…, DatabaseError>`.

| | |
| --- | --- |
| `rows<Note>(sql, values)` | A `List<Note>`, for questions that only read. Columns are fields by their names, as in `json.decode`: a field with a default or an optional one may be missing, and columns that no field has are ignored |
| `first<Note>(sql, values)` | A `Note?`: the first row, if there is one |
| `column<int>(sql, values)` | The first column alone, such as `select count(*) from note` |
| `run(sql, values)` | For what gives no rows: how many rows it has changed, and the `id` of the last new one |

A column that was declared as `boolean` is a `bool`, and one declared as `json` is what its text says. What SQL works out has no declared type: `exists (…)` is 0 or 1. A whole number keeps all of its 64 bits.

**All or nothing.** What happens in the lambda is kept when it gives `.ok`. After an error, a cancel or the end of the program, nothing of it has happened.

```mosaic
await database.all_or_none<void>(async (work) => {
  await work.run("update account set cents = cents - ? where id = ?", values((cents, from)))?
  await work.run("update account set cents = cents + ? where id = ?", values((cents, to)))?
  return .ok
})?
```

Others who ask meanwhile wait until it is over, so they never see half of it. In the lambda it has to be `work.run`: `database.run` there would wait for its own end. That gives `.busy` after five seconds in which `work` does nothing.

`work` has the same functions, and its `rows` may write as well: `insert … returning id`.

**Hear of changes.** `database.changes` counts for each table how often something has changed it, triggers and deleted rows of other tables included, and goes up when the change is kept. So a view that shows a table is up to date with one line, as above: `watch database.changes["note"] { all.reload() }`. The old rows stay on the screen until the new ones are there. Changes by other programs aren't noticed.

**Mistakes.** `DatabaseError` has a `message` for each case: `.refused` (a rule of a table: `unique`, `not null`, `check`, a foreign key), `.busy` (somebody else is writing), `.newer`, `.wrong` (the SQL, the values, or a row that doesn't fit the type) and `.failed` (a full disk, a file that is no database).

## It must not freeze the window

One question is **one** call of C on another thread: it binds the values, takes all steps, and gives the rows as one text in JSON, which `json.decode` reads. So no loop of small calls runs in the turn of a window, and there is no lock that the window could wait for: it never calls a function in C that uses the database.

When the task that waits is cancelled, because a view is gone or an `async computed` starts again with the next letter of a search, the runtime calls `sqlite3_interrupt` through `cancel:`, and the question ends within milliseconds. A question that hasn't begun never does. That is only for reading: `run` and the end of `all_or_none` go through once they have begun, and so do their counts in `changes`.

There is one connection, so questions run one after the other. A report of ten seconds holds up a small question for ten seconds, but never the window. A second connection for reading would solve that (`DatabasePool` of GRDB); it is left out until somebody needs it.

Reading the JSON happens in the turn, and that is the limit: a million rows belong into SQL (`limit`, `sum`, `group by`) and not into a list.

## Tests

`mosaic test` doesn't run C. `TestDatabase` stands in for the database: a test says which rows belong to which question, and sees what the program asked.

```mosaic
test "an open note is on the list" {
  let database = TestDatabase()
  database.answer("from note", [Note(1, "Milk", done: false)])
  let view = render NoteList() with { database }
  expect view.text.contains("Milk")
}
```

It doesn't understand SQL. A second engine that understands half of it would let tests pass that fail with the real one. Whether the SQL is right is tested in a program that is built, with `Database()` in memory; `native` in its repository does it for the package itself.

## Where SQLite comes from

| System | Its own SQLite | What the package does |
| --- | --- | --- |
| Linux | A package of the distribution, for building another one with the header. Versions differ | Compiles it along |
| macOS, iOS | `libsqlite3` in the SDK. Its version is that of the system | Compiles it along |
| Windows | `winsqlite3`, with a header of another name | Compiles it along |
| Android | There, but not for programs: it isn't among the [libraries of the NDK](https://developer.android.com/ndk/guides/stable_apis) | Compiles it along |
| Pages | None | Nothing, see below |

SQLite as one file, `sqlite3.c`, is in the public domain and lies in the package as it was published, and so not in the repository of Mosaic. Every program then has the same version with the same abilities, search in texts (FTS5) included, and nobody has to install anything but the C compiler that `mosaic build` needs anyway. It costs 9.8 MB in the package (2.5 MB packed), under 1 MB in the program, and once some time for the compiler; after that it is in the cache.

**What a package can bring along was enough for that**: `sources` and `include` in `[link.database]`, which count for every program that uses the package. There is no key for the many settings of SQLite, and none is needed: a file of the package, `database.c`, sets them and includes `sqlite3.c`. The same file has the one function that answers a question. That is C of our own, but in Mosaic each value of each row would be a foreign call.

Because SQLite is C, a program allows it in its `mosaic.toml`, with `foreign = true` in the line of the package. Without it, `mosaic check` warns.

Three things were missing:

1. **C doesn't know where the files of the app are.** `files.read("notes.db")` looks in the folder of the app; a library that gets `"notes.db"` looks wherever the program was started. Every library that opens files has this problem. So `files` gets one more function:

   ```mosaic
   /// The whole path of a file, for code in C or Rust that opens files itself.
   async func whole_path(path: string) -> Result<string, FileError>
   ```

   It resolves a path as `files.read` does, and makes the folders above it as `files.write` does. The file doesn't have to exist. What it gives begins at the top of the disk and can be used with `files`, too.

   | | `files.whole_path("notes.db")` |
   | --- | --- |
   | Linux | `~/.local/share/<id>/files/notes.db`, or below `XDG_DATA_HOME` |
   | macOS, iOS | `Library/Application Support/<id>/files/notes.db` in the home folder, on iOS that of the app |
   | Windows | `%APPDATA%\<id>\files\notes.db` |
   | Android | `<id>/files/notes.db` in the folder that the system gives the app |
   | A program of the command line | `notes.db` in the current folder, as for all of `files` there |
   | `mosaic test` | `/notes.db`, which is the same file as `notes.db` in the files of a test |
   | Pages | `.failed`: there is no path that other code could open |

   `..` means what it means in `files`. For names from others there is `paths.inside`.
2. **`mosaic run` doesn't run C**, so a program with a database can't be tried there: it stops at the first question. `mosaic build --develop` is the way today. It would help most to compile the C of a program as a library, load it into `mosaic run`, and give it to the interpreter as its foreign functions. That is work of its own, for all packages with C.
3. **`mosaic test` can't test the C of a package.** `native` in its repository is a program that tests itself, and ends with 1 when something is wrong; `try.sh` in it starts it as several versions of itself. `mosaic test --native` would be better.

## Pages

Not built. `extern c` doesn't exist for pages, so `mosaic build --target web` says so when `Database` can be reached.

It is possible. SQLite is published as WebAssembly: 909 kB, 415 kB packed, and its JavaScript 674 kB, 185 kB packed, which can be made smaller. Files are in the [private storage of the site](https://sqlite.org/wasm/doc/trunk/persistence.md) (OPFS). Its fast way to read and write is only there in a worker, so the page asks by messages, which fits this interface: each question is one call with texts. There are two ways to keep the file:

- `opfs-sahpool` needs no headers of the server, and only one tab can have the database open.
- `opfs` lets several tabs share it, and needs the headers COOP and COEP from the server, which not every place for pages can send.

The first is the one to begin with. Half a megabyte is much for a page, but only a page that keeps thousands of things needs it. With `extern js` it could be another implementation of the same service.

## Others

| | GRDB (Swift) | Room (Kotlin) | Drizzle (TypeScript) | Here |
| --- | --- | --- | --- | --- |
| Questions | SQL, or a language of its own | SQL in annotations, checked when the program is built | A language of its own that looks like SQL, or SQL | SQL |
| Values | `arguments:`, or interpolation that makes places | Names of parameters | Interpolation in ``sql`…` `` that makes places | `values(…)`, by place or by field |
| Rows | Types with `Codable` or by hand | Entities with annotations | Types from the tables | Any struct, by names |
| New versions | Steps with names | Numbers and steps, checked against exported schemas | Files in SQL that a tool writes | A list of steps |
| All or nothing | A closure on a queue | `withTransaction` | A closure | A lambda |
| Changes | `ValueObservation`, which finds the tables itself | `Flow`, which finds the tables itself | `useLiveQuery` for one driver | A count for each table |

**Left out**

- **A language for questions.** SQL is known, says more, and can be tried in any other tool.
- **Checking SQL when the program is built**, as Room does. It is the best of all four, and possible: `mosaic check` would need SQLite itself and the `steps`. Mistakes show at the first run until then.
- **Interpolation that makes places**, `"… where id = $id"`, as in GRDB and Drizzle. It reads best, and it needs a kind of text in the language, as `Words` is one. In Mosaic `$id` in a text always puts the text together, so today the two would look the same, and one of them would be a hole. Whoever has it in mind for later can keep `values(…)`.
- **Finding the tables of a question** for `changes`. SQLite could tell them. Naming the table in one `watch` is short and can be seen.
- Relations, caches of objects, several databases at once, encrypted files, and sending changes to a server.
