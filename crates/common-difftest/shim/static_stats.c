// The static functions and the structs of common/stats.c. A test names an
// entry by its context and its place there.
#include "common/stats.c"

#include <sys/wait.h>
#include <unistd.h>

#include "../../misc-difftest/shim/dt_node.h"

// From stats_shim.c.
void dt_stats_expect_lock(pthread_mutex_t *lock);

struct mpv_global *dt_stats_global_new(void *log)
{
    struct mpv_global *global = talloc_zero(NULL, struct mpv_global);
    global->log = log;
    return global;
}

void dt_stats_lock_expected(struct mpv_global *global)
{
    dt_stats_expect_lock(&global->stats->lock);
}

// Sets what no function of stats.c sets at once.
void dt_stats_set_base(struct mpv_global *global, bool active, int64_t last_time)
{
    global->stats->active = active;
    global->stats->last_time = last_time;
}

// `v`: val_rt, val_th, time_start_ns, cpu_start_ns, thread_id.
void dt_stats_raw_entry(struct stats_ctx *ctx, const char *name, int type,
                        double val_d, const int64_t *v)
{
    struct stat_entry *e = find_entry(ctx, name);
    e->type = type;
    e->val_d = val_d;
    e->val_rt = v[0];
    e->val_th = v[1];
    e->time_start_ns = v[2];
    e->cpu_start_ns = v[3];
    e->thread_id = v[4];
}

int dt_stats_find_entry(struct stats_ctx *ctx, const char *name)
{
    struct stat_entry *e = find_entry(ctx, name);
    for (int n = 0; n < ctx->num_entries; n++) {
        if (ctx->entries[n] == e)
            return n;
    }
    return -1;
}

int dt_stats_cmp_entry(struct stats_ctx *a, int i, struct stats_ctx *b, int j)
{
    return cmp_entry(&a->entries[i], &b->entries[j]);
}

void dt_stats_static_value(struct stats_ctx *ctx, const char *name, double val,
                           int type)
{
    static_value(ctx, name, val, type);
}

void dt_stats_register_thread(struct stats_ctx *ctx, const char *name, int type)
{
    register_thread(ctx, name, type);
}

// add_stat on an array that has `count` values.
uint8_t *dt_stats_add_stat(struct stats_ctx *ctx, int index, int count,
                           const char *suffix, double num_val, char *text,
                           size_t *len)
{
    struct mpv_node out;
    node_init(&out, MPV_FORMAT_NODE_ARRAY, NULL);
    for (int n = 0; n < count; n++)
        node_array_add(&out, MPV_FORMAT_NONE);
    add_stat(&out, ctx->entries[index], suffix, num_val, text);
    struct dt_buf b = {0};
    dt_node_dump(&b, &out);
    talloc_free(out.u.list);
    *len = b.len;
    return b.data;
}

uint8_t *dt_stats_query(struct mpv_global *global, size_t *len)
{
    struct mpv_node out;
    stats_global_query(global, &out);
    struct dt_buf b = {0};
    dt_node_dump(&b, &out);
    talloc_free(out.u.list);
    *len = b.len;
    return b.data;
}

static void put_i64(struct dt_buf *b, int64_t v) { dt_put(b, &v, 8); }

static int number(struct stats_ctx **ctxs, int num, struct stats_ctx *ctx)
{
    for (int n = 0; n < num; n++) {
        if (ctxs[n] == ctx)
            return n;
    }
    return -1;
}

// The whole state. `ctxs` are the contexts by their number, NULL for one
// that was freed.
uint8_t *dt_stats_dump(struct mpv_global *global, struct stats_ctx **ctxs,
                       int num, size_t *len)
{
    struct stats_base *stats = global->stats;
    struct dt_buf b = {0};
    put_i64(&b, stats->active);
    put_i64(&b, stats->last_time);

    // The list forward, and the same backward.
    struct stats_ctx *prev = NULL;
    for (struct stats_ctx *c = stats->list.head; c; c = c->list.next) {
        put_i64(&b, number(ctxs, num, c));
        if (c->list.prev != prev)
            abort();
        prev = c;
    }
    if (stats->list.tail != prev)
        abort();
    put_i64(&b, -1);

    for (int n = 0; n < stats->num_entries; n++) {
        for (int c = 0; c < num; c++) {
            for (int i = 0; ctxs[c] && i < ctxs[c]->num_entries; i++) {
                if (ctxs[c]->entries[i] == stats->entries[n]) {
                    put_i64(&b, c);
                    put_i64(&b, i);
                }
            }
        }
    }
    put_i64(&b, -1);

    for (int c = 0; c < num; c++) {
        if (!ctxs[c]) {
            put_i64(&b, -1);
            continue;
        }
        if (ctxs[c]->base != stats)
            abort();
        put_i64(&b, ctxs[c]->num_entries);
        dt_put_str(&b, ctxs[c]->prefix);
        for (int i = 0; i < ctxs[c]->num_entries; i++) {
            struct stat_entry *e = ctxs[c]->entries[i];
            dt_put_str(&b, e->name);
            dt_put_str(&b, e->full_name);
            put_i64(&b, e->type);
            dt_put(&b, &e->val_d, 8);
            put_i64(&b, e->val_rt);
            put_i64(&b, e->val_th);
            put_i64(&b, e->time_start_ns);
            put_i64(&b, e->cpu_start_ns);
            put_i64(&b, e->thread_id);
        }
    }
    *len = b.len;
    return b.data;
}

int64_t dt_thread_cpu_time_ns(void)
{
    return mp_thread_cpu_time_ns(mp_thread_current_id());
}

// Whether the call fails an assertion, in a process that is a copy of this
// one.
bool dt_stats_dies(int op, struct mpv_global *global, struct stats_ctx *ctx,
                   const char *name)
{
    pid_t pid = fork();
    if (pid < 0)
        abort();
    if (!pid) {
        close(STDERR_FILENO);
        switch (op) {
        case 0: stats_global_init(global); break;
        case 1: stats_destroy(global->stats); break;
        case 2: stats_value(ctx, name, 1); break;
        case 3: stats_ctx_create(NULL, &(struct mpv_global){0}, name); break;
        case 4: stats_global_query(&(struct mpv_global){0}, &(struct mpv_node){0}); break;
        default: _exit(1);
        }
        _exit(0);
    }
    int status;
    if (waitpid(pid, &status, 0) != pid)
        abort();
    return WIFSIGNALED(status);
}
