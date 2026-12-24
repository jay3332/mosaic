/* The first program
   that everybody writes. */
#include <stdio.h>
#include <stdlib.h>

#define TIMES 3

// Says it as often as it is told.
static void greet(const char *name, int times) {
    for (int i = 0; i < times; i++) {
        printf("Hello, %s!\n", name);
    }
}

int main(int argc, char **argv) {
    char *name = argc > 1 ? argv[1] : "world";
    double pi = 3.14159;
    if (pi > 3) {
        greet(name, TIMES);
        return 0;
    }
    return 1;
}
