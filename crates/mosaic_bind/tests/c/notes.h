// bind: --link notes
/* A library that isn't there, with what the documentation of real ones says about handles, texts and places. */
#ifndef NOTES_H
#define NOTES_H

#include <stdarg.h>
#include <stddef.h>
#include <stdint.h>

/* how it was built */
#define HAVE_NOTES_H 1
#define SIZEOF_NOTES 8
#define NOTES_PRIu64 "lu"

/* colors */
#define NOTES_RED 1
#define NOTES_BLUE 2

#define NOTES_WIDTH 80
#define NOTES_HEIGHT 25
/* sizes, in letters */

/* TODO: more of them */
#define NOTES_DEEP 3
#define NOTES_DEEPER 4
#define NOTES_DEEPEST 5

/*** beginning-of-marks ***/
#define NOTES_FIRST 0 /**< The first mark. */
#define NOTES_LAST 9
#define NOTES_FINAL NOTES_LAST

typedef struct notes_book notes_book;
typedef struct notes_page notes_page;
typedef struct notes_list notes_list;

/** Something in between. */
typedef struct notes_rect { int x, y, w, h; } notes_rect;

/** The library's own text. It has the length in front. */
typedef const char *notes_title;

typedef int (*notes_visitor)(void *user, notes_page *page);

typedef enum notes_option {
  /** A text: the language. */
  NOTES_OPT_LANGUAGE,
  /** A struct notes_list, which belongs to the program. */
  NOTES_OPT_WORDS,
  NOTES_OPT_WIDTH,
  NOTES_OPT_TONGUE = NOTES_OPT_LANGUAGE,
} notes_option;
#define NOTES_OPT_SPEECH NOTES_OPT_LANGUAGE

/**
 * Create a book.
 *
 * \param path where the book is, or NULL for one in memory.
 * \param book is set to the new book.
 * \returns 0, or a negative number if something went wrong.
 */
int notes_book_create(const char *path, notes_book **book);

/** Destroy a book and free its pages. */
void notes_book_destroy(notes_book *book);

/** Ends a book, but keeps the memory. */
void notes_book_destroy_v2(notes_book *book);

/** Create a page of a book. */
notes_page *notes_page_create(notes_book *book, int width);
/** Destroy a page. */
void notes_page_destroy(notes_page *page);
/** Get the page with this number, or NULL. */
notes_page *notes_page_from_number(notes_book *book, int number);
/** Create a new page like another one. */
notes_page *notes_page_duplicate(notes_page *page);
/** Set the page that is shown first. */
int notes_book_set_cover(notes_book *book, notes_page *page);
/** Set the page that is shown last. The page is copied. */
int notes_book_set_back(notes_book *book, notes_page *page);
/** Prints a page into a book, and frees the page if freepage isn't 0. */
int notes_book_print(notes_book *book, notes_page *page, int freepage);

/** Puts a word into a list. The first call has NULL for `list`. */
notes_list *notes_list_append(notes_list *list, const char *word);
/** Free a list. */
void notes_list_free(notes_list *list);

/** Set an option. The type of the last argument depends on it. */
int notes_setopt(notes_book *book, notes_option option, ...);

/** Free memory that notes has given. */
void notes_free(void *memory);
/** A text that must be freed with notes_free(). */
char *notes_book_text(notes_book *book);
/** Writes what went wrong to `*message`, which has to be freed with notes_free(). */
int notes_book_check(notes_book *book, char **message);
char *notes_strdup(const char *text);
/** Points into `text`. */
char *notes_strchr(const char *text, int c);
/** The path of the program. The returned text is owned by the caller. */
char *notes_program(void);
/** The language. It is a static text. */
char *notes_language(void);
notes_title notes_page_title(notes_page *page);
void notes_title_print(notes_title title);
/** A text that ends with a 0. */
const unsigned char *notes_page_utf8(notes_page *page);
const unsigned char *notes_page_raw(notes_page *page);

/* places for one value */
const char *notes_page_words(notes_page *page, size_t *len);
double notes_page_number(notes_page *page, int *isnum);
/**
 * \param width gets the width
 * \param height gets the height
 */
void notes_page_size(notes_page *page, int *width, int *height, int *depth);

