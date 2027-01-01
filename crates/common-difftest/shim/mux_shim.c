// What common/recorder.c and common/encode_lavc.c call outside common/.
//
// The tests are linked with --wrap for each function below. While the calling
// thread runs such a test, each call writes itself to the text of av_shim.c,
// and so do the messages, the locks and the logs: one list, in the order of
// the calls. A call fails if the script of av_shim.c says so. The port's host
// in src/mux.rs calls the same functions.
//
// The files are real: libavformat writes them, and the log of a first pass is
// written and read by the stand-in for stream/ below.
#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/crc.h>
#include <libavutil/opt.h>
#include <libavutil/timestamp.h>

#include "common/common.h"
#include "common/encode.h"
#include "common/global.h"
#include "common/msg.h"
#include "demux/packet.h"
#include "demux/packet_pool.h"
#include "misc/bstr.h"
#include "mpv_talloc.h"
#include "options/m_config_frontend.h"
#include "osdep/timer.h"
#include "stream/stream.h"

void dt_av_note(const char *fmt, ...);
bool dt_av_fails(void);
void dt_av_record(uint64_t fail, int cpus);

static _Thread_local struct {
    bool on;
    // Without memory the C calls abort, which only one test wants.
    bool no_memory;
    double now;
    struct mpv_global *global;
    const struct encode_opts *opts;
    const char *home;
} mux;

#define note dt_av_note

// --- the script

// Starts a test on the calling thread. `now` is what mp_time_sec says, and
// `home` what a leading "~" of a path stands for.
void dt_mux_start(uint64_t fail, bool no_memory, struct mpv_global *global,
                  const struct encode_opts *opts, double now, const char *home)
{
    av_log_set_level(AV_LOG_QUIET);
    mux.on = true;
    mux.no_memory = no_memory;
    mux.global = global;
    mux.opts = opts;
    mux.now = now;
    mux.home = home;
    dt_av_record(fail, 1);
}

void dt_mux_stop(void) { mux.on = false; }
void dt_mux_set_now(double now) { mux.now = now; }
bool dt_mux_on(void) { return mux.on; }

// As dt_av_fails, for a call that fails only without memory.
bool dt_mux_no_memory(void)
{
    if (!mux.on || mux.no_memory)
        return dt_av_fails();
    note("\n");
    return false;
}

// buf has AV_TS_MAX_STRING_SIZE bytes.
void dt_av_ts_make_time_string(char *buf, int64_t ts, AVRational tb)
{
    av_ts_make_time_string(buf, ts, &tb);
}

const char *dt_mpv_version(void) { return mpv_version; }

static const char *or_null(const char *s) { return s ? s : "NULL"; }

// --- the logger

static void log_freed(void *log) { note("talloc_free(log %s)\n", (char *)log); }

struct mp_log *dt_mux_log_new(void *ctx, struct mp_log *parent, const char *name)
{
    note("mp_log_new(%s, %s)\n", (char *)parent, name);
    char *log = talloc_strdup(ctx, name);
    talloc_set_destructor(log, log_freed);
    return (struct mp_log *)log;
}

// The call of the port, and its free.
void *dt_mux_port_log(const char *parent, const char *name)
{
    return mp_log_new(NULL, (struct mp_log *)parent, name);
}

void dt_mux_note(const char *text) { note("%s\n", text); }

void dt_mux_msg(const char *log, int lev, const char *text)
{
    note("mp_msg(%s, %d, %s)\n", log, lev, text);
}

void __real_mp_msg_force_stderr(struct mpv_global *global, bool force_stderr);
void __wrap_mp_msg_force_stderr(struct mpv_global *global, bool force_stderr)
{
    if (mux.on)
        note("mp_msg_force_stderr(%d, %d)\n", global == mux.global, force_stderr);
    else
        __real_mp_msg_force_stderr(global, force_stderr);
}

// A global whose log is called `name`, with a pool of packets.
struct mpv_global *dt_mux_global_new(const char *name)
{
    struct mpv_global *global = talloc_zero(NULL, struct mpv_global);
    global->log = (struct mp_log *)talloc_strdup(global, name);
    demux_packet_pool_init(global);
    return global;
}

// --- options/, osdep/ and stream/

