// What the tests of common/av_common.c need from C.
//
// The calls into FFmpeg. The tests are linked with --wrap for each function
// below, so a call from mpv or from a test reaches __wrap_* here. While the
// calling thread records, the call and its arguments are stored, and it
// fails, as it does without memory or for an unknown name, if its bit in the
// mask `fail` is set; otherwise it goes on to FFmpeg. The port's library in
// src/av.rs calls the same functions, so both sides are recorded in one way.
//
// The structs that Rust cannot lay out: mp_codec_params, demux_packet and
// AVCodecContext, passed as flat copies.
#include <limits.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/channel_layout.h>
#include <libavutil/cpu.h>
#include <libavutil/opt.h>

#include "common/av_common.h"
#include "common/common.h"
#include "demux/packet.h"
#include "demux/stheader.h"
#include "mpv_talloc.h"

static _Thread_local struct {
    FILE *out;
    char *text;
    size_t len;
    uint64_t fail;
    int cpus;
} rec;

static void note(const char *fmt, ...)
{
    va_list va;
    va_start(va, fmt);
    if (rec.out)
        vfprintf(rec.out, fmt, va);
    va_end(va);
}

// The same for the other shims.
void dt_av_note(const char *fmt, ...)
{
    va_list va;
    va_start(va, fmt);
    if (rec.out)
        vfprintf(rec.out, fmt, va);
    va_end(va);
}

bool dt_av_recording(void) { return rec.out; }

// Whether this call is to fail: the next bit of the mask.
static bool fails(void)
{
    bool fail = rec.out && (rec.fail & 1);
    rec.fail >>= 1;
    note(fail ? " fails\n" : "\n");
    return fail;
}

// The same for the other shims.
bool dt_av_fails(void) { return fails(); }

bool dt_mux_on(void);
bool dt_mux_no_memory(void);

// Starts recording on the calling thread. `cpus` is what av_cpu_count then
// returns.
void dt_av_record(uint64_t fail, int cpus)
{
    rec.out = open_memstream(&rec.text, &rec.len);
    rec.fail = fail;
    rec.cpus = cpus;
}

// Stops recording. Returns the malloc'ed text.
char *dt_av_recorded(void)
{
    fclose(rec.out);
    rec.out = NULL;
    return rec.text;
}

AVCodecParameters *__real_avcodec_parameters_alloc(void);
AVCodecParameters *__wrap_avcodec_parameters_alloc(void)
{
    note("avcodec_parameters_alloc()");
    return dt_mux_no_memory() ? NULL : __real_avcodec_parameters_alloc();
}

int __real_avcodec_parameters_copy(AVCodecParameters *dst, const AVCodecParameters *src);
int __wrap_avcodec_parameters_copy(AVCodecParameters *dst, const AVCodecParameters *src)
{
    note("avcodec_parameters_copy(type %d, id %d)", src->codec_type, src->codec_id);
    return dt_mux_no_memory() ? AVERROR(ENOMEM) : __real_avcodec_parameters_copy(dst, src);
}

int __real_avcodec_parameters_to_context(AVCodecContext *c, const AVCodecParameters *par);
int __wrap_avcodec_parameters_to_context(AVCodecContext *c, const AVCodecParameters *par)
{
    note("avcodec_parameters_to_context(type %d, id %d)", par->codec_type, par->codec_id);
    return fails() ? AVERROR(ENOMEM) : __real_avcodec_parameters_to_context(c, par);
}

void *__real_av_mallocz(size_t size);
void *__wrap_av_mallocz(size_t size)
{
    if (!rec.out)
        return __real_av_mallocz(size);
    note("av_mallocz(%zu)", size);
    return fails() ? NULL : __real_av_mallocz(size);
}

// Except in the tests of mux_shim.c the buffers are borrowed, so a packet that
// still has them is a bug of the caller; the record shows it, and they are not
// freed.
static void note_packet(const char *name, AVPacket *pkt)
{
    if (!rec.out)
        return;
    if (!pkt) {
        note("%s(NULL)\n", name);
        return;
    }
    note("%s(buf %d, side_data %d %d)\n", name, !!pkt->buf, !!pkt->side_data,
         pkt->side_data_elems);
    if (dt_mux_on())
        return;
    pkt->buf = NULL;
    pkt->side_data = NULL;
    pkt->side_data_elems = 0;
}

void __real_av_packet_unref(AVPacket *pkt);
void __wrap_av_packet_unref(AVPacket *pkt)
{
    note_packet("av_packet_unref", pkt);
    __real_av_packet_unref(pkt);
}

