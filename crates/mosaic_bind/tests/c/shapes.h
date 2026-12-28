// bind: --link shapes --pure shape_area --without shape_secret
/* A library that isn't there, for the rules about headers. */
#ifndef SHAPES_H
#define SHAPES_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/** The version, as a text. */
#define SHAPES_VERSION "1.2.0"
#define SHAPES_NUMBER 0x010200u
#define SHAPES_BIG 0x100000000
#define SHAPES_SCALE 1.5
#define SHAPES_ALL (SHAPES_FILL | SHAPES_LINE) /* Both. */
/* These aren't constants. */
#define SHAPES_API
#define SHAPES_MAX(a, b) ((a) > (b) ? (a) : (b))
#define SHAPES_POINTER ((void *)0)
#define SHAPES_DEFAULT shape_area

#define SHAPES_FILL 1
#define SHAPES_LINE 2

/** What went wrong. */
typedef enum {
  SHAPES_OK,
  SHAPES_FAILED, /**< Something else. */
} shapes_result;

enum shape_kind { SHAPE_NONE = -1, SHAPE_CIRCLE, SHAPE_RECT, SHAPE_ROUND = SHAPE_CIRCLE };
#define SHAPE_SQUARE SHAPE_RECT

/** Flags stay numbers, and so does an enum in a struct. */
typedef enum { SHAPE_BOLD = 1, SHAPE_WIDE = 2, SHAPE_DARK = 4 } shape_style;
typedef enum { UNIT_CM, UNIT_INCH } shape_unit;
typedef struct { double length; shape_unit unit; } shape_length;

/** A shape. */
typedef struct shape shape;

/* A picture is a name for a pointer. */
typedef struct picture_data *picture;

typedef struct { double x, y; } point;

typedef void (*shape_callback)(shape *it, void *user);

/** Makes a shape. The caller has to free it. */
SHAPES_API shape *shape_new(enum shape_kind kind, const char *name);
SHAPES_API void shape_free(shape *it);
/** What kind of shape it is. */
enum shape_kind shape_kind_of(const shape *it);
void shape_draw(const shape *it, shape_style style);
/** Gets the last error. */
int shape_last_error(const shape *it, shapes_result *result);
void shape_set_length(shape *it, shape_length length, shape_unit shown);
/** Another shape like this one. */
shape *shape_copy(const shape *it);
/** The first one inside. It belongs to `it`. */
shape *shape_child(shape *it);

double shape_area(const shape *it);
float shape_scale(shape *it, float by);
bool shape_contains(const shape *it, double x, double y);

/**
 * The size of a shape.
 *
 * @param width is set to the width.
 */
void shape_size(const shape *it, double *width, double *height);
/** Gets the size. `width` and `height` are set to it. */
void shape_exact_size(const shape *it, double *width, double *height);

shapes_result picture_open(const char *path, picture *out);
shapes_result picture_write(picture to, const void *data, size_t size);
void picture_points(picture to, const float *values, int count);
int picture_close(picture it);

const char *shape_name(const shape *it);
char *shape_describe(const shape *it);
/** A text. Use free() for it. */
char *shape_text(const shape *it);

long shape_id(const shape *it);
size_t shape_count(void);
int64_t shape_time(uint8_t a, uint16_t b, short c, unsigned long long d);

/* Names that Mosaic has something else for. */
void match(int type, int in, int for_, int);

/* What can't cross. */
int shape_printf(const char *format, ...);
void shape_each(shape *it, shape_callback callback, void *user);
void shape_move(shape *it, point by);
point shape_center(const shape *it);
int shape_read(shape *it, char *buffer, size_t size);
void *shape_user(shape *it);
void shape_secret(void);

static inline int shape_inline(int a) { return a + 1; }

#ifdef __cplusplus
}
#endif
#endif