static char **copy_list(void *ctx, char **list)
{
    char **copy = NULL;
    int num = 0;
    for (int n = 0; list && list[n]; n++)
        MP_TARRAY_APPEND(ctx, copy, num, talloc_strdup(ctx, list[n]));
    if (copy)
        MP_TARRAY_APPEND(ctx, copy, num, NULL);
    return copy;
}

void *__real_mp_get_config_group(void *ctx, struct mpv_global *global,
                                 const struct m_sub_options *group);
void *__wrap_mp_get_config_group(void *ctx, struct mpv_global *global,
                                 const struct m_sub_options *group)
{
    extern const struct m_sub_options encode_config;
    if (!mux.on)
        return __real_mp_get_config_group(ctx, global, group);
    note("mp_get_config_group(%d, %d)\n", global == mux.global, group == &encode_config);
    struct encode_opts *o = talloc_dup(ctx, mux.opts);
    o->file = talloc_strdup(o, o->file);
    o->format = talloc_strdup(o, o->format);
    o->fopts = copy_list(o, o->fopts);
    o->vcodec = talloc_strdup(o, o->vcodec);
    o->vopts = copy_list(o, o->vopts);
    o->acodec = talloc_strdup(o, o->acodec);
    o->aopts = copy_list(o, o->aopts);
    o->set_metadata = copy_list(o, o->set_metadata);
    o->remove_metadata = copy_list(o, o->remove_metadata);
    return o;
}

// The call of the port.
struct encode_opts *dt_mux_get_opts(struct mpv_global *global)
{
    extern const struct m_sub_options encode_config;
    return mp_get_config_group(NULL, global, &encode_config);
}

double __real_mp_time_sec(void);
double __wrap_mp_time_sec(void)
{
    if (!mux.on)
        return __real_mp_time_sec();
    note("mp_time_sec()\n");
    return mux.now;
}

char *dt_mux_user_path(void *ctx, struct mpv_global *global, const char *path)
{
    note("mp_get_user_path(%d, %s)\n", global == mux.global, path);
    return path[0] == '~' ? talloc_asprintf(ctx, "%s%s", mux.home, path + 1)
                          : talloc_strdup(ctx, path);
}

// A file in place of a `struct stream`.
static struct stream *open_file(const char *name, const char *mode)
{
    return dt_av_fails() ? NULL : (struct stream *)fopen(name, mode);
}

struct stream *__real_stream_create(const char *url, int flags, struct mp_cancel *c,
                                    struct mpv_global *global);
struct stream *__wrap_stream_create(const char *url, int flags, struct mp_cancel *c,
                                    struct mpv_global *global)
{
    if (!mux.on)
        return __real_stream_create(url, flags, c, global);
    note("stream_create(%s, %d, %d, %d)", url, flags, !!c, global == mux.global);
    return open_file(url, "rb");
}

struct bstr __real_stream_read_complete(struct stream *s, void *talloc_ctx, int max_size);
struct bstr __wrap_stream_read_complete(struct stream *s, void *talloc_ctx, int max_size)
{
    if (!mux.on)
        return __real_stream_read_complete(s, talloc_ctx, max_size);
    note("stream_read_complete(%d)", max_size);
    if (dt_av_fails())
        return (struct bstr){0};
    char *text = talloc_zero_size(talloc_ctx, 1 << 16);
    return (struct bstr){(void *)text, fread(text, 1, (1 << 16) - 1, (FILE *)s)};
}

void __real_free_stream(struct stream *s);
void __wrap_free_stream(struct stream *s)
{
    if (!mux.on) {
        __real_free_stream(s);
        return;
    }
    note("free_stream(%d)\n", !!s);
    if (s)
        fclose((FILE *)s);
}

struct stream *__real_open_output_stream(const char *filename, struct mpv_global *global);
struct stream *__wrap_open_output_stream(const char *filename, struct mpv_global *global)
{
    if (!mux.on)
        return __real_open_output_stream(filename, global);
    note("open_output_stream(%s, %d)", filename, global == mux.global);
    return open_file(filename, "wb");
}

int __real_stream_write_buffer(struct stream *s, void *buf, int len);
int __wrap_stream_write_buffer(struct stream *s, void *buf, int len)
{
    if (!mux.on)
        return __real_stream_write_buffer(s, buf, len);
    note("stream_write_buffer(%.*s)\n", len, (char *)buf);
    return fwrite(buf, 1, len, (FILE *)s);
}

// --- demux/

