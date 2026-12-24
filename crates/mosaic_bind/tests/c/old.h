// bind: --link old
/* A library that isn't there, written in the many ways that C has for a declaration. */
#ifndef OLD_H
#define OLD_H

#include <stddef.h>
#include <stdint.h>

#ifndef _MSC_VER
#define _In_
#define _In_opt_
#define _Out_
#define _Out_opt_
#define _Inout_
#define _Out_writes_(count)
#endif
#define OLD_API extern __attribute__((visibility("default")))
#define OLD_CALL

#define OLD_DEEP 3

typedef unsigned char old_byte, *old_bytes;
typedef int old_int, old_pair[2], (*old_compare)(const void *, const void *);
typedef struct old_thing *HTHING;
typedef void *old_any;
typedef void old_file;
typedef struct { unsigned a : 3, : 5, b; } old_bits;
typedef union { int number; char text[8]; } old_either;
typedef struct { int count; int items[]; } old_open;
typedef struct { struct { int a; }; union { int b; float c; }; } old_nested;
typedef struct old_date { int16_t year; uint8_t month, day; } old_date;
typedef struct old_span {
  old_date from; /* the first day */
  old_date to;   /* the last one */
  const char *name;
} old_span;
typedef struct old_self { struct old_self *next; int value; } old_self;

/* ways to write a function */
int old_nothing();
int old_no_names(int, char const *, unsigned);
int (old_in_brackets)(int a);
int (*old_gives_a_function(int a))(int);
int old_two(int a), old_three(int b), old_variable;
extern const char *const old_version;
extern const int old_level;
OLD_API old_int OLD_CALL old_attributes(int a __attribute__((unused))) __attribute__((warn_unused_result, const));
extern int old_renamed(int a) __asm__("old_renamed$2");
_Noreturn void old_stop(int code);
static inline int old_inline(int a) {
  const char *text = "}"; /* } */
  return a + (text[0] == '}' ? sizeof(struct { int b; }) : 0);
}
__extension__ typedef long long old_wide;
_Static_assert(sizeof(old_byte) == 1, "a byte is a byte");
old_wide old_sum(old_wide a, unsigned long int b, short unsigned c, long long unsigned d, char e, signed char f);
long double old_precise(void);
_Bool old_flag(_Bool on);
float old_float(float x);
enum old_color { OLD_RED = 1 << 2, OLD_GREEN = OLD_RED | 1, OLD_BLUE = 'b', OLD_HUGE = 0x7fffffff };
enum old_color old_mix(enum old_color a, enum old_color b);
enum { OLD_ONE = 1, OLD_NEGATIVE = -OLD_ONE, OLD_CHOICE = OLD_DEEP > 2 ? 10 : 20 };
enum { OLD_BIT = 1u << 31, OLD_LOW = 3 };
enum { OLD_BELOW = -1, OLD_ABOVE = 0xffffffff };
#define OLD_LONG_PI 3.14159265358979323846L /* C has it more exactly than Mosaic */

/* what Microsoft writes */
HTHING OLD_CALL old_open_thing(_In_ const char *lpszName, _In_opt_ const char *lpszMode);
int OLD_CALL old_close_thing(_In_ HTHING hThing);
int OLD_CALL old_measure(_In_ HTHING hThing, _Out_ int *piWidth, _Out_opt_ int *piHeight, _Inout_ int *piDepth);
int OLD_CALL old_name(_In_ HTHING hThing, _Out_writes_(cchName) char *pszName, _In_ int cchName);
int OLD_CALL old_width(_In_ HTHING hThing, _Out_ int *piWidth);

/* arrays, and pointers with a name */
void old_array(const int values[], int count);
void old_fixed(double matrix[16]);
void old_pairs(old_pair pair);
void old_data(old_bytes data, size_t size);
void old_const_data(const old_byte *data, size_t size);
void old_sort(void *base, size_t count, old_compare compare);
old_file *old_file_open(const char *path);
void old_file_close(old_file *file);
void old_take_any(old_any any);

/* structs */
old_date old_today(void);
int old_days(old_span span);
old_bits old_get_bits(void);
old_either old_get_either(void);
void old_set_open(old_open *open);
int old_nested_value(old_nested nested);
old_self *old_self_next(old_self *self);

/* constants */
#define OLD_OCTAL 0755
#define OLD_LETTER 'A'
#define OLD_WIDE_LETTER L'A'
#define OLD_JOINED "a" "b" OLD_NAME
#define OLD_NAME "\x43\104\n\"\\"
#define OLD_LONG 1L
#define OLD_UNSIGNED 4000000000
#define OLD_NEGATED (~0U)
#define OLD_CAST ((old_byte)300)
#define OLD_SIZE sizeof(old_date)
#define OLD_FLOAT 1.5f
#define OLD_HEX_FLOAT 0x1p-3
#define OLD_LOGIC (1 && !0 || 0)
#define OLD_SHIFT (1ULL << 63)
#define OLD_DIVIDED (-7 / 2)
#define OLD_REST (-7 % 3)
#define OLD_NOTHING_DIVIDED (1 / 0)
#define OLD_GENERIC _Generic(1, int: 5, default: 6)
#define OLD_ENUM OLD_BLUE
#define OLD_LINE __LINE__
#define OLD_TYPE unsigned int
#define OLD_KEYWORD return
#define OLD_CALLED old_two(1)
#define OLD_STATEMENT do { } while (0)

#endif
