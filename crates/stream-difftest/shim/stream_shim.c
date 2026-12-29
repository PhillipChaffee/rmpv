// Entry points for the differential tests of stream/: an mpv core to take a
// struct mpv_global from, a scripted stream_cb client, access to the fields
// of struct stream, and calls through its function pointers.
#include <stdio.h>

#include <mpv/client.h>
#include <mpv/stream_cb.h>
#include <libavutil/log.h>

#include "common/common.h"
#include "common/global.h"
#include "common/msg.h"
#include "common/msg_control.h"
#include "misc/bstr.h"
#include "mpv_talloc.h"
#include "options/m_option.h"
#include "player/client.h"

#include "dt_stream.h"

extern const stream_info_t stream_info_memory;
extern const stream_info_t stream_info_null;
extern const stream_info_t stream_info_slice;
extern const stream_info_t stream_info_cb;
const stream_info_t *dt_concat_info(void);

// What the callbacks of one scripted stream do, and what they did.
struct dt_cb {
    uint8_t *data;
    int64_t data_len;
    // Call k of read_fn follows reads[k % num_reads]: a positive value caps
    // the bytes returned, any other value is returned as it is.
    int64_t *reads;
    int num_reads;
    // Call k of seek_fn follows seeks[k % num_seeks]: a negative value is
    // returned and the offset stays, any other value is returned after the
    // offset moved.
    int64_t *seeks;
    int num_seeks;
    int open_ret;
    // bit 0 read_fn, 1 close_fn, 2 seek_fn, 3 size_fn, 4 cancel_fn is set
    int fns;
    int64_t size_ret;

    int64_t off;
    int64_t read_calls, seek_calls, size_calls, close_calls, cancel_calls;
    int64_t open_calls;
};

struct dt_env {
    mpv_handle *h;
    struct mp_log_buffer *logs;
    // The script the next open of a dtcb:// URL takes.
    struct dt_cb *next;
};

static int64_t cb_read(void *cookie, char *buf, uint64_t nbytes)
{
    struct dt_cb *cb = cookie;
    int64_t k = cb->read_calls++;
    int64_t d = cb->num_reads ? cb->reads[k % cb->num_reads] : INT64_MAX;
    if (d <= 0)
        return d;
    int64_t left = cb->data_len - cb->off;
    if (left < 0)
        left = 0;
    int64_t n = MPMIN((int64_t)nbytes, MPMIN(d, left));
    memcpy(buf, cb->data + cb->off, n);
    cb->off += n;
    return n;
}

static int64_t cb_seek(void *cookie, int64_t offset)
{
    struct dt_cb *cb = cookie;
    int64_t k = cb->seek_calls++;
    int64_t d = cb->num_seeks ? cb->seeks[k % cb->num_seeks] : 0;
    if (d < 0)
        return d;
    if (offset < 0)
        return -1;
    cb->off = offset;
    return d;
}

static int64_t cb_size(void *cookie)
{
    struct dt_cb *cb = cookie;
    cb->size_calls++;
    return cb->size_ret;
}

static void cb_close(void *cookie)
{
    struct dt_cb *cb = cookie;
    cb->close_calls++;
}

static void cb_cancel(void *cookie)
{
    struct dt_cb *cb = cookie;
    cb->cancel_calls++;
}

static int cb_open(void *user_data, char *uri, mpv_stream_cb_info *info)
{
    struct dt_env *env = user_data;
    struct dt_cb *cb = env->next;
    cb->open_calls++;
    info->cookie = cb;
    info->read_fn = cb->fns & 1 ? cb_read : NULL;
    info->close_fn = cb->fns & 2 ? cb_close : NULL;
    info->seek_fn = cb->fns & 4 ? cb_seek : NULL;
    info->size_fn = cb->fns & 8 ? cb_size : NULL;
    info->cancel_fn = cb->fns & 16 ? cb_cancel : NULL;
    return cb->open_ret;
}

struct dt_cb *dt_cb_new(const uint8_t *data, int64_t data_len, const int64_t *reads,
                        int num_reads, const int64_t *seeks, int num_seeks, int open_ret,
                        int fns, int64_t size_ret)
{
    struct dt_cb *cb = calloc(1, sizeof(*cb));
    cb->data = malloc(data_len + 1);
    memcpy(cb->data, data, data_len);
    cb->data_len = data_len;
    cb->reads = malloc(sizeof(int64_t) * (num_reads + 1));
    memcpy(cb->reads, reads, sizeof(int64_t) * num_reads);
    cb->num_reads = num_reads;
    cb->seeks = malloc(sizeof(int64_t) * (num_seeks + 1));
    memcpy(cb->seeks, seeks, sizeof(int64_t) * num_seeks);
    cb->num_seeks = num_seeks;
    cb->open_ret = open_ret;
    cb->fns = fns;
    cb->size_ret = size_ret;
    return cb;
}

