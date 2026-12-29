#include "stream/network.c"

// header_to_utf8 with a context of its own. *same is whether the result is
// `text` itself; if not, the caller frees the result's start.
struct bstr dt_header_to_utf8(struct stream *s, struct bstr text, const char *cp,
                              int *same)
{
    void *tmp = talloc_new(NULL);
    struct bstr r = header_to_utf8(tmp, s, text, cp);
    *same = r.start == text.start;
    if (!*same)
        talloc_steal(NULL, r.start);
    talloc_free(tmp);
    return r;
}

struct dt_icy {
    uint64_t metaint;
    uint64_t data_read;
    int state;
    size_t meta_pending;
    size_t meta_pos;
    const char *meta_buf;
    size_t meta_buf_size;
    struct bstr headers;
    struct bstr packet;
    int dirty;
};

// The fields of the private struct mp_icy.
void dt_icy_dump(const struct mp_icy *i, struct dt_icy *out)
{
    *out = (struct dt_icy){
        .metaint = i->metaint,
        .data_read = i->data_read,
        .state = i->state,
        .meta_pending = i->meta_pending,
        .meta_pos = i->meta_pos,
        .meta_buf = i->meta_buf,
        .meta_buf_size = sizeof(i->meta_buf),
        .headers = i->headers,
        .packet = i->packet,
        .dirty = i->dirty,
    };
}
