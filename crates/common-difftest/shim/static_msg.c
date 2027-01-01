// common/msg.c with a recorder in place of the world outside it.
//
// The source is compiled with mpv's flags. Every call it makes to a lock, a
// condition variable, a thread, a file, the terminal, the clock or mpv's path
// options goes to a function here, which adds a line to a trace. The test's
// implementation of MsgHost writes the same lines for the port, so a test
// compares what both sides call, and in which order.
//
// Nothing blocks: one thread runs everything, and a wait does what
// dt_msg_script says another thread does meanwhile. Locks are checked, so
// that taking one twice, or releasing one that is free, aborts.
//
// All state is the calling thread's, so tests can run side by side.
#include <pthread.h>
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static int dt_mutex_init(pthread_mutex_t *m);
static int dt_mutex_destroy(pthread_mutex_t *m);
static int dt_mutex_lock(pthread_mutex_t *m);
static int dt_mutex_unlock(pthread_mutex_t *m);
static int dt_cond_wait(pthread_mutex_t *m);
static int dt_cond_event(const char *what);
static int dt_create(void *(*fn)(void *), void *arg);
static int dt_join(void);
static int dt_setname(const char *name);

// osdep/threads-posix.h uses these, so they come before mpv's headers.
#define pthread_mutex_init(m, a) dt_mutex_init(m)
#define pthread_mutex_destroy(m) dt_mutex_destroy(m)
#define pthread_mutex_lock(m) dt_mutex_lock(m)
#define pthread_mutex_unlock(m) dt_mutex_unlock(m)
#define pthread_cond_init(c, a) dt_cond_event("init cond\n")
#define pthread_cond_destroy(c) dt_cond_event("destroy cond\n")
#define pthread_cond_broadcast(c) dt_cond_event("broadcast\n")
#define pthread_cond_wait(c, m) dt_cond_wait(m)
#define pthread_create(t, a, fn, arg) dt_create(fn, arg)
#define pthread_join(t, r) dt_join()
#define pthread_setname_np(t, name) dt_setname(name)

#include "mpv_talloc.h"
#include "common/common.h"
#include "common/global.h"
#include "misc/bstr.h"
#include "misc/codepoint_width.h"
#include "options/options.h"
#include "options/path.h"
#include "osdep/io.h"
#include "osdep/terminal.h"
#include "osdep/threads.h"
#include "osdep/timer.h"

static FILE *dt_fopen(const char *path, const char *mode);
static int dt_fclose(FILE *f);
static int dt_fprintf(FILE *f, const char *format, ...);
static size_t dt_fwrite(const void *p, size_t size, size_t n, FILE *f);
static int dt_fflush(FILE *f);
static int dt_isatty(int fd);
static bool dt_in_background(void);
static void dt_get_size(int *w, int *h);
static void dt_event(const char *what);
static double dt_time_sec(void);
static int64_t dt_time_ns(void);
static char *dt_user_path(void *ta, const char *path);

#undef fopen
#define fopen dt_fopen
#define fclose dt_fclose
#define fprintf dt_fprintf
#define fwrite dt_fwrite
#define fflush dt_fflush
#define isatty dt_isatty
#define terminal_in_background dt_in_background
#define terminal_get_size dt_get_size
#define terminal_lock_output() dt_event("term lock\n")
#define terminal_unlock_output() dt_event("term unlock\n")
#define mp_time_sec dt_time_sec
#define mp_time_ns dt_time_ns
#define mp_get_user_path(ta, global, path) dt_user_path(ta, path)

#include "common/msg.c"

#include "dt_slots.h"

#define MAX 64

static _Thread_local struct {
    struct mpv_global global;
    struct mp_log_root *root;
    struct mp_log *logs[MAX];       // by the number of the port
    int num_logs;
    struct mp_log_buffer *bufs[MAX]; // number n is at n - 1
    bool buf_held[MAX];
    int num_bufs;
    pthread_mutex_t *root_lock, *file_lock;
    bool root_held, file_held;
    void *(*thread_fn)(void *);
    // the trace
    char *out;
    size_t out_len;
    // what the calls answer
    int files;
    double sec;
    int64_t ns;
    int tty[3];
    int background, w, h, fopen_fails, create_result, no_path;
    const char *script;
} t;

static void out(const void *p, size_t len)
{
    t.out = realloc(t.out, t.out_len + len + 1);
    if (!t.out)
        abort();
    memcpy(t.out + t.out_len, p, len);
    t.out_len += len;
}

