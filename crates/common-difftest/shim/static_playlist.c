// The static functions of common/playlist.c.
#include "common/playlist.c"

void dt_playlist_update_indexes(struct playlist *pl, int start, int end)
{
    playlist_update_indexes(pl, start, end);
}

int dt_cmp_unshuffle(struct playlist_entry *a, struct playlist_entry *b)
{
    return cmp_unshuffle(&a, &b);
}