static unsigned crc(const void *data, size_t len)
{
    return data ? av_crc(av_crc_get_table(AV_CRC_32_IEEE), 0, data, len) : 0;
}

static void packet_freed(void *text) { note("talloc_free(packet %s)\n", (char *)text); }

struct demux_packet_pool *__real_demux_packet_pool_get(struct mpv_global *global);
struct demux_packet_pool *__wrap_demux_packet_pool_get(struct mpv_global *global)
{
    if (mux.on)
        note("demux_packet_pool_get(%d)\n", global == mux.global);
    return __real_demux_packet_pool_get(global);
}

struct demux_packet *__real_demux_copy_packet(struct demux_packet_pool *pool,
                                              struct demux_packet *dp);
struct demux_packet *__wrap_demux_copy_packet(struct demux_packet_pool *pool,
                                              struct demux_packet *dp)
{
    if (!mux.on)
        return __real_demux_copy_packet(pool, dp);
    note("demux_copy_packet(%d, %f)", pool == mux.global->packet_pool, dp->pts);
    if (dt_av_fails())
        return NULL;
    // What demux/ calls is not a call of common/.
    mux.on = false;
    struct demux_packet *copy = __real_demux_copy_packet(pool, dp);
    mux.on = true;
    if (copy) {
        void *text = talloc_asprintf(copy, "%f %zu", copy->pts, copy->len);
        talloc_set_destructor(text, packet_freed);
    }
    return copy;
}

// --- libavformat

AVFormatContext *__real_avformat_alloc_context(void);
AVFormatContext *__wrap_avformat_alloc_context(void)
{
    if (!mux.on)
        return __real_avformat_alloc_context();
    note("avformat_alloc_context()");
    return dt_mux_no_memory() ? NULL : __real_avformat_alloc_context();
}

void __real_avformat_free_context(AVFormatContext *s);
void __wrap_avformat_free_context(AVFormatContext *s)
{
    if (mux.on)
        note("avformat_free_context(%d)\n", !!s);
    __real_avformat_free_context(s);
}

const AVOutputFormat *__real_av_guess_format(const char *short_name, const char *filename,
                                             const char *mime_type);
const AVOutputFormat *__wrap_av_guess_format(const char *short_name, const char *filename,
                                             const char *mime_type)
{
    if (!mux.on)
        return __real_av_guess_format(short_name, filename, mime_type);
    note("av_guess_format(%s, %s, %s)", or_null(short_name), filename, or_null(mime_type));
    return dt_av_fails() ? NULL : __real_av_guess_format(short_name, filename, mime_type);
}

int __real_avio_open2(AVIOContext **s, const char *url, int flags, const AVIOInterruptCB *cb,
                      AVDictionary **options);
int __wrap_avio_open2(AVIOContext **s, const char *url, int flags, const AVIOInterruptCB *cb,
                      AVDictionary **options)
{
    if (!mux.on)
        return __real_avio_open2(s, url, flags, cb, options);
    note("avio_open2(%s, %d, %d, %d)", url, flags, !!cb, !!options);
    return dt_av_fails() ? AVERROR(EIO) : __real_avio_open2(s, url, flags, cb, options);
}

int __real_avio_open(AVIOContext **s, const char *url, int flags);
int __wrap_avio_open(AVIOContext **s, const char *url, int flags)
{
    if (!mux.on)
        return __real_avio_open(s, url, flags);
    note("avio_open(%s, %d)", url, flags);
    return dt_av_fails() ? AVERROR(EIO) : __real_avio_open(s, url, flags);
}

int __real_avio_closep(AVIOContext **s);
int __wrap_avio_closep(AVIOContext **s)
{
    if (!mux.on)
        return __real_avio_closep(s);
    note("avio_closep(%d)", !!*s);
    bool fail = dt_av_fails();
    int ret = __real_avio_closep(s);
    return fail ? AVERROR(EIO) : ret;
}

int64_t __real_avio_size(AVIOContext *s);
int64_t __wrap_avio_size(AVIOContext *s)
{
    if (!mux.on)
        return __real_avio_size(s);
    note("avio_size(%d)", !!s);
    return dt_av_fails() ? AVERROR(EIO) : __real_avio_size(s);
}

