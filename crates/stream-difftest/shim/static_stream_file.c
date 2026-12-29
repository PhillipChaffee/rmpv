// The file-local parts of stream/stream_file.c, compiled from mpv's source
// with mpv's flags. build.rs makes every symbol but dt_* local.
#include <sys/vfs.h>

// check_stream_network in this copy asks dt_fstatfs for the type of the
// file system, so that a test can give it any type.
static int dt_fake_type_set;
static long dt_fake_type;

static int dt_fstatfs(int fd, struct statfs *fs)
{
    if (!dt_fake_type_set)
        return fstatfs(fd, fs);
    *fs = (struct statfs){.f_type = dt_fake_type};
    return 0;
}

#define fstatfs dt_fstatfs
#include "stream/stream_file.c"
#undef fstatfs

// flags: close, use_poll, regular_file, appending, whether cancel is set.
void dt_file_priv(struct stream *s, int *fd, int flags[5], int64_t *orig_size)
{
    struct priv *p = s->priv;
    *fd = p->fd;
    flags[0] = p->close;
    flags[1] = p->use_poll;
    flags[2] = p->regular_file;
    flags[3] = p->appending;
    flags[4] = !!p->cancel;
    *orig_size = p->orig_size;
}

// get_size on a stream that has only what the function reads.
int64_t dt_file_get_size(int fd, bool seekable)
{
    struct priv p = {.fd = fd};
    struct stream s = {.priv = &p, .seekable = seekable};
    return get_size(&s);
}

bool dt_check_stream_network(int fd)
{
    dt_fake_type_set = 0;
    return check_stream_network(fd);
}

// check_stream_network on a file whose file system has the type f_type.
bool dt_check_stream_network_type(long f_type)
{
    dt_fake_type_set = 1;
    dt_fake_type = f_type;
    bool r = check_stream_network(-1);
    dt_fake_type_set = 0;
    return r;
}

char *dt_mp_file_url_to_filename(struct bstr url)
{
    char *r = mp_file_url_to_filename(NULL, url);
    char *out = r ? strdup(r) : NULL;
    talloc_free(r);
    return out;
}

char *dt_mp_file_get_path(struct bstr url)
{
    char *r = mp_file_get_path(NULL, url);
    char *out = r ? strdup(r) : NULL;
    talloc_free(r);
    return out;
}
