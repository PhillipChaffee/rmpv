#include "stream/cookies.c"

char *dt_col_dup(const char *src) { return col_dup(NULL, src); }

// parse_line on the string `data`, with *ptr and cols[] as offsets into it.
// An entry of cols the C leaves unset keeps the offset it had.
int dt_parse_line(char *data, size_t *ptr, size_t cols[7])
{
    char *p = data + *ptr;
    char *c[7];
    for (int n = 0; n < 7; n++)
        c[n] = data + cols[n];
    int r = parse_line(&p, c);
    *ptr = p - data;
    for (int n = 0; n < 7; n++)
        cols[n] = c[n] - data;
    return r;
}

// load_cookies_from, with the list written out from its head: for each
// cookie the four strings, each with its NUL, and a byte for `secure`.
struct bstr dt_load_cookies_from(struct mpv_global *global, struct mp_log *log,
                                 const char *filename, int *count)
{
    void *tmp = talloc_new(NULL);
    struct bstr out = {0};
    *count = 0;
    for (struct cookie_list_type *c = load_cookies_from(tmp, global, log, filename);
         c; c = c->next)
    {
        bstr_xappend(NULL, &out, (struct bstr){c->name, strlen(c->name) + 1});
        bstr_xappend(NULL, &out, (struct bstr){c->value, strlen(c->value) + 1});
        bstr_xappend(NULL, &out, (struct bstr){c->domain, strlen(c->domain) + 1});
        bstr_xappend(NULL, &out, (struct bstr){c->path, strlen(c->path) + 1});
        bstr_xappend(NULL, &out, (struct bstr){&(char){c->secure}, 1});
        *count += 1;
    }
    talloc_free(tmp);
    return out;
}