void __real_av_packet_free(AVPacket **pkt);
void __wrap_av_packet_free(AVPacket **pkt)
{
    note_packet("av_packet_free", *pkt);
    __real_av_packet_free(pkt);
}

int __real_av_cpu_count(void);
int __wrap_av_cpu_count(void)
{
    note("av_cpu_count()\n");
    return rec.out ? rec.cpus : __real_av_cpu_count();
}

const AVCodec *__real_av_codec_iterate(void **opaque);
const AVCodec *__wrap_av_codec_iterate(void **opaque)
{
    note("av_codec_iterate(%p)", *opaque);
    return fails() ? NULL : __real_av_codec_iterate(opaque);
}

const AVInputFormat *__real_av_demuxer_iterate(void **opaque);
const AVInputFormat *__wrap_av_demuxer_iterate(void **opaque)
{
    note("av_demuxer_iterate(%p)", *opaque);
    return fails() ? NULL : __real_av_demuxer_iterate(opaque);
}

const char *__real_avio_enum_protocols(void **opaque, int output);
const char *__wrap_avio_enum_protocols(void **opaque, int output)
{
    note("avio_enum_protocols(%p, %d)", *opaque, output);
    return fails() ? NULL : __real_avio_enum_protocols(opaque, output);
}

const AVCodecDescriptor *__real_avcodec_descriptor_get(enum AVCodecID id);
const AVCodecDescriptor *__wrap_avcodec_descriptor_get(enum AVCodecID id)
{
    note("avcodec_descriptor_get(%d)", id);
    return fails() ? NULL : __real_avcodec_descriptor_get(id);
}

const AVCodecDescriptor *__real_avcodec_descriptor_get_by_name(const char *name);
const AVCodecDescriptor *__wrap_avcodec_descriptor_get_by_name(const char *name)
{
    note("avcodec_descriptor_get_by_name(%s)", name);
    return fails() ? NULL : __real_avcodec_descriptor_get_by_name(name);
}

const AVCodec *__real_avcodec_find_decoder(enum AVCodecID id);
const AVCodec *__wrap_avcodec_find_decoder(enum AVCodecID id)
{
    note("avcodec_find_decoder(%d)", id);
    return fails() ? NULL : __real_avcodec_find_decoder(id);
}

const AVCodec *__real_avcodec_find_decoder_by_name(const char *name);
const AVCodec *__wrap_avcodec_find_decoder_by_name(const char *name)
{
    note("avcodec_find_decoder_by_name(%s)", name);
    return fails() ? NULL : __real_avcodec_find_decoder_by_name(name);
}

const char *__real_av_get_profile_name(const AVCodec *codec, int profile);
const char *__wrap_av_get_profile_name(const AVCodec *codec, int profile)
{
    note("av_get_profile_name(%s, %d)", codec->name, profile);
    return fails() ? NULL : __real_av_get_profile_name(codec, profile);
}

const char *__real_avcodec_profile_name(enum AVCodecID codec_id, int profile);
const char *__wrap_avcodec_profile_name(enum AVCodecID codec_id, int profile)
{
    note("avcodec_profile_name(%d, %d)", codec_id, profile);
    return fails() ? NULL : __real_avcodec_profile_name(codec_id, profile);
}

const AVOption *__real_av_opt_next(const void *obj, const AVOption *prev);
const AVOption *__wrap_av_opt_next(const void *obj, const AVOption *prev)
{
    note("av_opt_next(%s)", prev ? prev->name : "NULL");
    return fails() ? NULL : __real_av_opt_next(obj, prev);
}

int __real_av_opt_set(void *obj, const char *name, const char *val, int search_flags);
int __wrap_av_opt_set(void *obj, const char *name, const char *val, int search_flags)
{
    note("av_opt_set(%s, %s, %d)", name, val, search_flags);
    return fails() ? AVERROR(ENOMEM) : __real_av_opt_set(obj, name, val, search_flags);
}

void __real_av_free(void *ptr);
void dt_av_free(void *ptr) { __real_av_free(ptr); }
void dt_av_parameters_free(AVCodecParameters *par) { avcodec_parameters_free(&par); }

// Frees what avcodec_parameters_copy allocated for a `par` that is not on
// the heap of FFmpeg.
void dt_av_parameters_clear(AVCodecParameters *par)
{
    AVCodecParameters *heap = __real_avcodec_parameters_alloc();
    *heap = *par;
    avcodec_parameters_free(&heap);
}

// --- AVCodecContext

