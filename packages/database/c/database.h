// One question to SQLite is one call here, with the values and the rows as JSON. So a program has one foreign call for each question, on another thread,
// and not one for each value of each row.
#ifndef DATABASE_H
#define DATABASE_H

#include <stdbool.h>
#include <stdint.h>

typedef struct database database;

typedef enum {
  DATABASE_OK,
  DATABASE_REFUSED, // a rule of a table
  DATABASE_BUSY,    // another program writes
  DATABASE_NEWER,   // the file has seen more steps than there are
  DATABASE_WRONG,   // the SQL or the values
  DATABASE_FAILED,
} database_outcome;

typedef enum {
  DATABASE_ROWS,   // a list with an object for each row
  DATABASE_COLUMN, // a list with the first value of each row
  DATABASE_NOTHING,
} database_form;

typedef enum { DATABASE_BEGIN, DATABASE_COMMIT, DATABASE_ROLL_BACK } database_mark;

database *database_new(void);
void database_close(database *d);
// Ends what runs on another thread.
void database_stop(database *d);

// Opens the file, or a database in memory without a path, and runs those of `steps` that it hasn't seen: all or none. `steps` is a list of texts in JSON.
// Once for each `database`, also after an error.
int database_open(database *d, const char *path, const char *steps, char **problem);

// Runs one statement. Gives the rows, or what is wrong. `changed` counts the rows that it has written, `id` is that of the last new one, and `tables` a list
// of the tables that it has changed. `names` are those that the values can have, also where one is left out because it is none. `in_work` says that a
// transaction has to be open.
char *database_ask(database *d, const char *sql, const char *values, const char *names, int form, bool in_work, int64_t *size, int *outcome,
                   int64_t *changed, int64_t *id, char **tables);

// Begins a transaction, or ends it.
int database_work(database *d, int mark, char **problem);

void database_free(void *text);
const char *database_version(void);

#endif