static void say(const char *format, ...)
{
    char *s;
    va_list va;
    va_start(va, format);
    int len = vasprintf(&s, format, va);
    va_end(va);
    if (len < 0)
        abort();
    out(s, len);
    free(s);
}

static void dt_event(const char *what) { say("%s", what); }

static int buf_number(struct mp_log_buffer *b)
{
    for (int n = 0; n < t.num_bufs; n++) {
        if (t.bufs[n] == b)
            return n + 1;
    }
    abort();
}

static struct mp_log_buffer *buf_of(pthread_mutex_t *m)
{
    return (void *)((char *)m - offsetof(struct mp_log_buffer, lock));
}

static bool *held(pthread_mutex_t *m, const char *what)
{
    if (m == t.root_lock) {
        say("%s root\n", what);
        return &t.root_held;
    }
    if (m == t.file_lock) {
        say("%s file\n", what);
        return &t.file_held;
    }
    int n = buf_number(buf_of(m));
    say("%s buffer %d\n", what, n);
    return &t.buf_held[n - 1];
}

static void expect(bool ok)
{
    if (!ok)
        abort();
}

static int dt_mutex_init(pthread_mutex_t *m)
{
    if (!t.root_lock) {
        t.root_lock = m;
    } else if (!t.file_lock) {
        t.file_lock = m;
    } else {
        expect(t.num_bufs < MAX);
        t.buf_held[t.num_bufs] = false;
        t.bufs[t.num_bufs++] = buf_of(m);
    }
    *held(m, "init") = false;
    return 0;
}

static int dt_mutex_destroy(pthread_mutex_t *m)
{
    expect(!*held(m, "destroy"));
    if (m != t.root_lock && m != t.file_lock)
        t.bufs[buf_number(buf_of(m)) - 1] = NULL;
    return 0;
}

static int dt_mutex_lock(pthread_mutex_t *m)
{
    bool *h = held(m, "lock");
    expect(!*h);
    *h = true;
    return 0;
}

static int dt_mutex_unlock(pthread_mutex_t *m)
{
    bool *h = held(m, "unlock");
    expect(*h);
    *h = false;
    return 0;
}

static int dt_cond_event(const char *what)
{
    say("%s", what);
    return 0;
}

// What another thread does while this one waits: 'd' takes an entry from the
// log file's buffer, as its thread does, 'm' logs a message, 'n' wakes this
// one up for nothing, and 's', as the end of the script, ends the thread.
static int dt_cond_wait(pthread_mutex_t *m)
{
    expect(m == t.file_lock && t.file_held);
    t.file_held = false;
    char c = *t.script ? *t.script++ : 's';
    say("wait %c\n", c);
    if (c == 'd')
        talloc_free(mp_msg_log_buffer_read(t.root->log_file_buffer));
    if (c == 'm')
        mp_msg(t.global.log, MSGL_FATAL, "while waiting\n");
    if (c == 's')
        t.root->log_file_thread_active = false;
    t.file_held = true;
    return 0;
}

static int dt_create(void *(*fn)(void *), void *arg)
{
    say("create thread\n");
    t.thread_fn = fn;
    return t.create_result;
}

// The thread runs here, where the C waits for its end.
static int dt_join(void)
{
    say("join thread\n");
    t.thread_fn(t.root);
    return 0;
}

static int dt_setname(const char *name)
{
    say("name %s\n", name);
    return 0;
}

static int file_number(FILE *f)
{
    return f == stdout ? 1 : f == stderr ? 2 : (int)(intptr_t)f;
}

static FILE *dt_fopen(const char *path, const char *mode)
{
    say("fopen %s %s\n", path, mode);
    return t.fopen_fails ? NULL : (FILE *)(intptr_t)(3 + t.files++);
}

static int dt_fclose(FILE *f)
{
    say("fclose %d\n", file_number(f));
    return 0;
}

static int dt_fprintf(FILE *f, const char *format, ...)
{
    char *s;
    va_list va;
    va_start(va, format);
    int len = vasprintf(&s, format, va);
    va_end(va);
    expect(len >= 0);
    say("fprintf %d %d ", file_number(f), len);
    out(s, len);
    free(s);
    return len;
}

static size_t dt_fwrite(const void *p, size_t size, size_t n, FILE *f)
{
    say("fwrite %d %d ", file_number(f), (int)(size * n));
    out(p, size * n);
    return n;
}

