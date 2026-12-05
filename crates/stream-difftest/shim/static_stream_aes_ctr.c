// The file-local parts of stream/stream_aes_ctr.c, compiled from mpv's
// source with mpv's flags. build.rs makes every symbol but dt_* local.
#include "stream/stream_aes_ctr.c"

void dt_aes_priv(struct stream *s, uint8_t iv[BLOCKSIZE])
{
    struct priv *p = s->priv;
    memcpy(iv, p->iv, BLOCKSIZE);
}

struct stream *dt_aes_inner(struct stream *s)
{
    struct priv *p = s->priv;
    return p->inner;
}

// apply_keystream with a key of key_len bytes (16, 24 or 32) and this IV.
void dt_apply_keystream(const uint8_t *key, int key_len, const uint8_t *iv, uint64_t pos,
                        uint8_t *data, int len)
{
    struct priv p = {.aes = av_aes_alloc()};
    av_aes_init(p.aes, key, key_len * 8, 0);
    memcpy(p.iv, iv, BLOCKSIZE);
    apply_keystream(&p, pos, data, len);
    av_free(p.aes);
}

// parse_url on a stream that has only what the function reads: the URL,
// the path, a log and an empty priv. *path is malloc'ed. If the function
// made a cipher, block[] is the encryption of sixteen zero bytes, which
// tells the key, and *has_aes is 1.
int dt_aes_parse_url(struct mp_log *log, const char *url, const char *path_in,
                     uint8_t iv[BLOCKSIZE], int *has_aes, uint8_t block[BLOCKSIZE], char **path)
{
    struct stream *s = talloc_zero(NULL, struct stream);
    struct priv *p = talloc_zero(s, struct priv);
    s->priv = p;
    s->log = log;
    s->url = talloc_strdup(s, url);
    s->path = talloc_strdup(s, path_in);
    int r = parse_url(s);
    memcpy(iv, p->iv, BLOCKSIZE);
    *has_aes = !!p->aes;
    memset(block, 0, BLOCKSIZE);
    if (p->aes)
        av_aes_crypt(p->aes, block, block, 1, NULL, 0);
    av_free(p->aes);
    *path = strdup(s->path);
    talloc_free(s);
    return r;
}

// libavutil's AES in the mode the stream uses: av_aes_init for encryption
// and av_aes_crypt in place without an IV. Returns what av_aes_init does.
int dt_av_aes(const uint8_t *key, int key_bits, uint8_t *buf, int count)
{
    struct AVAES *a = av_aes_alloc();
    int r = av_aes_init(a, key, key_bits, 0);
    if (r >= 0)
        av_aes_crypt(a, buf, buf, count, NULL, 0);
    av_free(a);
    return r;
}
