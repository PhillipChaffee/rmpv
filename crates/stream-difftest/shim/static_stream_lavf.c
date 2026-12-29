// The file-local parts of stream/stream_lavf.c, compiled from mpv's source
// with mpv's flags. build.rs makes every symbol but dt_* local.
#include "stream/stream_lavf.c"

// A NULL-terminated list as one malloc'ed block: each string with its NUL,
// then an empty string. Frees the list.
static char *dt_block(char **list)
{
    struct bstr out = {0};
    for (int n = 0; list[n]; n++)
        bstr_xappend(NULL, &out, (struct bstr){list[n], strlen(list[n]) + 1});
    bstr_xappend(NULL, &out, (struct bstr){"", 1});
    char *block = malloc(out.len);
    memcpy(block, out.start, out.len);
    talloc_free(out.start);
    talloc_free(list);
    return block;
}

char *dt_get_safe_protocols(void) { return dt_block(get_safe_protocols()); }
char *dt_get_unsafe_protocols(void) { return dt_block(get_unsafe_protocols()); }

// malloc'ed.
char *dt_normalize_url(const char *filename)
{
    void *tmp = talloc_new(NULL);
    char *out = strdup(normalize_url(tmp, filename));
    talloc_free(tmp);
    return out;
}
