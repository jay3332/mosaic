#ifndef PARTS_INK_H
#define PARTS_INK_H
typedef struct ink ink;
ink *ink_new(uint32_t color);
void ink_free(ink *it);
#endif
