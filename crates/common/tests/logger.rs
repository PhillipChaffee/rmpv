//! The logger with its real threads, files and standard streams. That it
//! does what mpv's does is tested in `rmpv-common-difftest`.

#![expect(
    clippy::unwrap_used,
    reason = "a test that meets a surprise should fail there"
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use nix as _;
use rmpv_common::host::Host as _;
use rmpv_common::msg::{
    self, MP_GLOBAL_LOG, MP_NULL_LOG, MSGL_ERR, MSGL_INFO, MSGL_STATUS, MpLogOwner, MsgOpts,
    WakeupCb,
};
use rmpv_common::real::RealHost;
use rmpv_common::real::logger::{LogHost, Outside};
use rmpv_misc as _;
use rmpv_misc::cprintf::CArg;

fn options(log_file: Option<&str>) -> MsgOpts {
    MsgOpts {
        verbose: 0,
        msg_really_quiet: false,
        msg_module: false,
        use_terminal: false,
        msg_time: false,
        msg_color: false,
        msg_levels: Vec::new(),
        log_file: log_file.map(|s| s.as_bytes().to_vec()),
        dump_stats: None,
    }
}

fn logger() -> (LogHost, MpLogOwner) {
    let mut h = LogHost::new(Outside::default());
    let mut owner = msg::new_owner();
    msg::mp_msg_init(&mut h, &mut owner);
    (h, owner)
}

/// A file that sends messages reaches the logger by the handle of a log, and
/// a client reads them, until the logger ends.
#[test]
fn message_of_another_file() {
    let (mut h, mut owner) = logger();
    let wakeups = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&wakeups);
    let cb = h.client_callback(move || {
        count.fetch_add(1, Ordering::SeqCst);
    });
    let buffer = msg::mp_msg_log_buffer_new(&mut h, 10, MSGL_INFO, cb);
    let log = h.mp_log_new(MP_GLOBAL_LOG, Some(b"demux"));
    let handle = h.handle(h.mp_log_new(log, Some(b"mkv")));
    RealHost.mp_msg(handle, MSGL_ERR, b"bad %s\n", &[CArg::Str(Some(b"header"))]);
    RealHost.mp_msg(h.handle(MP_NULL_LOG), MSGL_ERR, b"nothing\n", &[]);

    let entry = msg::mp_msg_log_buffer_read(&mut h, buffer).unwrap();
    assert_eq!(
        (&entry.prefix[..], entry.level),
        (&b"demux/mkv"[..], MSGL_ERR)
    );
    assert_eq!(entry.text, b"bad header\n");
    assert!(msg::mp_msg_log_buffer_read(&mut h, buffer).is_none());
    assert_eq!(wakeups.load(Ordering::SeqCst), 1);

    msg::mp_msg_log_buffer_destroy(&mut h, Some(buffer));
    msg::mp_msg_uninit(&mut h, &mut owner);
    drop(h);
    assert!(LogHost::of_handle(handle).is_none());
    RealHost.mp_msg(handle, MSGL_ERR, b"after the end\n", &[]);
}

/// The standard streams work. Where the terminal's lines go is compared with
/// mpv's in the differential tests.
#[test]
fn standard_streams() {
    let (mut h, mut owner) = logger();
    let mut opts = options(None);
    opts.use_terminal = true;
    opts.msg_time = true;
    msg::mp_msg_update_msglevels(&mut h, &mut owner, &opts);
    for force_stderr in [false, true] {
        msg::mp_msg_force_stderr(&mut h, force_stderr);
        msg::mp_msg(&mut h, MP_GLOBAL_LOG, MSGL_STATUS, b"status", &[]);
        msg::mp_msg(
            &mut h,
            MP_GLOBAL_LOG,
            MSGL_INFO,
            b"a line of the logger\n",
            &[],
        );
        msg::mp_msg_flush_status_line(&mut h, MP_GLOBAL_LOG, false);
        assert!(!msg::mp_msg_has_status_line(&mut h));
    }
    msg::mp_msg_uninit(&mut h, &mut owner);
}

/// A log file that cannot be opened is an error message, and no log file.
#[test]
fn no_such_folder() {
    let (mut h, mut owner) = logger();
    let buffer = msg::mp_msg_log_buffer_new(&mut h, 10, MSGL_INFO, WakeupCb::Unset);
    let opts = options(Some("/dev/null/log"));
    msg::mp_msg_update_msglevels(&mut h, &mut owner, &opts);
    assert!(!msg::mp_msg_has_log_file(&mut h));
    let entry = msg::mp_msg_log_buffer_read(&mut h, buffer).unwrap();
    assert_eq!(entry.text, b"Failed to open log file '/dev/null/log'\n");
    msg::mp_msg_log_buffer_destroy(&mut h, Some(buffer));
    msg::mp_msg_uninit(&mut h, &mut owner);
}
