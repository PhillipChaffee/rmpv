// The static functions of common/av_common.c.
#include "common/av_common.c"

AVRational dt_get_def_tb(AVRational *tb) { return get_def_tb(tb); }

void dt_add_codecs(struct mp_decoder_list *list, int type, bool decoders)
{
    add_codecs(list, type, decoders);
}

char *dt_resolve_positional_arg(void *avobj, char *name)
{
    resolve_positional_arg(avobj, &name);
    return name;
}