// A context for the decoder or encoder `codec`, NULL for none, with the
// descriptor of its codec as avcodec_open2 sets it.
AVCodecContext *dt_avctx_new(const AVCodec *codec, int profile, int codec_type, int codec_id)
{
    // Options are set to bad values on purpose.
    av_log_set_level(AV_LOG_QUIET);
    AVCodecContext *c = avcodec_alloc_context3(codec);
    c->profile = profile;
    if (!codec) {
        c->codec_type = codec_type;
        c->codec_id = codec_id;
    }
    c->codec_descriptor = __real_avcodec_descriptor_get(c->codec_id);
    return c;
}

void dt_avctx_free(AVCodecContext *c) { avcodec_free_context(&c); }
int dt_avctx_codec_type(AVCodecContext *c) { return c->codec_type; }
void dt_avctx_set_codec_type(AVCodecContext *c, int v) { c->codec_type = v; }
int dt_avctx_codec_id(AVCodecContext *c) { return c->codec_id; }
void dt_avctx_set_codec_id(AVCodecContext *c, int v) { c->codec_id = v; }
int dt_avctx_thread_count(AVCodecContext *c) { return c->thread_count; }
void dt_avctx_set_thread_count(AVCodecContext *c, int v) { c->thread_count = v; }
int dt_avctx_profile(AVCodecContext *c) { return c->profile; }
const AVCodec *dt_avctx_codec(AVCodecContext *c) { return c->codec; }
const AVCodecDescriptor *dt_avctx_codec_descriptor(AVCodecContext *c)
{
    return c->codec_descriptor;
}

// What the context says of its codec, and the value of each of its options
// with those of its children, as malloc'ed text.
char *dt_avctx_show(AVCodecContext *c)
{
    char *text = NULL;
    size_t len = 0;
    FILE *f = open_memstream(&text, &len);
    AVCodecParameters *par = __real_avcodec_parameters_alloc();
    avcodec_parameters_from_context(par, c);
    fprintf(f, "type %d id %d tag %u size %dx%d rate %d align %d channels %d mask %llx extra ",
            c->codec_type, c->codec_id, c->codec_tag, par->width, par->height, par->sample_rate,
            par->block_align, par->ch_layout.nb_channels, (long long)par->ch_layout.u.mask);
    for (int n = 0; n < par->extradata_size; n++)
        fprintf(f, "%02x", par->extradata[n]);
    avcodec_parameters_free(&par);
    for (void *obj = c, *prev = NULL; obj; obj = prev = av_opt_child_next(c, prev)) {
        const AVOption *o = NULL;
        while ((o = __real_av_opt_next(obj, o))) {
            uint8_t *val = NULL;
            if (o->type != AV_OPT_TYPE_CONST && av_opt_get(obj, o->name, 0, &val) >= 0)
                fprintf(f, "\n%s=%s", o->name, val ? (char *)val : "NULL");
            av_free(val);
        }
    }
    fclose(f);
    return text;
}

// --- struct mp_codec_params

struct dt_codec_params {
    const char *codec, *codec_desc, *codec_profile, *decoder, *decoder_desc;
    unsigned char *extradata;
    struct AVCodecParameters *lav_codecpar;
    double fps;
    int type;
    unsigned int codec_tag;
    int extradata_size;
    int native_tb_num, native_tb_den;
    int samplerate, block_align, disp_w, disp_h, bits_per_coded_sample, bitrate;
    bool reliable_fps;
    struct mp_chmap channels;
};

static struct mp_codec_params from_flat(const struct dt_codec_params *in)
{
    return (struct mp_codec_params){
        .codec = in->codec,
        .codec_desc = in->codec_desc,
        .codec_profile = in->codec_profile,
        .decoder = in->decoder,
        .decoder_desc = in->decoder_desc,
        .extradata = in->extradata,
        .lav_codecpar = in->lav_codecpar,
        .fps = in->fps,
        .type = in->type,
        .codec_tag = in->codec_tag,
        .extradata_size = in->extradata_size,
        .native_tb_num = in->native_tb_num,
        .native_tb_den = in->native_tb_den,
        .samplerate = in->samplerate,
        .block_align = in->block_align,
        .disp_w = in->disp_w,
        .disp_h = in->disp_h,
        .bits_per_coded_sample = in->bits_per_coded_sample,
        .bitrate = in->bitrate,
        .reliable_fps = in->reliable_fps,
        .channels = in->channels,
    };
}

