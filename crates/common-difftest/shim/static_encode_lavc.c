// The static functions of common/encode_lavc.c, and the state of a context
// and of an encoder as text. src/mux.rs writes the same text for the port.
#include "common/encode_lavc.c"

void dt_enc_maybe_init_muxer(struct encode_lavc_context *ctx) { maybe_init_muxer(ctx); }

// The index of the stream, -1 for NULL.
int dt_enc_find_mux_stream(struct encode_lavc_context *ctx, int codec_type)
{
    struct mux_stream *s = find_mux_stream(ctx, codec_type);
    return s ? s->index : -1;
}

// Calls encode_lavc_add_stream with what `enc` has in `info`. Returns whether
// it set a stream, and leaves `enc` as it was.
bool dt_enc_add_stream(struct encode_lavc_context *ctx, AVRational timebase,
                       AVCodecParameters *codecpar)
{
    struct encoder_context enc = {.info = {.timebase = timebase, .codecpar = codecpar}};
    encode_lavc_add_stream(&enc, ctx, &enc.info);
    return enc.mux_stream;
}

void dt_enc_add_packet(struct encoder_context *p, AVPacket *pkt)
{
    encode_lavc_add_packet(p->mux_stream, pkt);
}

void dt_enc_printoptions(struct mp_log *log, const void *obj, const char *indent,
                         const char *subindent, const char *unit, int filter_and, int filter_eq)
{
    encode_lavc_printoptions(log, obj, indent, subindent, unit, filter_and, filter_eq);
}

const AVCodec *dt_enc_find_codec_for(struct encode_lavc_context *ctx, int type, bool *used_auto)
{
    return find_codec_for(ctx, type, used_auto);
}

void dt_enc_2pass_prepare(struct encoder_context *p) { encoder_2pass_prepare(p); }

// As the compiled sub-option group has it: `copy_metadata` and whether
// everything else is 0.
bool dt_enc_defaults(bool *others_zero)
{
    struct encode_opts opts = *(const struct encode_opts *)encode_config.defaults;
    bool copy_metadata = opts.copy_metadata;
    opts.copy_metadata = false;
    *others_zero = true;
    for (size_t n = 0; n < sizeof(opts); n++)
        *others_zero &= !((const char *)&opts)[n];
    return copy_metadata;
}

// What a test sets that only the players of audio and video change.
void dt_enc_set_state(struct encode_lavc_context *ctx, const int64_t ints[3],
                      const double dbls[4])
{
    struct encode_priv *p = ctx->priv;
    p->abytes = ints[0];
    p->vbytes = ints[1];
    p->frames = ints[2];
    p->t0 = dbls[0];
    p->audioseconds = dbls[1];
    ctx->next_in_pts = dbls[2];
    ctx->discontinuity_pts_offset = dbls[3];
}

void *dt_enc_muxer(struct encode_lavc_context *ctx) { return ctx->priv->muxer; }
void *dt_enc_encoder(struct encoder_context *p) { return p->encoder; }
const char *dt_enc_stream_name(struct encode_lavc_context *ctx, int n)
{
    return ctx->priv->streams[n]->name;
}

static unsigned long long bits(double v)
{
    union { double d; unsigned long long u; } u = {.d = v};
    return u.u;
}

char *dt_enc_show(struct encode_lavc_context *ctx)
{
    struct encode_priv *p = ctx->priv;
    char *text = NULL;
    size_t len = 0;
    FILE *f = open_memstream(&text, &len);
    fprintf(f, "oformat %s url %s pb %d failed %d header_written %d t0 %llx abytes %lld "
            "vbytes %lld frames %u audioseconds %llx next_in_pts %llx offset %llx\n",
            ctx->oformat->name, p->muxer->url, !!p->muxer->pb, p->failed, p->header_written,
            bits(p->t0), p->abytes, p->vbytes, p->frames, bits(p->audioseconds),
            bits(ctx->next_in_pts), bits(ctx->discontinuity_pts_offset));
    for (int n = 0; n < p->num_streams; n++) {
        struct mux_stream *s = p->streams[n];
        fprintf(f, "stream %d %s type %d timebase %d/%d st %d\n", s->index, s->name,
                s->codec_type, s->encoder_timebase.num, s->encoder_timebase.den,
                s->st ? s->st->index : -1);
    }
    if (p->metadata) {
        fprintf(f, "metadata");
        for (int n = 0; n < p->metadata->num_keys; n++)
            fprintf(f, " %s=%s", p->metadata->keys[n], p->metadata->values[n]);
        fprintf(f, "\n");
    }
    fclose(f);
    return text;
}