static int dt_fflush(FILE *f)
{
    say("fflush %d\n", file_number(f));
    return 0;
}

static int dt_isatty(int fd)
{
    say("isatty %d\n", fd);
    return t.tty[fd];
}

static bool dt_in_background(void)
{
    say("background\n");
    return t.background;
}

static void dt_get_size(int *w, int *h)
{
    say("size\n");
    if (t.w) {
        *w = t.w;
        *h = t.h;
    }
}

static double dt_time_sec(void)
{
    say("sec\n");
    return t.sec += 1234.5678901;
}

static int64_t dt_time_ns(void)
{
    say("ns\n");
    return t.ns += 1234567890123;
}

static char *dt_user_path(void *ta, const char *path)
{
    say("path %s\n", path ? path : "(null)");
    return t.no_path ? NULL : talloc_strdup(ta, path);
}

// What the tests call.

// Takes the trace: malloc'ed, with its length.
uint8_t *dt_msg_trace(size_t *len)
{
    uint8_t *s = (void *)t.out;
    *len = t.out_len;
    t.out = NULL;
    t.out_len = 0;
    return s;
}

// What the calls outside answer from now on.
void dt_msg_world(const int *v)
{
    t.tty[1] = v[0];
    t.tty[2] = v[1];
    t.background = v[2];
    t.w = v[3];
    t.h = v[4];
    t.fopen_fails = v[5];
    t.create_result = v[6];
    t.no_path = v[7];
}

// What happens in each wait from now on. The string must stay.
void dt_msg_script(const char *script) { t.script = script; }

void dt_mp_msg_init(void)
{
    char *trace = t.out;
    size_t len = t.out_len;
    memset(&t, 0, sizeof(t));
    t.out = trace;
    t.out_len = len;
    t.script = "";
    mp_msg_init(&t.global);
    t.root = t.global.log->root;
    t.logs[0] = mp_null_log;
    t.logs[1] = t.global.log;
    t.num_logs = 2;
}

void dt_mp_msg_uninit(void)
{
    for (int n = 2; n < t.num_logs; n++)
        talloc_free(t.logs[n]);
    mp_msg_uninit(&t.global);
    expect(!t.global.log);
}

// The number of the new log: 0 if it has no root.
int dt_mp_log_new(int parent, const char *name)
{
    struct mp_log *log = mp_log_new(NULL, t.logs[parent], name);
    if (!log->root) {
        talloc_free(log);
        return 0;
    }
    expect(t.num_logs < MAX);
    t.logs[t.num_logs] = log;
    return t.num_logs++;
}

static void opts_of(struct MPOpts *opts, const int *v, char **levels, char *log_file, char *dump_stats)
{
    opts->verbose = v[0];
    opts->msg_really_quiet = v[1];
    opts->msg_module = v[2];
    opts->use_terminal = v[3];
    opts->msg_time = v[4];
    opts->msg_color = v[5];
    opts->msg_levels = levels;
    opts->log_file = log_file;
    opts->dump_stats = dump_stats;
}

void dt_mp_msg_update_msglevels(const int *v, char **levels, char *log_file, char *dump_stats)
{
    struct MPOpts opts = {0};
    opts_of(&opts, v, levels, log_file, dump_stats);
    mp_msg_update_msglevels(&t.global, &opts);
}

void dt_mp_msg(int log, int lev, const char *format, const long *i, const double *d)
{
    mp_msg(t.logs[log], lev, format, DT_I(i), DT_D(d));
}

int dt_mp_msg_level(int log) { return mp_msg_level(t.logs[log]); }
bool dt_mp_msg_test(int log, int lev) { return mp_msg_test(t.logs[log], lev); }
void dt_mp_msg_set_max_level(int log, int lev) { mp_msg_set_max_level(t.logs[log], lev); }
void dt_mp_msg_flush_status_line(int log, bool clear) { mp_msg_flush_status_line(t.logs[log], clear); }
void dt_mp_msg_set_term_title(int log, const char *title) { mp_msg_set_term_title(t.logs[log], title); }
bool dt_mp_msg_has_status_line(void) { return mp_msg_has_status_line(&t.global); }
bool dt_mp_msg_has_log_file(void) { return mp_msg_has_log_file(&t.global); }
void dt_mp_msg_force_stderr(bool v) { mp_msg_force_stderr(&t.global, v); }
void dt_mp_msg_set_early_logging(bool v) { mp_msg_set_early_logging(&t.global, v); }