// out: off, read_calls, seek_calls, size_calls, close_calls, cancel_calls,
// open_calls.
void dt_cb_counters(struct dt_cb *cb, int64_t out[7])
{
    out[0] = cb->off;
    out[1] = cb->read_calls;
    out[2] = cb->seek_calls;
    out[3] = cb->size_calls;
    out[4] = cb->close_calls;
    out[5] = cb->cancel_calls;
    out[6] = cb->open_calls;
}

void dt_cb_free(struct dt_cb *cb)
{
    free(cb->data);
    free(cb->reads);
    free(cb->seeks);
    free(cb);
}

// What libavformat logs by itself goes nowhere. mpv sends it to the first
// core of the process, which is any test's, and the port has no part in it.
static void drop_av_log(void *avcl, int level, const char *fmt, va_list vl)
{
}

// A core that is created but not initialized: it has the option tables and
// the client API that stream/ reads, and plays nothing. With register_cb the
// protocol dtcb:// is a stream_cb protocol.
struct dt_env *dt_env_new(int64_t buffer_size, int load_unsafe_playlists, int access_references,
                          int register_cb)
{
    struct dt_env *env = calloc(1, sizeof(*env));
    env->h = mpv_create();
    if (!env->h)
        abort();
    av_log_set_callback(drop_av_log);
    char buf[64];
    snprintf(buf, sizeof(buf), "%lld", (long long)buffer_size);
    if (mpv_set_option_string(env->h, "terminal", "no") < 0 ||
        mpv_set_option_string(env->h, "stream-buffer-size", buf) < 0 ||
        mpv_set_option_string(env->h, "load-unsafe-playlists",
                              load_unsafe_playlists ? "yes" : "no") < 0 ||
        mpv_set_option_string(env->h, "access-references", access_references ? "yes" : "no") < 0)
        abort();
    if (register_cb && mpv_stream_cb_add_ro(env->h, "dtcb", env, cb_open) < 0)
        abort();
    env->logs = mp_msg_log_buffer_new(mp_client_get_global(env->h), 4096, MSGL_TRACE, NULL, NULL);
    return env;
}

// Sets an option of the core, as --name=value does. Returns mpv's error.
int dt_env_set(struct dt_env *env, const char *name, const char *value)
{
    return mpv_set_option_string(env->h, name, value);
}

// Sets the list option `name` to the n strings of items, or, if map, to the
// n / 2 pairs of a key and a value in them. The client API has no `-append`
// form of an option before the core runs, so a test sets the whole list.
int dt_env_set_list(struct dt_env *env, const char *name, int map, char **items, int n)
{
    int count = map ? n / 2 : n;
    struct mpv_node_list list = {.num = count};
    list.values = talloc_zero_array(NULL, struct mpv_node, count + 1);
    if (map)
        list.keys = talloc_zero_array(list.values, char *, count + 1);
    for (int i = 0; i < count; i++) {
        if (map)
            list.keys[i] = items[2 * i];
        list.values[i] = (struct mpv_node){
            .format = MPV_FORMAT_STRING,
            .u.string = items[map ? 2 * i + 1 : i],
        };
    }
    struct mpv_node node = {
        .format = map ? MPV_FORMAT_NODE_MAP : MPV_FORMAT_NODE_ARRAY,
        .u.list = &list,
    };
    int r = mpv_set_option(env->h, name, MPV_FORMAT_NODE, &node);
    talloc_free(list.values);
    return r;
}

struct mpv_global *dt_env_global(struct dt_env *env)
{
    return mp_client_get_global(env->h);
}

void dt_env_next_cb(struct dt_env *env, struct dt_cb *cb)
{
    env->next = cb;
}

// The next message logged through the core, or false if there is none.
// prefix and text are malloc'ed.
bool dt_env_log(struct dt_env *env, int *level, char **prefix, char **text)
{
    struct mp_log_buffer_entry *e = mp_msg_log_buffer_read(env->logs);
    if (!e)
        return false;
    *level = e->level;
    *prefix = strdup(e->prefix);
    *text = strdup(e->text);
    talloc_free(e);
    return true;
}

