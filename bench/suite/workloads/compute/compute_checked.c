#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

static void sting_trap(const char *msg) {
    fprintf(stderr, "error: %s\n", msg);
    exit(1);
}

static inline int32_t rt_add(int32_t a, int32_t b) {
    int64_t r = (int64_t)a + (int64_t)b;
    if (r < (int64_t)INT32_MIN || r > (int64_t)INT32_MAX) {
        sting_trap("arithmetic overflow");
    }
    return (int32_t)r;
}

static inline int32_t rt_sub(int32_t a, int32_t b) {
    int64_t r = (int64_t)a - (int64_t)b;
    if (r < (int64_t)INT32_MIN || r > (int64_t)INT32_MAX) {
        sting_trap("arithmetic overflow");
    }
    return (int32_t)r;
}

static inline int32_t rt_mul(int32_t a, int32_t b) {
    int64_t r = (int64_t)a * (int64_t)b;
    if (r < (int64_t)INT32_MIN || r > (int64_t)INT32_MAX) {
        sting_trap("arithmetic overflow");
    }
    return (int32_t)r;
}

static inline int32_t rt_div(int32_t a, int32_t b) {
    if (b == 0) {
        sting_trap("division by zero");
    }
    if (a == INT32_MIN && b == -1) {
        sting_trap("arithmetic overflow");
    }
    return a / b;
}

static int32_t rem_checked(int32_t a, int32_t b) {
    return rt_sub(a, rt_mul(rt_div(a, b), b));
}

static int32_t is_prime(int32_t x) {
    if (x < 2) {
        return 0;
    }
    int32_t d = 2;
    int32_t ok = 1;
    while (rt_mul(d, d) <= x) {
        if (rem_checked(x, d) == 0) {
            ok = 0;
            d = x;
        } else {
            d = rt_add(d, 1);
        }
    }
    return ok;
}

static int32_t count_primes(int32_t n) {
    int32_t x = 2;
    int32_t count = 0;
    while (x <= n) {
        if (is_prime(x) != 0) {
            count = rt_add(count, 1);
        }
        x = rt_add(x, 1);
    }
    return count;
}

static int32_t collatz_steps(int32_t start) {
    int32_t v = start;
    int32_t steps = 0;
    while (v > 1) {
        if (rem_checked(v, 2) == 0) {
            v = rt_div(v, 2);
        } else {
            v = rt_add(rt_mul(3, v), 1);
        }
        steps = rt_add(steps, 1);
    }
    return steps;
}

static int32_t collatz_sum(int32_t n) {
    int32_t k = 1;
    int32_t total = 0;
    while (k <= n) {
        total = rt_add(total, collatz_steps(k));
        k = rt_add(k, 1);
    }
    return total;
}

static int32_t gcd_fn(int32_t a0, int32_t b0) {
    int32_t a = a0;
    int32_t b = b0;
    while (b != 0) {
        int32_t t = rem_checked(a, b);
        a = b;
        b = t;
    }
    return a;
}

static int32_t gcd_sum(int32_t g) {
    int32_t i = 1;
    int32_t total = 0;
    while (i <= g) {
        int32_t j = 1;
        while (j <= g) {
            total = rem_checked(rt_add(total, gcd_fn(i, j)), 1000000007);
            j = rt_add(j, 1);
        }
        i = rt_add(i, 1);
    }
    return total;
}

static int32_t compute_checksum(int32_t n) {
    int32_t p = count_primes(n);
    int32_t c = collatz_sum(n);
    int32_t g = gcd_sum(rt_div(n, 30));
    int32_t h1 = rem_checked(rt_add(rt_mul(p, 31), c), 1000000007);
    int32_t h2 = rem_checked(rt_add(h1, g), 1000000007);
    return rem_checked(h2, 251);
}

int main(void) {
    FILE *f = fopen("input.bin", "rb");
    if (!f) {
        return 255;
    }
    int b0 = fgetc(f);
    int b1 = fgetc(f);
    fclose(f);
    if (b0 < 0 || b1 < 0) {
        return 255;
    }
    int32_t n = rt_add(b0, rt_mul(b1, 256));
    if (n < 30) {
        return 255;
    }
    return compute_checksum(n);
}