AVStream *__real_avformat_new_stream(AVFormatContext *s, const AVCodec *c);
AVStream *__wrap_avformat_new_stream(AVFormatContext *s, const AVCodec *c)
{
    if (!mux.on)
        return __real_avformat_new_stream(s, c);
    note("avformat_new_stream(%d)", !!c);
    return dt_mux_no_memory() ? NULL : __real_avformat_new_stream(s, c);
}

static void note_dict(const char *name, const AVDictionary *dict)
{
    const AVDictionaryEntry *e = NULL;
    note("  %s:", name);
    while ((e = av_dict_iterate(dict, e)))
        note(" %s=%s", e->key, e->value);
    note("\n");
}

static void note_parameters(const AVCodecParameters *p)
{
    note("  codecpar: type %d id %d tag %x extradata %d %x format %d size %dx%d sar %d:%d "
         "rate %d channels %d frame %d delay %d\n",
         p->codec_type, p->codec_id, p->codec_tag, p->extradata_size,
         crc(p->extradata, p->extradata_size), p->format, p->width, p->height,
         p->sample_aspect_ratio.num, p->sample_aspect_ratio.den, p->sample_rate,
         p->ch_layout.nb_channels, p->frame_size, p->video_delay);
}

int __real_avformat_write_header(AVFormatContext *s, AVDictionary **options);
int __wrap_avformat_write_header(AVFormatContext *s, AVDictionary **options)
{
    if (!mux.on)
        return __real_avformat_write_header(s, options);
    note("avformat_write_header(%s, %s, %d)\n", s->oformat->name, or_null(s->url), !!s->pb);
    note_dict("metadata", s->metadata);
    for (int n = 0; n < s->nb_streams; n++) {
        AVStream *st = s->streams[n];
        note("  stream %d: time_base %d/%d sar %d:%d\n", st->index, st->time_base.num,
             st->time_base.den, st->sample_aspect_ratio.num, st->sample_aspect_ratio.den);
        note_parameters(st->codecpar);
        note_dict("metadata", st->metadata);
    }
    if (options)
        note_dict("options", *options);
    // Without it some muxers write random numbers.
    s->flags |= AVFMT_FLAG_BITEXACT;
    return dt_av_fails() ? AVERROR(EINVAL) : __real_avformat_write_header(s, options);
}

int __real_av_write_trailer(AVFormatContext *s);
int __wrap_av_write_trailer(AVFormatContext *s)
{
    if (!mux.on)
        return __real_av_write_trailer(s);
    note("av_write_trailer()");
    bool fail = dt_av_fails();
    int ret = __real_av_write_trailer(s);
    return fail ? AVERROR(EIO) : ret;
}

static void note_av_packet(const char *name, const AVPacket *p)
{
    note("%s(stream %d pts %lld dts %lld duration %lld size %d flags %x time_base %d/%d "
         "data %x side_data %d)",
         name, p->stream_index, (long long)p->pts, (long long)p->dts, (long long)p->duration,
         p->size, p->flags, p->time_base.num, p->time_base.den, crc(p->data, p->size),
         p->side_data_elems);
}

void __real_av_packet_unref(AVPacket *pkt);
int __real_av_interleaved_write_frame(AVFormatContext *s, AVPacket *pkt);
int __wrap_av_interleaved_write_frame(AVFormatContext *s, AVPacket *pkt)
{
    if (!mux.on)
        return __real_av_interleaved_write_frame(s, pkt);
    note_av_packet("av_interleaved_write_frame", pkt);
    if (!dt_av_fails())
        return __real_av_interleaved_write_frame(s, pkt);
    __real_av_packet_unref(pkt);
    return AVERROR(EIO);
}

const AVOutputFormat *__real_av_muxer_iterate(void **opaque);
const AVOutputFormat *__wrap_av_muxer_iterate(void **opaque)
{
    if (!mux.on)
        return __real_av_muxer_iterate(opaque);
    note("av_muxer_iterate(%p)", *opaque);
    return dt_av_fails() ? NULL : __real_av_muxer_iterate(opaque);
}

enum AVCodecID __real_av_guess_codec(const AVOutputFormat *fmt, const char *short_name,
                                     const char *filename, const char *mime_type,
                                     enum AVMediaType type);
enum AVCodecID __wrap_av_guess_codec(const AVOutputFormat *fmt, const char *short_name,
                                     const char *filename, const char *mime_type,
                                     enum AVMediaType type)
{
    if (!mux.on)
        return __real_av_guess_codec(fmt, short_name, filename, mime_type, type);
    note("av_guess_codec(%s, %s, %s, %s, %d)\n", fmt->name, or_null(short_name), filename,
         or_null(mime_type), type);
    return __real_av_guess_codec(fmt, short_name, filename, mime_type, type);
}

