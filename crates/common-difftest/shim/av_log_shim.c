// The calls of common/av_log.c to the outside, recorded as in av_shim.c, and
// the objects that its tests pass.
//
// While the calling thread records, a `struct mp_log` is only its name in an
// allocation of its own, so the recorder can say which log a call was for.
#include <setjmp.h>
#include <stdarg.h>
#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <libavcodec/avcodec.h>
#include <libavfilter/avfilter.h>
#include <libavformat/avformat.h>
#include <libavutil/avutil.h>
#include <libavutil/log.h>
#include <libswresample/swresample.h>
#include <libswscale/swscale.h>

#include "common/av_log.h"
#include "common/global.h"
#include "common/msg.h"
#include "mpv_talloc.h"

void dt_av_note(const char *fmt, ...);
bool dt_av_recording(void);

static _Thread_local struct {
    bool (*locked)(void);
    int level;
    unsigned version[6];
    const char *version_info;
    bool can_exit;
    jmp_buf at_exit;
} set;

// For the calling thread: whether log_lock is held, as `locked` tells, and
// the level of every log.
void dt_av_log_setup(bool (*locked)(void), int level)
{
    set.locked = locked;
    set.level = level;
}

static void note_lock(void)
{
    dt_av_note(set.locked && set.locked() ? " locked\n" : "\n");
}

// --- the logger

const char *dt_log_name(const void *log) { return log ? log : "NULL"; }
void *dt_log_new(void *ctx, const char *name) { return talloc_strdup(ctx, name); }

static void log_freed(void *log)
{
    dt_av_note("talloc_free(%s)", dt_log_name(log));
    note_lock();
}

bool dt_mux_on(void);
struct mp_log *dt_mux_log_new(void *ctx, struct mp_log *parent, const char *name);
bool dt_script_on(void);
struct mp_log *dt_script_log_new(void *ctx, struct mp_log *parent, const char *name);

struct mp_log *__real_mp_log_new(void *ctx, struct mp_log *parent, const char *name);
struct mp_log *__wrap_mp_log_new(void *ctx, struct mp_log *parent, const char *name)
{
    if (dt_mux_on())
        return dt_mux_log_new(ctx, parent, name);
    if (dt_script_on())
        return dt_script_log_new(ctx, parent, name);
    if (!dt_av_recording())
        return __real_mp_log_new(ctx, parent, name);
    dt_av_note("mp_log_new(%s, %s, %s)", dt_log_name(ctx), dt_log_name((void *)parent), name);
    note_lock();
    void *log = dt_log_new(ctx, name);
    if (!ctx)
        talloc_set_destructor(log, log_freed);
    return log;
}

int __real_mp_msg_level(struct mp_log *log);
int __wrap_mp_msg_level(struct mp_log *log)
{
    if (!dt_av_recording())
        return __real_mp_msg_level(log);
    dt_av_note("mp_msg_level(%s)", dt_log_name((void *)log));
    note_lock();
    return set.level;
}

void *dt_global_new(const char *log_name)
{
    struct mpv_global *global = talloc_zero(NULL, struct mpv_global);
    global->log = dt_log_new(global, log_name);
    return global;
}

void *dt_global_log(struct mpv_global *global) { return global->log; }

// --- FFmpeg

void __real_av_log_set_callback(void (*cb)(void *, int, const char *, va_list));
void __wrap_av_log_set_callback(void (*cb)(void *, int, const char *, va_list))
{
    if (!dt_av_recording()) {
        __real_av_log_set_callback(cb);
        return;
    }
    dt_av_note("av_log_set_callback(%s)", cb == av_log_default_callback ? "default" : "mpv");
    note_lock();
}

static void some_callback(void *ptr, int level, const char *fmt, va_list vl) {}

// The call as the port makes it, which has no C callback.
void dt_av_log_set_callback(bool mpv)
{
    av_log_set_callback(mpv ? some_callback : av_log_default_callback);
}

int __real_avformat_network_init(void);
int __wrap_avformat_network_init(void)
{
    if (!dt_av_recording())
        return __real_avformat_network_init();
    dt_av_note("avformat_network_init()");
    note_lock();
    return 0;
}

