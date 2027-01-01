// A world of playlists and entries for the tests of common/playlist.c. Each
// object has a number, so that its state can be written down without
// addresses, and compared with the port's. And the calls that
// playlist_parse_file makes outside common/, which the tests are linked to
// reach here (--wrap): while a test scripts them they record themselves among
// the messages of msg_shim.c, and otherwise go on to mpv.
#include <stdarg.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>

#include "common/common.h"
#include "common/global.h"
#include "common/msg.h"
#include "common/playlist.h"
#include "demux/demux.h"
#include "misc/random.h"
#include "mpv_talloc.h"

struct dt_world {
    // NULL for an object that was freed.
    struct playlist_entry **entries;
    int num_entries;
    struct playlist **lists;
    int num_lists;
};

// Set while ta_free runs on an object of this world.
static _Thread_local struct dt_world *current_world;

static void entry_freed(void *p)
{
    struct dt_world *w = current_world;
    for (int n = 0; n < w->num_entries; n++) {
        if (w->entries[n] == p)
            w->entries[n] = NULL;
    }
}

static void list_freed(void *p)
{
    struct dt_world *w = current_world;
    for (int n = 0; n < w->num_lists; n++) {
        if (w->lists[n] == p)
            w->lists[n] = NULL;
    }
}

struct dt_world *dt_world_new(void)
{
    return current_world = talloc_zero(NULL, struct dt_world);
}

// Frees the lists, with their entries, and the entries that are in none.
void dt_world_free(struct dt_world *w)
{
    // A test may have made its next world already.
    struct dt_world *next = current_world == w ? NULL : current_world;
    current_world = w;
    for (int n = 0; n < w->num_lists; n++)
        talloc_free(w->lists[n]);
    for (int n = 0; n < w->num_entries; n++)
        talloc_free(w->entries[n]);
    talloc_free(w);
    current_world = next;
}

// Gives `e` the next number.
void dt_world_add_entry(struct dt_world *w, struct playlist_entry *e)
{
    talloc_set_destructor(e, entry_freed);
    MP_TARRAY_APPEND(w, w->entries, w->num_entries, e);
}

void dt_world_add_list(struct dt_world *w, struct playlist *pl)
{
    talloc_set_destructor(pl, list_freed);
    MP_TARRAY_APPEND(w, w->lists, w->num_lists, pl);
}

// NULL for a negative number.
struct playlist_entry *dt_world_entry(struct dt_world *w, int n)
{
    return n < 0 ? NULL : w->entries[n];
}

struct playlist *dt_world_list(struct dt_world *w, int n)
{
    return n < 0 ? NULL : w->lists[n];
}

static int list_number(struct dt_world *w, const struct playlist *pl)
{
    for (int n = 0; pl && n < w->num_lists; n++) {
        if (w->lists[n] == pl)
            return n;
    }
    return pl ? -2 : -1;
}

int dt_world_entry_number(struct dt_world *w, const struct playlist_entry *e)
{
    for (int n = 0; e && n < w->num_entries; n++) {
        if (w->entries[n] == e)
            return n;
    }
    return e ? -2 : -1;
}

// A new entry with any state, at the end of the list `pl` or, for NULL, in
// none. bits: playlist_prev_attempt, init_failed, removed, reloading.
void dt_world_raw_entry(struct dt_world *w, struct playlist *pl, int pl_index,
                        uint64_t id, const char *filename,
                        const char *playlist_path, const char *title,
                        int original_index, int reserved, int stream_flags,
                        int bits)
{
    struct playlist_entry *e = talloc_zero(pl, struct playlist_entry);
    *e = (struct playlist_entry){
        .pl = pl,
        .pl_index = pl_index,
        .id = id,
        .filename = talloc_strdup(e, filename),
        .playlist_path = talloc_strdup(e, playlist_path),
        .title = talloc_strdup(e, title),
        .original_index = original_index,
        .playlist_prev_attempt = bits & 1,
        .init_failed = bits & 2,
        .removed = bits & 4,
        .reloading = bits & 8,
        .reserved = reserved,
        .stream_flags = stream_flags,
    };
    if (pl)
        MP_TARRAY_APPEND(pl, pl->entries, pl->num_entries, e);
    dt_world_add_entry(w, e);
}