enum AVCodecID __real_av_codec_get_id(const struct AVCodecTag *const *tags, unsigned tag);
enum AVCodecID __wrap_av_codec_get_id(const struct AVCodecTag *const *tags, unsigned tag)
{
    if (mux.on)
        note("av_codec_get_id(%p, %x)\n", tags, tag);
    return __real_av_codec_get_id(tags, tag);
}

char *__real_av_strdup(const char *s);
char *__wrap_av_strdup(const char *s)
{
    if (!mux.on)
        return __real_av_strdup(s);
    note("av_strdup(%s)", s);
    return dt_mux_no_memory() ? NULL : __real_av_strdup(s);
}

// --- libavcodec

AVPacket *__real_av_packet_alloc(void);
AVPacket *__wrap_av_packet_alloc(void)
{
    if (!mux.on)
        return __real_av_packet_alloc();
    note("av_packet_alloc()");
    return dt_mux_no_memory() ? NULL : __real_av_packet_alloc();
}

AVPacket *__real_av_packet_clone(const AVPacket *src);
AVPacket *__wrap_av_packet_clone(const AVPacket *src)
{
    if (!mux.on)
        return __real_av_packet_clone(src);
    note_av_packet("av_packet_clone", src);
    return dt_av_fails() ? NULL : __real_av_packet_clone(src);
}

const AVCodec *__real_avcodec_find_encoder(enum AVCodecID id);
const AVCodec *__wrap_avcodec_find_encoder(enum AVCodecID id)
{
    if (!mux.on)
        return __real_avcodec_find_encoder(id);
    note("avcodec_find_encoder(%d)", id);
    return dt_av_fails() ? NULL : __real_avcodec_find_encoder(id);
}

const AVCodec *__real_avcodec_find_encoder_by_name(const char *name);
const AVCodec *__wrap_avcodec_find_encoder_by_name(const char *name)
{
    if (!mux.on)
        return __real_avcodec_find_encoder_by_name(name);
    note("avcodec_find_encoder_by_name(%s)", name);
    return dt_av_fails() ? NULL : __real_avcodec_find_encoder_by_name(name);
}

AVCodecContext *__real_avcodec_alloc_context3(const AVCodec *codec);
AVCodecContext *__wrap_avcodec_alloc_context3(const AVCodec *codec)
{
    if (!mux.on)
        return __real_avcodec_alloc_context3(codec);
    note("avcodec_alloc_context3(%s)", codec ? codec->name : "NULL");
    return dt_mux_no_memory() ? NULL : __real_avcodec_alloc_context3(codec);
}

void __real_avcodec_free_context(AVCodecContext **avctx);
void __wrap_avcodec_free_context(AVCodecContext **avctx)
{
    if (mux.on)
        note("avcodec_free_context(%d)\n", !!*avctx);
    __real_avcodec_free_context(avctx);
}

void __real_av_free(void *ptr);
void __wrap_av_free(void *ptr)
{
    if (mux.on)
        note("av_free(%d)\n", !!ptr);
    __real_av_free(ptr);
}

const AVOption *__real_av_opt_next(const void *obj, const AVOption *prev);

// Every option of the context that does not have its default value.
static void note_options(AVCodecContext *c)
{
    for (void *obj = c, *prev = NULL; obj; obj = prev = av_opt_child_next(c, prev)) {
        const AVOption *o = NULL;
        while ((o = __real_av_opt_next(obj, o))) {
            uint8_t *val = NULL;
            if (o->type == AV_OPT_TYPE_CONST || av_opt_is_set_to_default(obj, o) != 0)
                continue;
            if (av_opt_get(obj, o->name, 0, &val) >= 0)
                note(" %s=%s", o->name, or_null((char *)val));
            __real_av_free(val);
        }
    }
}

int __real_avcodec_open2(AVCodecContext *avctx, const AVCodec *codec, AVDictionary **options);
int __wrap_avcodec_open2(AVCodecContext *avctx, const AVCodec *codec, AVDictionary **options)
{
    if (!mux.on)
        return __real_avcodec_open2(avctx, codec, options);
    note("avcodec_open2(%s, %d, flags %x strict %d stats_in %s", codec->name, !!options,
         avctx->flags, avctx->strict_std_compliance, or_null(avctx->stats_in));
    note_options(avctx);
    return dt_av_fails() ? AVERROR(EINVAL) : __real_avcodec_open2(avctx, codec, options);
}