static void client_cb(void *ctx) { say("wakeup %d\n", (int)(intptr_t)ctx); }

// `cb` is 0 for no callback. Returns the number of the buffer.
int dt_mp_msg_log_buffer_new(int size, int level, int cb)
{
    return buf_number(mp_msg_log_buffer_new(&t.global, size, level,
                                            cb ? client_cb : NULL, (void *)(intptr_t)cb));
}

static struct mp_log_buffer *buf(int n) { return n ? t.bufs[n - 1] : NULL; }

void dt_mp_msg_log_buffer_destroy(int n) { mp_msg_log_buffer_destroy(buf(n)); }
void dt_mp_msg_log_buffer_resize(int n, int size) { mp_msg_log_buffer_resize(buf(n), size); }
void dt_mp_msg_log_buffer_set_silent(int n, bool v) { mp_msg_log_buffer_set_silent(buf(n), v); }

static void say_entry(struct mp_log_buffer_entry *e)
{
    say("entry %d %s %s\n", e->level, e->prefix, e->text);
}

// Adds the entry to the trace.
void dt_mp_msg_log_buffer_read(int n)
{
    struct mp_log_buffer_entry *e = mp_msg_log_buffer_read(buf(n));
    if (e)
        say_entry(e);
    talloc_free(e);
}

static void say_bstr(const char *name, bstr s)
{
    say("%s %d ", name, (int)s.len);
    out(s.start, s.len);
    say("\n");
}

static void say_log(int n)
{
    struct mp_log *log = t.logs[n];
    say("log %d prefix %s verbose %s max %d terminal %d level %d counter %lu\n", n,
        log->prefix ? log->prefix : "(null)", log->verbose_prefix,
        log->max_level, log->terminal_level, (int)atomic_load(&log->level),
        (unsigned long)atomic_load(&log->reload_counter));
    for (int lev = 0; lev <= MSGL_MAX; lev++) {
        if (log->partial[lev].len)
            say_bstr("partial", log->partial[lev]);
    }
}

static void say_buffer(struct mp_log_buffer *b)
{
    say("buffer %d level %d cb %s %d capacity %d entry0 %d num %d dropped %d silent %d\n",
        buf_number(b), b->level,
        b->wakeup_cb == wakeup_log_file ? "file" : b->wakeup_cb ? "client" : "none",
        b->wakeup_cb == client_cb ? (int)(intptr_t)b->wakeup_cb_ctx : 0,
        b->capacity, b->entry0, b->num_entries, (int)b->dropped, b->silent);
    for (int n = 0; n < b->num_entries; n++)
        say_entry(b->entries[(b->entry0 + n) % b->capacity]);
}

static int number_or_0(struct mp_log_buffer *b) { return b ? buf_number(b) : 0; }

// Adds the whole state to the trace.
void dt_msg_state(void)
{
    struct mp_log_root *r = t.root;
    for (int n = 0; r->msg_levels && r->msg_levels[n]; n++)
        say("msg_level %s\n", r->msg_levels[n]);
    say("term %d module %d time %d blank %d status %d color %d %d tty %d %d\n",
        r->use_terminal, r->module, r->show_time, r->blank_lines, r->status_lines,
        r->color[1], r->color[2], r->isatty[1], r->isatty[2]);
    say("verbose %d quiet %d stderr %d early %d %d stats %d log %d active %d indent %d counter %lu\n",
        r->verbose, r->really_quiet, r->force_stderr, number_or_0(r->early_buffer),
        number_or_0(r->early_filebuffer), file_number(r->stats_file), file_number(r->log_file),
        r->log_file_thread_active, r->module_indent, (unsigned long)atomic_load(&r->reload_counter));
    say("log_path %s stats_path %s file buffer %d\n", r->log_path ? r->log_path : "(null)",
        r->stats_path ? r->stats_path : "(null)", number_or_0(r->log_file_buffer));
    say_bstr("buffer", r->buffer);
    say_bstr("term_msg", r->term_msg);
    say_bstr("term_msg_tmp", r->term_msg_tmp);
    say_bstr("status_line", r->status_line);
    say_bstr("term_status_msg", r->term_status_msg);
    for (int n = 0; n < t.num_logs; n++) {
        if (r->status_log == t.logs[n])
            say("status_log %d\n", n);
    }
    for (int n = 1; n < t.num_logs; n++)
        say_log(n);
    for (int n = 0; n < r->num_buffers; n++)
        say_buffer(r->buffers[n]);
}

