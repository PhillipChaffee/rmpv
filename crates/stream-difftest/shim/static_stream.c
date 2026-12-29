// The file-local functions of stream/stream.c, compiled from mpv's source
// with mpv's flags. build.rs makes every symbol but dt_* local to this
// object, so the streams they are called on are created by libmpv.a.
#include "stream/stream.c"

int dt_hex2dec(char c) { return hex2dec(c); }

// The offset of the result in url, or -1 for NULL.
int64_t dt_match_proto(const char *url, const char *proto)
{
    const char *r = match_proto(url, proto);
    return r ? r - url : -1;
}

int dt_check_origin(int src, int new) { return check_origin(src, new); }

int dt_ring_copy(struct stream *s, void *dst, int len, int pos)
{
    return ring_copy(s, dst, len, pos);
}

bool dt_stream_resize_buffer(struct stream *s, int keep, int new)
{
    return stream_resize_buffer(s, keep, new);
}

int dt_stream_read_unbuffered(struct stream *s, void *buf, int len)
{
    return stream_read_unbuffered(s, buf, len);
}

bool dt_stream_read_more(struct stream *s, int forward)
{
    return stream_read_more(s, forward);
}

bool dt_stream_skip_read(struct stream *s, int64_t len)
{
    return stream_skip_read(s, len);
}

bool dt_stream_seek_unbuffered(struct stream *s, int64_t newpos)
{
    return stream_seek_unbuffered(s, newpos);
}
