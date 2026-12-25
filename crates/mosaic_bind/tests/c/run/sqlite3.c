// bind: sqlite3.h --link sqlite3
// Opens a database, writes and reads rows, and closes everything once, as Mosaic does it with the declarations.

#include <stdio.h>
#include <stdlib.h>

#define CHECK(it) \
  if (!(it)) printf("%d: %s\n", __LINE__, #it), exit(1)

static int is(const char *a, const char *b) { return a && !strcmp(a, b); }

int main(int count, char **args) {
  (void)count;
  void *db = 0, *message = 0, *stmt = 0;
  CHECK(is(m_sqlite3_libversion(), c_SQLITE_VERSION()));
  CHECK(is(c_sqlite3_version(), c_SQLITE_VERSION()));
  CHECK(m_sqlite3_open(args[1], &db) == c_SQLITE_OK());
  CHECK(db);

  // Without an error there is no text.
  CHECK(m_sqlite3_exec(db, "create table person(id integer, name text, photo blob)", NULL, NULL, &message) == c_SQLITE_OK());
  CHECK(!message);
  CHECK(m_sqlite3_exec(db, "create tble x", NULL, NULL, &message) == c_SQLITE_ERROR());
  CHECK(is(m_sqlite3_text(message, ""), "near \"tble\": syntax error"));
  CHECK(is(m_sqlite3_text(message, "syntax"), "syntax error"));
  close_Sqlite3Text(message);
  CHECK(is(m_sqlite3_errmsg(db), "near \"tble\": syntax error"));

  CHECK(m_sqlite3_prepare_v2(db, "insert into person values (?, ?, ?)", -1, &stmt, NULL) == c_SQLITE_OK());
  CHECK(stmt);
  CHECK(m_sqlite3_bind_parameter_count(stmt) == 3);
  for (int i = 1; i <= 2; i++) {
    // Mosaic frees a text after the call, so the library has to copy it.
    char *name = strdup(i == 1 ? "Ada" : "Grace");
    uint8_t *photo = malloc(3);
    memcpy(photo, "\0\1\2", 3);
    CHECK(m_sqlite3_bind_int64(stmt, 1, (int64_t)i << 40) == c_SQLITE_OK());
    CHECK(m_sqlite3_bind_text(stmt, 2, name, -1, c_SQLITE_TRANSIENT()) == c_SQLITE_OK());
    CHECK(m_sqlite3_bind_blob(stmt, 3, photo, 3, c_SQLITE_TRANSIENT()) == c_SQLITE_OK());
    free(name);
    free(photo);
    CHECK(m_sqlite3_step(stmt) == c_SQLITE_DONE());
    CHECK(m_sqlite3_reset(stmt) == c_SQLITE_OK());
  }
  close_Sqlite3Stmt(stmt);
  CHECK(m_sqlite3_changes(db) == 1 && m_sqlite3_total_changes(db) == 2);

  CHECK(m_sqlite3_prepare_v2(db, "select id, name, photo, null, 1.5 from person order by id", -1, &stmt, NULL) == c_SQLITE_OK());
  CHECK(m_sqlite3_column_count(stmt) == 5);
  CHECK(is(m_sqlite3_column_name(stmt, 1), "name"));
  CHECK(m_sqlite3_step(stmt) == c_SQLITE_ROW());
  CHECK(m_sqlite3_column_int64(stmt, 0) == (int64_t)1 << 40);
  CHECK(is(m_sqlite3_column_text(stmt, 1), "Ada"));
  CHECK(m_sqlite3_column_bytes(stmt, 2) == 3);
  CHECK(m_sqlite3_column_type(stmt, 3) == c_SQLITE_NULL());
  CHECK(!m_sqlite3_column_text(stmt, 3));
  CHECK(m_sqlite3_column_double(stmt, 4) == 1.5);
  CHECK(m_sqlite3_step(stmt) == c_SQLITE_ROW());
  CHECK(is(m_sqlite3_column_text(stmt, 1), "Grace"));
  CHECK(m_sqlite3_step(stmt) == c_SQLITE_DONE());
  void *text = m_sqlite3_expanded_sql(stmt);
  CHECK(is(m_sqlite3_text(text, "order"), "order by id"));
  close_Sqlite3Text(text);

  // Mosaic closes handles in any order: `sqlite3_close_v2` waits for the statement.
  close_Sqlite3(db);
  close_Sqlite3Stmt(stmt);

  CHECK(m_sqlite3_open_v2("/not/there", &db, c_SQLITE_OPEN_READONLY(), NULL) == c_SQLITE_CANTOPEN());
  CHECK(is(m_sqlite3_errmsg(db), "unable to open database file"));
  close_Sqlite3(db);
  return 0;
}
