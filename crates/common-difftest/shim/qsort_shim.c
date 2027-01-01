// Runs the C library's qsort on pointers, with a comparison function that
// answers from a table, so that it need not be an order.
#include <stdint.h>
#include <stdlib.h>

static _Thread_local struct {
    const int *table;
    size_t kinds;
    int64_t *calls;
    size_t num_calls;
} ctx;

static int compare(const void *a, const void *b)
{
    uintptr_t ea = *(const uintptr_t *)a, eb = *(const uintptr_t *)b;
    ctx.calls[ctx.num_calls++] = (int64_t)(ea << 32 | eb);
    return ctx.table[ea % ctx.kinds * ctx.kinds + eb % ctx.kinds];
}

// Sorts the `n` elements of `base`. The elements a and b compare as
// table[a % kinds][b % kinds]. Writes the pairs it compared to `calls`, which
// has room for all of them, and returns their number.
size_t dt_qsort(uintptr_t *base, size_t n, const int *table, size_t kinds,
                int64_t *calls)
{
    ctx.table = table;
    ctx.kinds = kinds;
    ctx.calls = calls;
    ctx.num_calls = 0;
    qsort(base, n, sizeof(base[0]), compare);
    return ctx.num_calls;
}