void dt_env_free(struct dt_env *env)
{
    mp_msg_log_buffer_destroy(env->logs);
    mpv_terminate_destroy(env->h);
    av_log_set_callback(drop_av_log);
    free(env);
}

extern const stream_info_t stream_info_mpv, stream_info_avdevice, stream_info_mf,
    stream_info_edl, stream_info_file, stream_info_aes_ctr, stream_info_fd, stream_info_ffmpeg,
    stream_info_ffmpeg_unsafe, stream_info_env;

// sinfo: -1 NULL, 0 memory, 1 null, 2 slice, 3 cb, 4 concat, 5 mpv,
// 6 avdevice, 7 mf, 8 edl, 9 file, 10 aes-ctr, 11 fd, 12 ffmpeg,
// 13 ffmpeg (unsafe), 14 env.
const stream_info_t *dt_sinfo(int sinfo)
{
    switch (sinfo) {
    case 0: return &stream_info_memory;
    case 1: return &stream_info_null;
    case 2: return &stream_info_slice;
    case 3: return &stream_info_cb;
    case 4: return dt_concat_info();
    case 5: return &stream_info_mpv;
    case 6: return &stream_info_avdevice;
    case 7: return &stream_info_mf;
    case 8: return &stream_info_edl;
    case 9: return &stream_info_file;
    case 10: return &stream_info_aes_ctr;
    case 11: return &stream_info_fd;
    case 12: return &stream_info_ffmpeg;
    case 13: return &stream_info_ffmpeg_unsafe;
    case 14: return &stream_info_env;
    }
    return NULL;
}

// special: 0 NULL, 1 a bstr (data, len), 2 a stream list (streams, len).
// The list is passed the way stream_concat_open passes it: as the first two
// members of the struct priv of stream_concat.c.
struct dt_concat_arg {
    struct stream **streams;
    int num_streams;
    int64_t size;
    int cur;
};

int dt_stream_create_with_args(struct mpv_global *global, struct mp_cancel *cancel,
                               const char *url, int flags, int sinfo, int special, void *data,
                               int64_t len, struct stream **ret)
{
    struct bstr b = {data, len};
    struct dt_concat_arg list = {data, len};
    struct stream_open_args args = {
        .global = global,
        .cancel = cancel,
        .url = url,
        .flags = flags,
        .sinfo = dt_sinfo(sinfo),
        .special_arg = special == 1 ? (void *)&b : special == 2 ? (void *)&list : NULL,
    };
    return stream_create_with_args(&args, ret);
}

void dt_stream_get(struct stream *s, struct dt_stream_state *o)
{
    o->pos = s->pos;
    o->total_unbuffered_read_bytes = s->total_unbuffered_read_bytes;
    o->total_stream_seeks = s->total_stream_seeks;
    o->eof = s->eof;
    o->mode = s->mode;
    o->stream_origin = s->stream_origin;
    o->flags = s->streaming | s->seekable << 1 | s->fast_skip << 2 | s->is_network << 3 |
               s->is_local_fs << 4 | s->is_directory << 5 | s->is_regular << 6 |
               s->access_references << 7 | s->allow_partial_read << 8 | s->autoprobed << 9;
    o->has = !!s->fill_buffer | !!s->write_buffer << 1 | !!s->seek << 2 | !!s->get_size << 3 |
             !!s->control << 4 | !!s->close << 5 | !!s->buffer << 6 | !!s->cancel << 7;
    o->requested_buffer_size = s->requested_buffer_size;
    o->buf_start = s->buf_start;
    o->buf_cur = s->buf_cur;
    o->buf_end = s->buf_end;
    o->buffer_mask = s->buffer_mask;
}

// Sets the fields a test may change: everything in the state but the
// pointers and the buffer indices.
void dt_stream_set(struct stream *s, const struct dt_stream_state *i)
{
    s->pos = i->pos;
    s->total_unbuffered_read_bytes = i->total_unbuffered_read_bytes;
    s->total_stream_seeks = i->total_stream_seeks;
    s->eof = i->eof;
    s->mode = i->mode;
    s->stream_origin = i->stream_origin;
    s->streaming = i->flags & 1;
    s->seekable = i->flags >> 1 & 1;
    s->fast_skip = i->flags >> 2 & 1;
    s->is_network = i->flags >> 3 & 1;
    s->is_local_fs = i->flags >> 4 & 1;
    s->is_directory = i->flags >> 5 & 1;
    s->is_regular = i->flags >> 6 & 1;
    s->access_references = i->flags >> 7 & 1;
    s->allow_partial_read = i->flags >> 8 & 1;
    s->autoprobed = i->flags >> 9 & 1;
    s->requested_buffer_size = i->requested_buffer_size;
}

