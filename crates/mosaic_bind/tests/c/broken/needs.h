/* It needs `stdio.h`, and doesn't include it. */
typedef int (*needs_printer)(FILE *to);
int needs_print(FILE *to, int count);
int needs_nothing(int count);