/** Get the rectangle of a page. `rect` is filled in. */
int notes_page_rect(notes_page *page, notes_rect *rect);
/** Draw a rectangle, or the whole page if `rect` is NULL. */
int notes_page_draw(notes_page *page, const notes_rect *rect);
/** Counts up. On input, `counter` must contain the last number. */
void notes_count(int *counter);
void notes_lock(int *lock);
/** Get the numbers of all pages. \param numbers an array for them */
int notes_numbers(notes_book *book, int *numbers);
/** \param seconds the time that is left; you can pass NULL if you don't care */
int notes_time(int *seconds);

/* Memory and its size. */
int notes_page_write(notes_page *page, const void *data, size_t size);
int notes_page_add(notes_page *page, const char *s, size_t len);
int notes_page_put(notes_page *page, const char *s, int len);
int notes_strncmp(const char *a, const char *b, size_t n);
size_t notes_fwrite(const void *data, size_t size, size_t count, notes_page *page);
int notes_read(notes_page *page, void *buffer, size_t size);
void notes_measure(const float *values, int count);
void notes_unknown(const float *values);

/** Call something for each page. \param visitor can be NULL */
int notes_visit(notes_book *book, notes_visitor visitor, void *user);
int notes_visit_all(notes_book *book, notes_visitor visitor, void *user, int flags);
#define notes_each(book) notes_visit_all(book, NULL, 0, 0)
int notes_find(notes_book *book, const char *word, const char *language);
#define notes_find_any(book, word) notes_find((book), (word), NULL)

void notes_say(notes_book *book, const char *format, ...) __attribute__((format(printf, 2, 3)));
void notes_vsay(notes_book *book, const char *format, va_list all);
/** \deprecated Use notes_say(). */
void notes_print(notes_book *book);
/** Only on Windows. */
void notes_registry(notes_book *book);

/* A number behind a pointer that isn't the number of its bytes or items. */
typedef unsigned long notes_frames_t;
int notes_page_play(notes_page *page, const void *sound, notes_frames_t size);
int notes_page_encode(notes_page *page, const short *pcm, int frame_size);
int notes_page_keep(notes_page *page, const unsigned char *chunk_list, int num_chunks);
int notes_page_digest(notes_page *page, unsigned char *md, unsigned int *s);

/* Names that only comments have, and functions that seem to end something. */
typedef struct notes_desk notes_desk;
notes_desk *notes_open_desk(const char * /* title */);
int notes_desk_vendor_release(notes_desk * /* desk */);
void notes_close_desk(notes_desk * /* desk */);
int notes_desk_size(notes_desk * /* desk */, int * /* width_return */, int * /* height_return */);
int notes_desk_colors(notes_desk * /* desk */, unsigned long * /* pixels_return */, int /* npixels */);
int notes_desk_grab(notes_desk * /* desk */, int /* owner_events */);

typedef struct notes_shelf notes_shelf;
notes_shelf *notes_shelf_new(void);
int notes_shelf_add(notes_shelf *shelf, const char *title);
void notes_shelf_unref(void *shelf);

typedef struct notes_parcel notes_parcel;
notes_parcel *notes_parcel_new(void);
void notes_parcel_free_address(notes_parcel *parcel);
void notes_parcel_unref(notes_parcel *parcel);
void notes_parcel_free(notes_parcel **parcel);

/* A function behind a macro for a variable that the program doesn't have. */
int notes_plugin_count(void);
#define notes_plugin_count notes_api->plugin_count

/* One type with two names, each with a function that ends it. */
typedef struct notes_mark notes_mark, notes_tag;
notes_mark *notes_mark_new(void);
void notes_tag_free(notes_tag *it);
void notes_mark_free(notes_mark *it);
void notes_mark_clear_free(notes_mark *it);

/* The place of a length isn't the length. */
unsigned char *notes_decode(const char *text, size_t *out_len);
int notes_first(const unsigned char *text, int *len);
int notes_fill(unsigned char *data, size_t *len);
void notes_ids_free(unsigned char *ids);

/* `const` behind a pointer to a pointer makes another type. */
int notes_page_peek(notes_book *book, const notes_page **page);
#endif