// The buffered bytes from buf_start to buf_end, malloc'ed.
uint8_t *dt_stream_ring(struct stream *s, size_t *len)
{
    size_t n = s->buf_end - s->buf_start;
    uint8_t *out = malloc(n + 1);
    for (size_t i = 0; i < n; i++)
        out[i] = s->buffer[(s->buf_start + i) & s->buffer_mask];
    *len = n;
    return out;
}

// which: 0 url, 1 path, 2 info->name, which are not NULL for an open
// stream; 3 demuxer, 4 lavf_type, 5 mime_type, 6 effective_url, which may
// be.
const char *dt_stream_str(struct stream *s, int which)
{
    switch (which) {
    case 0: return s->url;
    case 1: return s->path;
    case 2: return s->info->name;
    case 3: return s->demuxer;
    case 4: return s->lavf_type;
    case 5: return s->mime_type;
    }
    return s->effective_url;
}

int dt_call_fill_buffer(struct stream *s, void *buffer, int max_len)
{
    return s->fill_buffer(s, buffer, max_len);
}

int dt_call_seek(struct stream *s, int64_t pos)
{
    return s->seek(s, pos);
}

int64_t dt_call_get_size(struct stream *s)
{
    return s->get_size(s);
}

int dt_stream_read_char(struct stream *s)
{
    return stream_read_char(s);
}

int64_t dt_stream_tell(struct stream *s)
{
    return stream_tell(s);
}

// stream_read_complete: the length, or -1 for the NULL string. *out is
// malloc'ed unless the result is -1.
int64_t dt_stream_read_complete(struct stream *s, int max_size, uint8_t **out)
{
    struct bstr r = stream_read_complete(s, NULL, max_size);
    *out = NULL;
    if (!r.start)
        return -1;
    *out = malloc(r.len + 1);
    memcpy(*out, r.start, r.len + 1);
    talloc_free(r.start);
    return r.len;
}

// stream_read_file2, as dt_stream_read_complete.
int64_t dt_stream_read_file2(const char *filename, int flags, struct mpv_global *global,
                             int max_size, uint8_t **out)
{
    struct bstr r = stream_read_file2(filename, NULL, flags, global, max_size);
    *out = NULL;
    if (!r.start)
        return -1;
    *out = malloc(r.len + 1);
    memcpy(*out, r.start, r.len + 1);
    talloc_free(r.start);
    return r.len;
}

int64_t dt_stream_read_file(const char *filename, struct mpv_global *global, int max_size,
                            uint8_t **out)
{
    struct bstr r = stream_read_file(filename, NULL, global, max_size);
    *out = NULL;
    if (!r.start)
        return -1;
    *out = malloc(r.len + 1);
    memcpy(*out, r.start, r.len + 1);
    talloc_free(r.start);
    return r.len;
}

// stream_get_proto_list: the names, each followed by a newline, malloc'ed.
char *dt_stream_get_proto_list(bool safe_only)
{
    char **list = stream_get_proto_list(safe_only);
    size_t size = 1;
    for (int i = 0; list[i]; i++)
        size += strlen(list[i]) + 1;
    char *out = malloc(size);
    out[0] = 0;
    for (int i = 0; list[i]; i++) {
        strcat(out, list[i]);
        strcat(out, "\n");
    }
    talloc_free(list);
    return out;
}

struct mp_log *dt_env_log_ptr(struct dt_env *env)
{
    return mp_client_get_log(env->h);
}

void dt_stream_print_proto_list(struct dt_env *env)
{
    stream_print_proto_list(mp_client_get_log(env->h));
}

// mp_url_escape and mp_url_unescape: the result, malloc'ed.
char *dt_mp_url_escape(const char *s, const char *ok)
{
    char *r = mp_url_escape(NULL, s, ok);
    char *out = strdup(r);
    talloc_free(r);
    return out;
}

char *dt_mp_url_unescape(const char *url)
{
    char *r = mp_url_unescape(NULL, url);
    char *out = strdup(r);
    talloc_free(r);
    return out;
}

// parse_byte_size, through the option type as stream_slice.c reaches it.
int dt_parse_byte_size(struct dt_env *env, const char *name, struct bstr param, int64_t *dst)
{
    const struct m_option opt = {
        .type = &m_option_type_byte_size,
    };
    return m_option_parse(mp_client_get_log(env->h), &opt, bstr0(name), param, dst);
}
