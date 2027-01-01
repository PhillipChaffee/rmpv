// Records the calls of mp_msg. The tests are linked with --wrap=mp_msg, so
// every call from another object file of mpv comes here. While the calling
// thread records, a call is stored with its formatted text and goes no
// further, so the log may be any pointer; otherwise it goes on to mpv.
#include <stdarg.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "common/msg.h"

bool dt_mux_on(void);
void dt_mux_msg(const char *log, int lev, const char *text);

static _Thread_local struct {
    bool on;
    uint8_t *data;
    size_t len;
} rec;

static void put(const void *src, size_t len)
{
    rec.data = realloc(rec.data, rec.len + len + 1);
    if (!rec.data)
        abort();
    memcpy(rec.data + rec.len, src, len);
    rec.len += len;
}

void __wrap_mp_msg(struct mp_log *log, int lev, const char *format, ...)
{
    va_list va;
    va_start(va, format);
    if (dt_mux_on()) {
        char *text = NULL;
        if (vasprintf(&text, format, va) < 0)
            abort();
        dt_mux_msg((const char *)log, lev, text);
        free(text);
    } else if (rec.on) {
        char *text;
        int64_t head[3] = {(intptr_t)log, lev, vasprintf(&text, format, va)};
        put(head, sizeof(head));
        if (head[2] >= 0) {
            put(text, head[2]);
            free(text);
        }
    } else {
        mp_msg_va(log, lev, format, va);
    }
    va_end(va);
}

// Starts recording on the calling thread.
void dt_msg_record(void) { rec.on = true; }

// Stops recording. Returns the malloc'ed record and its length: for each
// call three int64_t (the log, the level, the length of the text) and the
// text.
uint8_t *dt_msg_recorded(size_t *len)
{
    uint8_t *data = rec.data;
    *len = rec.len;
    rec.on = false;
    rec.data = NULL;
    rec.len = 0;
    return data;
}
