// What common/stats.c calls in osdep/ and the C library, which the tests are
// linked to reach here (--wrap). While a test scripts it, each call records
// itself among the messages of msg_shim.c and takes its answer from the
// script; otherwise it goes on.
#include <errno.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdlib.h>
#include <time.h>

#include "common/msg.h"
#include "osdep/timer.h"

void __wrap_mp_msg(struct mp_log *log, int lev, const char *format, ...);

// The tests of mux_shim.c, where the locks write to the text of av_shim.c.
bool dt_mux_on(void);
void dt_av_note(const char *fmt, ...);

#define EVENT(...) __wrap_mp_msg(NULL, -1, __VA_ARGS__)

static _Thread_local struct {
    bool on;
    // The answers of the clocks and of pthread_self, in the order of the
    // calls.
    const int64_t *answers;
    size_t num;
    pthread_mutex_t *lock;
    // What the clock named by pthread_getcpuclockid says.
    int64_t cpu_time;
} script;

static const clockid_t SCRIPTED_CLOCK = 12345;

void dt_stats_script(const int64_t *answers, size_t num)
{
    script.on = true;
    script.answers = answers;
    script.num = num;
}

// Returns how many answers are left.
size_t dt_stats_script_end(void)
{
    script.on = false;
    return script.num;
}

// The lock that the calls are expected on.
void dt_stats_expect_lock(pthread_mutex_t *lock) { script.lock = lock; }

static int64_t answer(void)
{
    if (!script.num)
        abort();
    script.num--;
    return *script.answers++;
}

int __real_pthread_mutex_init(pthread_mutex_t *m, const pthread_mutexattr_t *attr);
int __wrap_pthread_mutex_init(pthread_mutex_t *m, const pthread_mutexattr_t *attr)
{
    if (dt_mux_on())
        dt_av_note("mp_mutex_init\n");
    if (script.on)
        EVENT("mp_mutex_init");
    return __real_pthread_mutex_init(m, attr);
}

#define WRAP_LOCK(name)                                                     \
    int __real_pthread_##name(pthread_mutex_t *m);                          \
    int __wrap_pthread_##name(pthread_mutex_t *m)                           \
    {                                                                       \
        if (dt_mux_on())                                                    \
            dt_av_note("mp_" #name "\n");                                   \
        if (script.on)                                                      \
            EVENT("mp_" #name "(%d)", m == script.lock);                    \
        return __real_pthread_##name(m);                                    \
    }

WRAP_LOCK(mutex_destroy)
WRAP_LOCK(mutex_lock)
WRAP_LOCK(mutex_unlock)

int64_t __real_mp_time_ns(void);
int64_t __wrap_mp_time_ns(void)
{
    if (!script.on)
        return __real_mp_time_ns();
    EVENT("mp_time_ns");
    return answer();
}

pthread_t __real_pthread_self(void);
pthread_t __wrap_pthread_self(void)
{
    if (!script.on)
        return __real_pthread_self();
    EVENT("mp_thread_current_id");
    return answer();
}

// -1 stands for a thread without a clock, and -2 for a clock that fails.
int __real_pthread_getcpuclockid(pthread_t thread, clockid_t *id);
int __wrap_pthread_getcpuclockid(pthread_t thread, clockid_t *id)
{
    if (!script.on)
        return __real_pthread_getcpuclockid(thread, id);
    EVENT("mp_thread_cpu_time_ns(%llu)", (unsigned long long)thread);
    script.cpu_time = answer();
    *id = SCRIPTED_CLOCK;
    return script.cpu_time == -1 ? ESRCH : 0;
}

int __real_clock_gettime(clockid_t id, struct timespec *ts);
int __wrap_clock_gettime(clockid_t id, struct timespec *ts)
{
    if (!script.on || id != SCRIPTED_CLOCK)
        return __real_clock_gettime(id, ts);
    if (script.cpu_time < 0)
        return -1;
    ts->tv_sec = script.cpu_time / 1000000000;
    ts->tv_nsec = script.cpu_time % 1000000000;
    return 0;
}
