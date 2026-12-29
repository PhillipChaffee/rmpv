// The file-local parts of stream/stream_concat.c, compiled from mpv's
// source with mpv's flags. build.rs makes every symbol but dt_* local.
#include "stream/stream_concat.c"

const stream_info_t *dt_concat_info(void) { return &stream_info_concat; }

int dt_combine_origin(int cur, int new) { return combine_origin(cur, new); }

void dt_concat_priv(struct stream *s, int *num_streams, int64_t *size, int *cur)
{
    struct priv *p = s->priv;
    *num_streams = p->num_streams;
    *size = p->size;
    *cur = p->cur;
}

struct stream *dt_concat_sub(struct stream *s, int n)
{
    struct priv *p = s->priv;
    return p->streams[n];
}