char *dt_enc_show_encoder(struct encoder_context *p)
{
    char *text = NULL;
    size_t len = 0;
    FILE *f = open_memstream(&text, &len);
    // The port has no NULL here, only parameters that no one set.
    AVCodecParameters none = {.codec_type = -1, .format = -1};
    AVCodecParameters *par = p->info.codecpar ? p->info.codecpar : &none;
    fprintf(f, "type %d timebase %d/%d codecpar %d %d %d %dx%d %d encoder %d mux_stream %d "
            "twopass %d",
            p->type, p->info.timebase.num, p->info.timebase.den, par->codec_type, par->codec_id,
            par->format, par->width, par->height, par->sample_rate, !!p->encoder,
            p->mux_stream ? p->mux_stream->index : -1, !!p->twopass_bytebuffer);
    AVPacket *pkt = p->pkt;
    if (pkt)
        fprintf(f, " pkt %lld %lld %lld %d %x %d", (long long)pkt->pts, (long long)pkt->dts,
                (long long)pkt->duration, pkt->size, pkt->flags, pkt->stream_index);
    fprintf(f, "\n");
    fclose(f);
    return text;
}

// --- encoders and frames

// Sets up the context of an encoder as vo_lavc.c and ao_lavc.c do.
void dt_enc_setup(AVCodecContext *c, int width, int rate, int flags)
{
    c->flags |= flags;
    if (c->codec_type == AVMEDIA_TYPE_VIDEO) {
        c->width = width;
        c->height = 16;
        c->pix_fmt = c->codec->pix_fmts ? c->codec->pix_fmts[0] : AV_PIX_FMT_YUV420P;
        c->time_base = (AVRational){1, rate};
        c->sample_aspect_ratio = (AVRational){4, 3};
    } else {
        c->sample_rate = rate;
        c->sample_fmt = c->codec->sample_fmts ? c->codec->sample_fmts[0] : AV_SAMPLE_FMT_S16;
        c->time_base = (AVRational){1, rate};
        av_channel_layout_default(&c->ch_layout, 2);
    }
}

// A frame for the encoder `c` with a pattern that depends on `n`.
AVFrame *dt_frame_new(AVCodecContext *c, int n, int64_t pts)
{
    AVFrame *frame = av_frame_alloc();
    frame->pts = pts;
    if (c->codec_type == AVMEDIA_TYPE_VIDEO) {
        frame->width = c->width;
        frame->height = c->height;
        frame->format = c->pix_fmt;
    } else {
        frame->nb_samples = c->frame_size ? c->frame_size : 256;
        frame->sample_rate = c->sample_rate;
        frame->format = c->sample_fmt;
        av_channel_layout_copy(&frame->ch_layout, &c->ch_layout);
    }
    if (av_frame_get_buffer(frame, 0) < 0)
        abort();
    for (int i = 0; i < FF_ARRAY_ELEMS(frame->buf) && frame->buf[i]; i++) {
        bool flt = av_get_packed_sample_fmt(frame->format) == AV_SAMPLE_FMT_FLT;
        for (size_t k = 0; k < frame->buf[i]->size; k++)
            frame->buf[i]->data[k] = flt ? 0 : (k * (n + 1) * 7) >> 3;
    }
    return frame;
}

int64_t dt_frame_pts(AVFrame *frame) { return frame->pts; }
void dt_frame_free(AVFrame *frame) { av_frame_free(&frame); }