// Sets the fields of a list. bits: current_was_replaced, playlist_completed,
// playlist_started.
void dt_world_set_list(struct playlist *pl, struct playlist_entry *current,
                       int bits, const char *playlist_dir, uint64_t id_alloc)
{
    pl->current = current;
    pl->current_was_replaced = bits & 1;
    pl->playlist_completed = bits & 2;
    pl->playlist_started = bits & 4;
    pl->playlist_dir = talloc_strdup(pl, playlist_dir);
    pl->id_alloc = id_alloc;
}

// Puts the entries of a list in the order `numbers`, and changes nothing else.
void dt_world_set_entries(struct dt_world *w, struct playlist *pl, const int *numbers)
{
    for (int n = 0; n < pl->num_entries; n++)
        pl->entries[n] = w->entries[numbers[n]];
}

void dt_world_set_current(struct playlist *pl, struct playlist_entry *current)
{
    pl->current = current;
}

struct playlist *dt_playlist_new(void)
{
    return talloc_zero(NULL, struct playlist);
}

static void dump_string(FILE *f, const char *s)
{
    if (!s) {
        fputs(" NULL", f);
        return;
    }
    fprintf(f, " %zu:%s", strlen(s), s);
}

static void dump_entry(FILE *f, struct dt_world *w, struct playlist_entry *e)
{
    fprintf(f, " pl=%d i=%d id=%llu o=%d b=%d%d%d%d r=%d f=%d",
            list_number(w, e->pl), e->pl_index, (unsigned long long)e->id,
            e->original_index, e->playlist_prev_attempt, e->init_failed,
            e->removed, e->reloading, e->reserved, e->stream_flags);
    dump_string(f, e->filename);
    dump_string(f, e->playlist_path);
    dump_string(f, e->title);
    for (int n = 0; n < e->num_params; n++) {
        struct playlist_param *p = &e->params[n];
        fprintf(f, " %zu:", p->name.len);
        fwrite(p->name.start, 1, p->name.len, f);
        fprintf(f, "=%zu:", p->value.len);
        fwrite(p->value.start, 1, p->value.len, f);
    }
}

// The state of every object, as a malloc'ed text.
char *dt_world_dump(struct dt_world *w, size_t *len)
{
    char *text;
    FILE *f = open_memstream(&text, len);
    if (!f)
        abort();
    for (int i = 0; i < w->num_lists; i++) {
        struct playlist *pl = w->lists[i];
        fprintf(f, "list %d:", i);
        if (pl) {
            fprintf(f, " cur=%d b=%d%d%d alloc=%llu",
                    dt_world_entry_number(w, pl->current),
                    pl->current_was_replaced, pl->playlist_completed,
                    pl->playlist_started, (unsigned long long)pl->id_alloc);
            dump_string(f, pl->playlist_dir);
            for (int n = 0; n < pl->num_entries; n++)
                fprintf(f, " %d", dt_world_entry_number(w, pl->entries[n]));
        }
        fputc('\n', f);
    }
    for (int n = 0; n < w->num_entries; n++) {
        fprintf(f, "entry %d:", n);
        if (w->entries[n])
            dump_entry(f, w, w->entries[n]);
        fputc('\n', f);
    }
    if (fclose(f))
        abort();
    return text;
}

// What the calls of playlist_parse_file find.
static _Thread_local struct {
    bool on;
    // 0: nothing opens. 1: a demuxer without a playlist. 2: one with `playlist`.
    int kind;
    struct playlist *playlist;
    const char *filetype;
    struct mp_log *log;
} script;

void __wrap_mp_msg(struct mp_log *log, int lev, const char *format, ...);

// Calls are messages of level -1 to no log.
#define EVENT(...) __wrap_mp_msg(NULL, -1, __VA_ARGS__)

void dt_script_demuxer(int kind, struct playlist *playlist, const char *filetype)
{
    script.on = true;
    script.kind = kind;
    script.playlist = playlist;
    script.filetype = filetype;
}

// Ends the script. Returns the log that mp_log_new made, which is freed.
void *dt_script_end(void)
{
    script.on = false;
    return script.log;
}

static void log_freed(void *log)
{
    EVENT("talloc_free(%d)", log == script.log);
}

bool dt_script_on(void) { return script.on; }

// What __wrap_mp_log_new of av_log_shim.c does while a test scripts.
struct mp_log *dt_script_log_new(void *ctx, struct mp_log *parent, const char *name)
{
    EVENT("mp_log_new(%d, %llu, %s)", !ctx,
          (unsigned long long)(uintptr_t)parent, name);
    script.log = talloc_size(ctx, 1);
    talloc_set_destructor(script.log, log_freed);
    return script.log;
}

