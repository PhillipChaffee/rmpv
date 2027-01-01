// The static functions of common/recorder.c, and the state of a recorder as
// text. src/mux.rs writes the same text for the port.
#include "common/recorder.c"

#define STREAM(priv, n) ((priv)->streams[n])

int dt_rec_add_stream(struct mp_recorder *priv, struct sh_stream *sh)
{
    return add_stream(priv, sh);
}

void dt_rec_flush_packets(struct mp_recorder *priv) { flush_packets(priv); }

void dt_rec_mux_packet(struct mp_recorder *priv, int n, struct demux_packet *pkt)
{
    mux_packet(STREAM(priv, n), pkt);
}

void dt_rec_mux_packets(struct mp_recorder *priv, int n)
{
    mux_packets(STREAM(priv, n));
}

void dt_rec_check_restart(struct mp_recorder *priv) { check_restart(priv); }

// The sink number `n`.
struct mp_recorder_sink *dt_rec_sink(struct mp_recorder *priv, int n)
{
    return STREAM(priv, n);
}

// The number of the sink, -1 for NULL.
int dt_rec_sink_index(struct mp_recorder *priv, struct mp_recorder_sink *rst)
{
    for (int n = 0; n < priv->num_streams; n++) {
        if (STREAM(priv, n) == rst)
            return n;
    }
    return -1;
}

static void show_double(FILE *f, const char *name, double v)
{
    union { double d; unsigned long long u; } bits = {.d = v};
    fprintf(f, " %s %llx", name, bits.u);
}

char *dt_rec_show(struct mp_recorder *priv)
{
    char *text = NULL;
    size_t len = 0;
    FILE *f = open_memstream(&text, &len);
    fprintf(f, "opened %d muxing %d from_start %d dts_warning %d", priv->opened, priv->muxing,
            priv->muxing_from_start, priv->dts_warning);
    show_double(f, "base_ts", priv->base_ts);
    show_double(f, "rebase_ts", priv->rebase_ts);
    fprintf(f, "\n");
    for (int n = 0; n < priv->num_streams; n++) {
        struct mp_recorder_sink *rst = STREAM(priv, n);
        AVPacket *p = rst->avpkt;
        fprintf(f, "sink type %d index %d discont %d proper_eof %d", rst->sh->type,
                rst->av_stream->index, rst->discont, rst->proper_eof);
        show_double(f, "max_out_pts", rst->max_out_pts);
        fprintf(f, " avpkt %lld %lld %lld %d %x %d\n", (long long)p->pts, (long long)p->dts,
                (long long)p->duration, p->size, p->flags, p->stream_index);
        for (int i = 0; i < rst->num_packets; i++) {
            struct demux_packet *dp = rst->packets[i];
            fprintf(f, "  packet len %zu keyframe %d", dp->len, dp->keyframe);
            show_double(f, "pts", dp->pts);
            show_double(f, "dts", dp->dts);
            show_double(f, "duration", dp->duration);
            fprintf(f, "\n");
        }
    }
    fclose(f);
    return text;
}
