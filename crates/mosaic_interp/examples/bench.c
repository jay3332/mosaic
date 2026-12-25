// The functions of `bench.rs` in C, with the same checks that Mosaic makes: cc -O2 bench.c -o bench -lm && ./bench
// With a name after it, only that function runs.
#include <math.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static int32_t add(int32_t a, int32_t b) { int32_t r; if (__builtin_add_overflow(a, b, &r)) abort(); return r; }
static int32_t mul(int32_t a, int32_t b) { int32_t r; if (__builtin_mul_overflow(a, b, &r)) abort(); return r; }

static int collatz(int most) {
    int best = 0, at = 0;
    for (int start = 1; start < most; start++) {
        int n = start, steps = 0;
        while (n != 1) { n = n % 2 == 0 ? n / 2 : add(mul(3, n), 1); steps = add(steps, 1); }
        if (steps > best) { best = steps; at = start; }
    }
    return at;
}

static int mix(int count) {
    int x = 1, sum = 0;
    for (int i = 0; i < count; i++) {
        x = add(mul(x, 75), 74) % 65537;
        sum = add(sum, x ^ i) % 1000003;
    }
    return sum;
}

__attribute__((noinline)) static int fib(int n) { return n < 2 ? n : add(fib(n - 1), fib(n - 2)); }

static int waves(int count) {
    double x = 0.5, sum = 0;
    for (int i = 0; i < count; i++) { x = 3.7 * x * (1.0 - x); sum += x; }
    return (int)round(sum);
}

static int sieve(int most) {
    bool *is_prime = NULL;
    size_t len = 0, room = 0;
    for (int i = 0; i < most; i++) {
        if (len == room) is_prime = realloc(is_prime, room = room ? room * 2 : 16);
        is_prime[len++] = true;
    }
    int count = 0;
    for (int i = 2; i < most; i++) {
        if (is_prime[i]) {
            count++;
            for (int j = i + i; j < most; j += i) is_prime[j] = false;
        }
    }
    free(is_prime);
    return count;
}

static int bodies(int rounds) {
    struct { double x, v; } all[100];
    for (int i = 0; i < 100; i++) all[i].x = 1, all[i].v = 0;
    for (int round = 0; round < rounds; round++)
        for (int i = 0; i < 100; i++) {
            all[i].v = all[i].v - all[i].x * 0.01;
            all[i].x = all[i].x + all[i].v * 0.01;
        }
    return (int)round(all[99].x * 1000.0);
}

static int words(int count) {
    char text[2000];
    size_t len = 0;
    int found = 0;
    for (int i = 0; i < count; i++) {
        char word[32];
        int n = snprintf(word, sizeof word, "word %d,", i);
        if (strstr(word, "7")) found++;
        memcpy(text + len, word, (size_t)n);
        len += (size_t)n;
        if (len > 1000) len = 0;
    }
    return found;
}

int main(int argc, char **argv) {
    struct { const char *name; int (*run)(int); int size; } cases[] = {
        {"collatz", collatz, 100000}, {"mix", mix, 20000000}, {"fib", fib, 32}, {"waves", waves, 20000000},
        {"sieve", sieve, 5000000}, {"bodies", bodies, 20000}, {"words", words, 500000},
    };
    for (size_t i = 0; i < sizeof cases / sizeof *cases; i++) {
        if (argc > 1 && strcmp(argv[1], cases[i].name)) continue;
        struct timespec a, b;
        clock_gettime(CLOCK_MONOTONIC, &a);
        volatile int size = cases[i].size;
        int result = cases[i].run(size);
        clock_gettime(CLOCK_MONOTONIC, &b);
        printf("%-8s %8.1f ms  %d\n", cases[i].name, (b.tv_sec - a.tv_sec) * 1e3 + (b.tv_nsec - a.tv_nsec) / 1e6, result);
    }
}
