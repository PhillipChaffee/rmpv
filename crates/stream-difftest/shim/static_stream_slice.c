// The file-local parts of stream/stream_slice.c, compiled from mpv's source
// with mpv's flags. build.rs makes every symbol but dt_* local.
#include "stream/stream_slice.c"

void dt_slice_priv(struct stream *s, int64_t *slice_start, int64_t *slice_max_end)
{
    struct priv *p = s->priv;
    *slice_start = p->slice_start;
    *slice_max_end = p->slice_max_end;
}

struct stream *dt_slice_inner(struct stream *s)
{
    struct priv *p = s->priv;
    return p->inner;
}

// parse_slice_range on a stream that has only what the function reads: the
// URL, a log and an empty priv. *path is malloc'ed, or NULL if the function
// did not set stream->path.
int dt_parse_slice_range(struct mp_log *log, const char *url, int64_t *slice_start,
                         int64_t *slice_max_end, char **path)
{
    struct stream *s = talloc_zero(NULL, struct stream);
    struct priv *p = talloc_zero(s, struct priv);
    s->priv = p;
    s->log = log;
    s->url = talloc_strdup(s, url);
    int r = parse_slice_range(s);
    *slice_start = p->slice_start;
    *slice_max_end = p->slice_max_end;
    *path = s->path ? strdup(s->path) : NULL;
    talloc_free(s);
    return r;
}