// Makes the libraries say that they are of these versions, for the calling
// thread and while it records. They are in the order of `libs` in the C.
void dt_av_versions(const unsigned version[6], const char *version_info)
{
    memcpy(set.version, version, sizeof(set.version));
    set.version_info = version_info;
}

#define VERSION(n, name)                                                       \
    unsigned __real_##name(void);                                              \
    unsigned __wrap_##name(void)                                               \
    {                                                                          \
        dt_av_note("%s()\n", #name);                                           \
        return dt_av_recording() ? set.version[n] : __real_##name();           \
    }

VERSION(0, avcodec_version)
VERSION(1, avfilter_version)
VERSION(2, avformat_version)
VERSION(3, avutil_version)
VERSION(4, swresample_version)
VERSION(5, swscale_version)

const char *__real_av_version_info(void);
const char *__wrap_av_version_info(void)
{
    dt_av_note("av_version_info()\n");
    return dt_av_recording() ? set.version_info : __real_av_version_info();
}

// The versions that the linked libraries really have.
void dt_av_real_versions(unsigned version[6])
{
    version[0] = __real_avcodec_version();
    version[1] = __real_avfilter_version();
    version[2] = __real_avformat_version();
    version[3] = __real_avutil_version();
    version[4] = __real_swresample_version();
    version[5] = __real_swscale_version();
}

// --- the C library

// GCC makes this of vfprintf with -O2.
int __real___vfprintf_chk(FILE *stream, int flag, const char *fmt, va_list vl);
int __wrap___vfprintf_chk(FILE *stream, int flag, const char *fmt, va_list vl)
{
    if (stream != stderr || !dt_av_recording())
        return __real___vfprintf_chk(stream, flag, fmt, vl);
    char *text = NULL;
    int ret = vasprintf(&text, fmt, vl);
    dt_av_note("stderr: %s", ret < 0 ? "failed" : text);
    note_lock();
    free(text);
    return ret;
}

// The write of the port, which has formatted the text.
void dt_av_stderr(const char *text)
{
    dt_av_note("stderr: %s", text);
    note_lock();
}

_Noreturn void __real_exit(int status);
_Noreturn void __wrap_exit(int status)
{
    if (!set.can_exit)
        __real_exit(status);
    dt_av_note("exit(%d)\n", status);
    longjmp(set.at_exit, 1);
}

// The call of the port, which goes on.
void dt_av_exit(int status) { dt_av_note("exit(%d)\n", status); }

// check_library_versions, which comes back if it exits.
void dt_check_library_versions(struct mp_log *log, int v)
{
    set.can_exit = true;
    if (!setjmp(set.at_exit))
        check_library_versions(log, v);
    set.can_exit = false;
}

// --- objects with a class

static const char *no_name(void *obj) { return NULL; }
static const char *some_name(void *obj) { return "item"; }

static const AVClass classes[] = {
    {.class_name = "Plain", .version = LIBAVUTIL_VERSION_INT},
    {.class_name = "Nameless", .item_name = no_name, .version = LIBAVUTIL_VERSION_INT},
    {.class_name = "Named", .item_name = some_name, .version = LIBAVUTIL_VERSION_INT},
};

static const AVClass *const plain_objects[] = {NULL, &classes[0], &classes[1], &classes[2]};

// An object that is only its class: 0 has none, 1 has a class without
// item_name, 2 one whose item_name returns NULL, 3 one with a name.
const void *dt_av_object(int n) { return &plain_objects[n]; }

AVFormatContext *dt_avformat_new(const char *demuxer)
{
    AVFormatContext *s = avformat_alloc_context();
    s->iformat = demuxer ? av_find_input_format(demuxer) : NULL;
    return s;
}

void dt_avformat_free(AVFormatContext *s)
{
    s->iformat = NULL;
    avformat_free_context(s);
}

bool dt_avformat_has_iformat(AVFormatContext *s) { return s->iformat; }

// The name of the class of `obj`, NULL if it has none.
const char *dt_av_class(void *obj, bool *has_item_name)
{
    const AVClass *avc = *(const AVClass **)obj;
    *has_item_name = avc && avc->item_name;
    return avc ? avc->class_name : NULL;
}

const char *dt_av_class_item_name(void *obj)
{
    return (*(const AVClass **)obj)->item_name(obj);
}