AVCodecParameters *dt_mp_codec_params_to_av(const struct dt_codec_params *in)
{
    struct mp_codec_params c = from_flat(in);
    return mp_codec_params_to_av(&c);
}

int dt_mp_set_avctx_codec_headers(AVCodecContext *avctx, const struct dt_codec_params *in)
{
    struct mp_codec_params c = from_flat(in);
    return mp_set_avctx_codec_headers(avctx, &c);
}

AVRational dt_mp_get_codec_timebase(const struct dt_codec_params *in)
{
    struct mp_codec_params c = from_flat(in);
    return mp_get_codec_timebase(&c);
}

// Writes the strings that the C functions set back to `in`.
static void strings_back(struct dt_codec_params *in, const struct mp_codec_params *c)
{
    in->codec = c->codec;
    in->codec_desc = c->codec_desc;
    in->codec_profile = c->codec_profile;
    in->decoder = c->decoder;
    in->decoder_desc = c->decoder_desc;
}

void dt_mp_codec_info_from_av(const AVCodecContext *avctx, struct dt_codec_params *in)
{
    struct mp_codec_params c = from_flat(in);
    mp_codec_info_from_av(avctx, &c);
    strings_back(in, &c);
}

void dt_mp_codec_info_from_avcodecpar(const AVCodecParameters *par, struct dt_codec_params *in)
{
    struct mp_codec_params c = from_flat(in);
    mp_codec_info_from_avcodecpar(par, &c);
    strings_back(in, &c);
}

// --- struct demux_packet

struct dt_demux_packet {
    double pts, dts, duration;
    unsigned char *buffer;
    size_t len;
    AVPacket *avpacket;
    bool keyframe;
};

void dt_mp_set_av_packet(AVPacket *dst, const struct dt_demux_packet *in, AVRational *tb)
{
    struct demux_packet mpkt = {0};
    if (in) {
        mpkt.pts = in->pts;
        mpkt.dts = in->dts;
        mpkt.duration = in->duration;
        mpkt.buffer = in->buffer;
        mpkt.len = in->len;
        mpkt.avpacket = in->avpacket;
        mpkt.keyframe = in->keyframe;
    }
    mp_set_av_packet(dst, in ? &mpkt : NULL, tb);
}

// A packet with a copy of `data`, and a piece of side data if `side_data`.
struct demux_packet *dt_demux_packet_from(void *data, size_t len, bool side_data)
{
    struct demux_packet *dp = new_demux_packet_from(NULL, data, len);
    if (side_data)
        demux_packet_set_padding(dp, 1, 2);
    return dp;
}

void dt_demux_packet_get(const struct demux_packet *dp, struct dt_demux_packet *out)
{
    *out = (struct dt_demux_packet){
        .pts = dp->pts,
        .dts = dp->dts,
        .duration = dp->duration,
        .buffer = dp->buffer,
        .len = dp->len,
        .avpacket = dp->avpacket,
        .keyframe = dp->keyframe,
    };
}

void dt_demux_packet_set(struct demux_packet *dp, const struct dt_demux_packet *in)
{
    dp->pts = in->pts;
    dp->dts = in->dts;
    dp->duration = in->duration;
    dp->keyframe = in->keyframe;
}

// demux_copy_packet of a packet that the port has as `in`.
struct demux_packet *dt_demux_copy_packet(struct demux_packet_pool *pool,
                                          const struct dt_demux_packet *in)
{
    struct demux_packet dp = {
        .pts = in->pts,
        .dts = in->dts,
        .duration = in->duration,
        .buffer = in->buffer,
        .len = in->len,
        .avpacket = in->avpacket,
        .keyframe = in->keyframe,
    };
    return demux_copy_packet(pool, &dp);
}

// A stream that lives as long as what `in` points to.
struct sh_stream *dt_sh_stream_new(int type, const struct dt_codec_params *in)
{
    struct sh_stream *sh = talloc_zero(NULL, struct sh_stream);
    sh->type = type;
    sh->codec = talloc(sh, struct mp_codec_params);
    *sh->codec = from_flat(in);
    return sh;
}

// A packet on the heap of FFmpeg with the fields of `in`, which
// mp_free_av_packet frees.
AVPacket *__real_av_packet_alloc(void);
AVPacket *dt_av_packet_new(const AVPacket *in)
{
    AVPacket *pkt = __real_av_packet_alloc();
    *pkt = *in;
    return pkt;
}

// --- inline functions of libavutil

double dt_av_q2d(AVRational a) { return av_q2d(a); }
AVRational dt_av_inv_q(AVRational a) { return av_inv_q(a); }