bool dt_mux_on(void);
char *dt_mux_user_path(void *ctx, struct mpv_global *global, const char *path);

char *__real_mp_get_user_path(void *ctx, struct mpv_global *global, const char *path);
char *__wrap_mp_get_user_path(void *ctx, struct mpv_global *global, const char *path)
{
    if (dt_mux_on())
        return dt_mux_user_path(ctx, global, path);
    if (!script.on)
        return __real_mp_get_user_path(ctx, global, path);
    EVENT("mp_get_user_path(%llu, %s)",
          (unsigned long long)(uintptr_t)global->log, path);
    return talloc_asprintf(ctx, "user:%s", path);
}

struct demuxer *__real_demux_open_url(const char *url, struct demuxer_params *params,
                                      struct mp_cancel *cancel,
                                      struct mpv_global *global);
struct demuxer *__wrap_demux_open_url(const char *url, struct demuxer_params *params,
                                      struct mp_cancel *cancel,
                                      struct mpv_global *global)
{
    if (!script.on)
        return __real_demux_open_url(url, params, cancel, global);
    const struct demuxer_params *p = params;
    bool others = p->is_top_level || p->depth || p->matroska_num_wanted_uids ||
                  p->matroska_wanted_uids || p->matroska_wanted_segment ||
                  p->matroska_was_valid || p->timeline || p->disable_timeline ||
                  p->init_fragment.len || p->skip_lavf_probing ||
                  p->stream_record || p->external_stream ||
                  p->allow_playlist_create || p->demuxer_failed;
    EVENT("demux_open_url(%s, %s, %d, %d, %llu, %llu)", url,
          params->force_format, params->stream_flags, others,
          (unsigned long long)(uintptr_t)cancel,
          (unsigned long long)(uintptr_t)global->log);
    if (!script.kind)
        return NULL;
    struct demuxer *d = talloc_zero(NULL, struct demuxer);
    d->filetype = script.filetype;
    if (script.kind == 2)
        d->playlist = script.playlist;
    return d;
}

void __real_demux_free(struct demuxer *demuxer);
void __wrap_demux_free(struct demuxer *demuxer)
{
    if (!script.on) {
        __real_demux_free(demuxer);
        return;
    }
    EVENT("demux_free(%d)", demuxer->playlist ? demuxer->playlist->num_entries : -1);
    talloc_free(demuxer->playlist);
    talloc_free(demuxer);
}

// playlist_parse_file with a global that has only a log.
struct playlist *dt_playlist_parse_file(const char *file, void *cancel, void *log)
{
    struct mpv_global global = {.log = log};
    return playlist_parse_file(file, cancel, &global);
}

// The state that mp_rand_seed(0) returns on this thread, while it is fixed.
static _Thread_local struct {
    bool on;
    mp_rand_state state;
} seed;

void dt_fix_rand_seed(const uint64_t *words)
{
    seed.on = words;
    if (words)
        memcpy(seed.state.v, words, sizeof(seed.state.v));
}

mp_rand_state __real_mp_rand_seed(uint64_t s);
mp_rand_state __wrap_mp_rand_seed(uint64_t s)
{
    return seed.on && !s ? seed.state : __real_mp_rand_seed(s);
}

static void call(int op, struct playlist *pl, struct playlist *source,
                 struct playlist_entry *a, struct playlist_entry *b, int n)
{
    switch (op) {
    case 0: playlist_insert_at(pl, a, b); break;
    case 1: playlist_remove(pl, a); break;
    case 2: playlist_move(pl, a, b); break;
    case 3: playlist_get_next(pl, n); break;
    case 4: playlist_get_first_in_next_playlist(pl, n); break;
    case 5: playlist_transfer_entries(pl, source); break;
    case 6: playlist_transfer_entries_to(pl, n, source); break;
    case 7: playlist_clear(pl); break;
    case 8: playlist_entry_unref(a); break;
    case 9: playlist_append_entries(source, source); break;
    default: abort();
    }
}

// Whether the call ends its process, which is a copy of this one, by a failed
// assertion or a NULL pointer.
bool dt_playlist_dies(int op, struct playlist *pl, struct playlist *source,
                      struct playlist_entry *a, struct playlist_entry *b, int n)
{
    pid_t pid = fork();
    if (pid < 0)
        abort();
    if (!pid) {
        close(STDERR_FILENO);
        call(op, pl, source, a, b, n);
        _exit(0);
    }
    int status;
    if (waitpid(pid, &status, 0) != pid)
        abort();
    return WIFSIGNALED(status);
}
