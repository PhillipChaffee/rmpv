// libavformat for the port's side of the tests: what src/lavf.rs installs
// as the port's stand-in for the library (rmpv_stream::avio), so that both
// sides of a test run the same libavformat. Each function is one call of
// the library, with strings and dictionaries in a form Rust can read.

#include <stdlib.h>
#include <string.h>

#include <libavformat/avformat.h>
#include <libavformat/avio.h>
#include <libavutil/dict.h>
#include <libavutil/opt.h>

#include "common/av_common.h"
#include "common/global.h"
#include "common/tags.h"
#include "mpv_talloc.h"
#include "stream/stream.h"

// A list of C strings as one malloc'ed block: each string with its NUL,
// and an empty string at the end.
static char *dt_join(char **list)
{
    size_t size = 1;
    for (int i = 0; list[i]; i++)
        size += strlen(list[i]) + 1;
    char *out = calloc(1, size), *at = out;
    for (int i = 0; list[i]; i++) {
        strcpy(at, list[i]);
        at += strlen(list[i]) + 1;
    }
    return out;
}

char *dt_av_protocols(void)
{
    char **list = mp_get_lavf_protocols();
    char *out = dt_join(list);
    talloc_free(list);
    return out;
}

char *dt_av_demuxers(void)
{
    char **list = mp_get_lavf_demuxers();
    char *out = dt_join(list);
    talloc_free(list);
    return out;
}

// av_dict_set(.., 0) for each of the n pairs of kv, in order.
AVDictionary *dt_av_dict(const char *const *kv, int n)
{
    AVDictionary *dict = NULL;
    for (int i = 0; i < n; i++)
        av_dict_set(&dict, kv[2 * i], kv[2 * i + 1], 0);
    return dict;
}

int dt_av_dict_count(const AVDictionary *dict)
{
    return av_dict_count(dict);
}

// Entry n in the order of the dictionary; which: 0 key, 1 value.
const char *dt_av_dict_entry(const AVDictionary *dict, int n, int which)
{
    const AVDictionaryEntry *t = NULL;
    for (int i = 0; i <= n; i++)
        t = av_dict_get(dict, "", t, AV_DICT_IGNORE_SUFFIX);
    return which ? t->value : t->key;
}

void dt_av_dict_free(AVDictionary *dict)
{
    av_dict_free(&dict);
}

int dt_avio_open2(AVIOContext **avio, const char *url, int flags, int (*callback)(void *),
                  void *opaque, AVDictionary **dict)
{
    AVIOInterruptCB cb = {
        .callback = callback,
        .opaque = opaque,
    };
    return avio_open2(avio, url, flags, &cb, dict);
}

int dt_avio_read_partial(AVIOContext *avio, unsigned char *buf, int size)
{
    return avio_read_partial(avio, buf, size);
}

void dt_avio_write(AVIOContext *avio, const unsigned char *buf, int size)
{
    avio_write(avio, buf, size);
}

void dt_avio_flush(AVIOContext *avio) { avio_flush(avio); }
int dt_avio_error(AVIOContext *avio) { return avio->error; }
int64_t dt_avio_seek(AVIOContext *avio, int64_t offset, int whence)
{
    return avio_seek(avio, offset, whence);
}
int64_t dt_avio_size(AVIOContext *avio) { return avio_size(avio); }
int dt_avio_close(AVIOContext *avio) { return avio_close(avio); }
int64_t dt_avio_seek_time(AVIOContext *avio, int stream_index, int64_t timestamp, int flags)
{
    return avio_seek_time(avio, stream_index, timestamp, flags);
}
int dt_avio_has_av_class(AVIOContext *avio) { return !!avio->av_class; }
int dt_avio_seekable(AVIOContext *avio) { return avio->seekable; }
int dt_avio_has_read_seek(AVIOContext *avio) { return !!avio->read_seek; }

// av_opt_get with AV_OPT_SEARCH_CHILDREN: *out is malloc'ed, or NULL.
int dt_av_opt_get(AVIOContext *avio, const char *name, char **out)
{
    uint8_t *val = NULL;
    int r = av_opt_get(avio, name, AV_OPT_SEARCH_CHILDREN, &val);
    *out = r >= 0 && val ? strdup((char *)val) : NULL;
    if (r >= 0)
        av_free(val);
    return r;
}

int dt_av_opt_set(AVIOContext *avio, const char *name, const char *val)
{
    return av_opt_set(avio, name, val, AV_OPT_SEARCH_CHILDREN);
}

// The protocol name as control() of stream_lavf.c finds it; NULL if it
// finds none.
const char *dt_avio_protocol_name(AVIOContext *avio)
{
    const char *proto = NULL;
    if (avio->av_class && avio->av_class->child_next) {
        void *child = avio->av_class->child_next(avio, NULL);
        AVClass *cl = child ? *(AVClass **)child : NULL;
        if (cl && cl->item_name)
            proto = cl->item_name(child);
    }
    return proto;
}

// mp_setup_av_network_options on *dict, which the caller made and frees.
// target_fmt may be NULL.
void dt_setup_av_network_options(AVDictionary **dict, const char *target_fmt,
                                 struct mpv_global *global, struct mp_log *log)
{
    mp_setup_av_network_options(dict, target_fmt, global, log);
}

// stream_control with a struct stream_avseek, STREAM_CTRL_HAS_AVSEEK or
// STREAM_CTRL_GET_METADATA. For the last, *tags is the result the caller
// frees with talloc_free, or NULL.
int dt_lavf_control(struct stream *s, int cmd, int stream_index, int64_t timestamp, int flags,
                    struct mp_tags **tags)
{
    struct stream_avseek avseek = {stream_index, timestamp, flags};
    *tags = NULL;
    void *arg = cmd == STREAM_CTRL_AVSEEK ? (void *)&avseek
              : cmd == STREAM_CTRL_GET_METADATA ? (void *)tags : NULL;
    return stream_control(s, cmd, arg);
}
