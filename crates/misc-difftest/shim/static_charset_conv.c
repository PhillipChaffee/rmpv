#include <stdarg.h>
#include <stdio.h>
#include <string.h>

#include "common/msg.h"

// The messages of the calls below, one after the other: the level, a space
// and the text, which ends in a newline.
static _Thread_local char dt_messages[4096];

static void capture_msg(struct mp_log *log, int lev, const char *format, ...)
{
    size_t used = strlen(dt_messages);
    int n = snprintf(dt_messages + used, sizeof(dt_messages) - used, "%d ", lev);
    va_list va;
    va_start(va, format);
    vsnprintf(dt_messages + used + n, sizeof(dt_messages) - used - n, format, va);
    va_end(va);
}

#define mp_msg capture_msg
#include "misc/charset_conv.c"

const char *dt_ms_bom_guess(struct bstr buf) { return ms_bom_guess(buf); }

// mp_charset_guess: copies the result and the messages out and says where the
// result points: >= 0 is an offset into user_cp, -1 a string of mpv's own.
ptrdiff_t dt_charset_guess(struct bstr buf, const char *user_cp, int flags, char *out, size_t size,
                           char *messages, size_t messages_size)
{
    void *ta = talloc_new(NULL);
    dt_messages[0] = '\0';
    const char *r = mp_charset_guess(ta, mp_null_log, buf, user_cp, flags);
    snprintf(out, size, "%s", r);
    snprintf(messages, messages_size, "%s", dt_messages);
    ptrdiff_t where = (r >= user_cp && r <= user_cp + strlen(user_cp)) ? r - user_cp : -1;
    talloc_free(ta);
    return where;
}