int __real_avcodec_parameters_from_context(AVCodecParameters *par, const AVCodecContext *c);
int __wrap_avcodec_parameters_from_context(AVCodecParameters *par, const AVCodecContext *c)
{
    if (!mux.on)
        return __real_avcodec_parameters_from_context(par, c);
    note("avcodec_parameters_from_context()");
    return dt_av_fails() ? AVERROR(ENOMEM) : __real_avcodec_parameters_from_context(par, c);
}

int __real_avcodec_send_frame(AVCodecContext *avctx, const AVFrame *frame);
int __wrap_avcodec_send_frame(AVCodecContext *avctx, const AVFrame *frame)
{
    if (!mux.on)
        return __real_avcodec_send_frame(avctx, frame);
    if (frame)
        note("avcodec_send_frame(%lld)", (long long)frame->pts);
    else
        note("avcodec_send_frame(NULL)");
    return dt_av_fails() ? AVERROR(EINVAL) : __real_avcodec_send_frame(avctx, frame);
}

int __real_avcodec_receive_packet(AVCodecContext *avctx, AVPacket *avpkt);
int __wrap_avcodec_receive_packet(AVCodecContext *avctx, AVPacket *avpkt)
{
    if (!mux.on)
        return __real_avcodec_receive_packet(avctx, avpkt);
    note("avcodec_receive_packet()");
    if (dt_av_fails())
        return AVERROR(EINVAL);
    int ret = __real_avcodec_receive_packet(avctx, avpkt);
    note("  %d %s\n", ret, or_null(avctx->stats_out));
    return ret;
}

int __real_avcodec_is_open(AVCodecContext *s);
int __wrap_avcodec_is_open(AVCodecContext *s)
{
    if (mux.on)
        note("avcodec_is_open()\n");
    return __real_avcodec_is_open(s);
}

// --- the fields that the port reads and writes

const AVOutputFormat *dt_muxer_oformat(AVFormatContext *s) { return s->oformat; }
void dt_muxer_set_oformat(AVFormatContext *s, const AVOutputFormat *f) { s->oformat = f; }
AVIOContext **dt_muxer_pb(AVFormatContext *s) { return &s->pb; }
AVDictionary **dt_muxer_metadata(AVFormatContext *s) { return &s->metadata; }
const char *dt_muxer_url(AVFormatContext *s) { return s->url; }
AVStream *dt_muxer_stream(AVFormatContext *s, int index) { return s->streams[index]; }

void dt_muxer_set_url(AVFormatContext *s, const char *url)
{
    s->url = __real_av_strdup(url);
}

int dt_stream_index(AVStream *st) { return st->index; }
AVCodecParameters *dt_stream_codecpar(AVStream *st) { return st->codecpar; }
int dt_stream_codec_type(AVStream *st) { return st->codecpar->codec_type; }
void dt_stream_set_codec_type(AVStream *st, int type) { st->codecpar->codec_type = type; }
AVRational dt_stream_time_base(AVStream *st) { return st->time_base; }
void dt_stream_set_time_base(AVStream *st, AVRational tb) { st->time_base = tb; }
void dt_stream_set_sar(AVStream *st, AVRational sar) { st->sample_aspect_ratio = sar; }
AVDictionary **dt_stream_metadata(AVStream *st) { return &st->metadata; }

void dt_stream_set_extradata(AVStream *st, const uint8_t *data, size_t len, int size)
{
    st->codecpar->extradata = av_memdup(data, len);
    st->codecpar->extradata_size = size;
}

int dt_avctx_flags(AVCodecContext *c) { return c->flags; }
void dt_avctx_set_flags(AVCodecContext *c, int flags) { c->flags = flags; }
void dt_avctx_set_stats_in(AVCodecContext *c, char *text) { c->stats_in = text; }
const char *dt_avctx_stats_out(AVCodecContext *c) { return c->stats_out; }
void dt_avctx_set_strict(AVCodecContext *c, int v) { c->strict_std_compliance = v; }
AVRational dt_avctx_time_base(AVCodecContext *c) { return c->time_base; }