// Sets the fields of the root that the static functions below read.
void dt_msg_set_root(const int *v)
{
    struct mp_log_root *r = t.root;
    r->use_terminal = v[0];
    r->module = v[1];
    r->show_time = v[2];
    r->blank_lines = v[3];
    r->status_lines = v[4];
    r->color[1] = v[5];
    r->color[2] = v[6];
    r->isatty[1] = v[7];
    r->isatty[2] = v[8];
    r->verbose = v[9];
    r->force_stderr = v[10];
    r->module_indent = v[11];
    t.global.log->terminal_level = v[12];
}

static void give(bstr s)
{
    say_bstr("result", s);
    talloc_free(s.start);
}

bool dt_match_mod(const char *name, const char *mod) { return match_mod(name, mod); }
int dt_term_msg_fileno(int lev) { return term_msg_fileno(t.root, lev); }
int dt_term_msg_fp(int lev) { return file_number(term_msg_fp(t.root, lev)); }
bool dt_is_status_output(int lev) { return is_status_output(t.root, lev); }
bool dt_test_terminal_level(int lev) { return test_terminal_level(t.global.log, lev); }
void dt_mp_msg_sanitize(bstr *text, bool allow_sgr) { mp_msg_sanitize(text, allow_sgr); }
size_t dt_utf8_tail_start(bstr s) { return utf8_tail_start(s); }
int dt_mp_msg_find_level(const char *s) { return mp_msg_find_level(s); }

void dt_prepare_prefix(int lev, int term_lines)
{
    bstr s = {0};
    prepare_prefix(t.root, &s, lev, term_lines);
    give(s);
}

void dt_set_term_color(int c)
{
    bstr s = {0};
    set_term_color(NULL, &s, c);
    give(s);
}

void dt_set_msg_color(int lev)
{
    bstr s = {0};
    set_msg_color(NULL, &s, lev);
    give(s);
}

void dt_pretty_print_module(const char *prefix, int lev)
{
    bstr s = {0};
    pretty_print_module(t.root, &s, prefix, lev);
    give(s);
}

// `before` is what term_msg holds already.
int dt_append_terminal_line(int log, int lev, bstr text, bstr before, int term_w)
{
    bstr s = {0};
    int line_w;
    bstr_xappend(NULL, &s, before);
    append_terminal_line(t.logs[log], lev, text, &s, &line_w, term_w);
    give(s);
    return line_w;
}

void dt_write_term_msg(int log, int lev, bstr text)
{
    bstr s = {0};
    write_term_msg(t.logs[log], lev, text, &s);
    give(s);
}


// `log_file` is the number of root->log_file for the time of the call.
void dt_update_loglevel(int log, int log_file)
{
    t.root->log_file = (FILE *)(intptr_t)log_file;
    update_loglevel(t.logs[log]);
    t.root->log_file = NULL;
}

void dt_dump_stats(int lev, bstr text) { dump_stats(t.global.log, lev, text); }
void dt_log_file_thread(void) { log_file_thread(t.root); }
bool dt_log_buffer_full(int n) { return log_buffer_full(buf(n)); }

void dt_log_buffer_read(int n)
{
    struct mp_log_buffer_entry *e = log_buffer_read(buf(n));
    say_entry(e);
    talloc_free(e);
}

// `*path` is malloc'ed or NULL: the path after the call.
bool dt_check_new_path(char *opt, const char *current, char **path)
{
    char *cur = talloc_strdup(NULL, current);
    bool r = check_new_path(&t.global, opt, &cur);
    *path = cur ? strdup(cur) : NULL;
    talloc_free(cur);
    return r;
}

static _Thread_local int freed;

static void count_free(void *p) { freed++; }

// How many unfinished lines destroy_log frees, for a log that has one for
// each level whose bit is set in `levels`.
int dt_destroy_log(int levels)
{
    struct mp_log log = {0};
    for (int lev = 0; lev <= MSGL_MAX; lev++) {
        if (levels >> lev & 1) {
            log.partial[lev].start = talloc_strdup(NULL, "x");
            talloc_set_destructor(log.partial[lev].start, count_free);
        }
    }
    freed = 0;
    destroy_log(&log);
    return freed;
}

const char *dt_log_level_name(int n) { return mp_log_levels[n]; }
int dt_mpv_log_level(int n) { return mp_mpv_log_levels[n]; }
