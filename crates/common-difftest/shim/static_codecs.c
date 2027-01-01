// The static function of common/codecs.c.
#include "common/codecs.c"

void dt_add_new(struct mp_decoder_list *to, struct mp_decoder_entry *entry,
                const char *codec)
{
    add_new(to, entry, codec);
}

struct mp_decoder_list *dt_decoder_list_new(void)
{
    return talloc_zero(NULL, struct mp_decoder_list);
}
