// The functions of common/av_log.c and its static variables.
#include "common/av_log.c"
#include "dt_slots.h"

int dt_av_log_level_to_mp_level(int av_level) { return av_log_level_to_mp_level(av_level); }
struct mp_log *dt_get_av_log(void *ptr) { return get_av_log(ptr); }

const char *dt_avclass_item_name(void *obj)
{
    return avclass_item_name(obj, *(const AVClass **)obj);
}

static void callback(void *ptr, int level, const char *fmt, ...)
{
    va_list vl;
    va_start(vl, fmt);
    mp_msg_av_log_callback(ptr, level, fmt, vl);
    va_end(vl);
}

void dt_mp_msg_av_log_callback(void *ptr, int level, const char *fmt, const long *ints,
                               const double *dbls)
{
    callback(ptr, level, fmt, DT_I(ints), DT_D(dbls));
}

void dt_init_libav(struct mpv_global *global) { init_libav(global); }
void dt_uninit_libav(struct mpv_global *global) { uninit_libav(global); }

// Whether a thread holds log_lock.
bool dt_av_log_locked(void)
{
    if (mp_mutex_trylock(&log_lock))
        return true;
    mp_mutex_unlock(&log_lock);
    return false;
}

struct dt_av_log_state {
    struct mpv_global *log_mpv_instance;
    struct mp_log *log_root, *log_decaudio, *log_decvideo, *log_demuxer;
    unsigned char *buffer;
    size_t buffer_len;
    bool log_print_prefix;
};

void dt_av_log_state(struct dt_av_log_state *out)
{
    *out = (struct dt_av_log_state){
        log_mpv_instance, log_root, log_decaudio, log_decvideo, log_demuxer,
        log_buffer.start, log_buffer.len, log_print_prefix,
    };
}
