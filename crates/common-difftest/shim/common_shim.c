// Entry points for what a test cannot call or build from Rust: the variadic
// functions of common/common.c, and a struct mp_tags with any content.
#include "common/common.h"
#include "common/tags.h"
#include "dt_slots.h"
#include "mpv_talloc.h"

int dt_mp_snprintf_cat(char *str, size_t size, const char *format,
                       const long *ints, const double *dbls)
{
    return mp_snprintf_cat(str, size, format, DT_I(ints), DT_D(dbls));
}

char *dt_mp_tprintf_buf(char *buf, size_t buf_size, const char *format,
                        const long *ints, const double *dbls)
{
    return mp_tprintf_buf(buf, buf_size, format, DT_I(ints), DT_D(dbls));
}

// The macros of common.h.
double dt_mp_pts_min(double a, double b) { return MP_PTS_MIN(a, b); }
double dt_mp_pts_max(double a, double b) { return MP_PTS_MAX(a, b); }
double dt_mp_add_pts(double a, double b) { return MP_ADD_PTS(a, b); }

struct mp_tags *dt_tags_new(void) { return talloc_zero(NULL, struct mp_tags); }

// Appends the pair without looking for the key.
void dt_tags_push(struct mp_tags *tags, const char *key, const char *value)
{
    int n = tags->num_keys;
    MP_TARRAY_APPEND(tags, tags->keys, tags->num_keys, talloc_strdup(tags, key));
    MP_TARRAY_APPEND(tags, tags->values, n, talloc_strdup(tags, value));
}

int dt_tags_num(const struct mp_tags *tags) { return tags->num_keys; }
const char *dt_tags_key(const struct mp_tags *tags, int n) { return tags->keys[n]; }
const char *dt_tags_value(const struct mp_tags *tags, int n) { return tags->values[n]; }
