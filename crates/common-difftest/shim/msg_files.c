// Runs mpv's own logger, with its threads and files, for the comparison with
// the port's in tests/difftest/msg/files.rs.
#include "common/common.h"
#include "common/global.h"
#include "common/msg.h"
#include "common/msg_control.h"
#include "misc/bstr.h"
#include "options/options.h"
#include "osdep/threads.h"

struct writer {
    struct mp_log *log;
    int count;
};

static MP_THREAD_VOID write_messages(void *arg)
{
    struct writer *w = arg;
    for (int n = 0; n < w->count; n++) {
        mp_msg(w->log, MSGL_DEBUG, "message %d\n", n);
        mp_msg(w->log, MSGL_STATS, "stat %d", n);
    }
    MP_THREAD_RETURN();
}

// Two threads write `count` messages each.
void dt_msg_files(char *log_file, char *dump_stats, int count)
{
    struct mpv_global global = {0};
    mp_msg_init(&global);
    mp_msg_set_early_logging(&global, true);
    struct writer a = {mp_log_new(NULL, global.log, "a"), count};
    struct writer b = {mp_log_new(NULL, global.log, "b"), count};
    mp_msg(a.log, MSGL_INFO, "early\n");

    struct MPOpts opts = {.log_file = log_file, .dump_stats = dump_stats};
    mp_msg_update_msglevels(&global, &opts);
    mp_msg_set_early_logging(&global, false);

    mp_thread thread;
    if (mp_thread_create(&thread, write_messages, &b))
        abort();
    write_messages(&a);
    mp_thread_join(thread);

    talloc_free(a.log);
    talloc_free(b.log);
    mp_msg_uninit(&global);
}
