//! Schedule exploration of the logger with loom.
//!
//! Run with `make loom`, which builds the crate with `--cfg loom`: the
//! locks, condition variables, atomics and threads of
//! `rmpv_common::real::logger` are then loom's, and each model below runs
//! its body under every schedule that loom reaches with at most so many
//! preemptions as it names. A deadlock, a lost wakeup or a failed assertion
//! in any schedule fails the test.
//!
//! The thread of the log file runs with a buffer of one or two messages in
//! place of 100, because a model with 100 messages has too many schedules.

// Without --cfg loom the file holds no test.
#[cfg(not(loom))]
use {nix as _, rmpv_common as _, rmpv_misc as _};

#[cfg(loom)]
#[expect(
    clippy::unwrap_used,
    reason = "a test that meets a surprise should fail there"
)]
mod models {
    use std::path::PathBuf;
    use std::sync::Arc;

    use loom::sync::atomic::{AtomicUsize, Ordering};
    use loom::thread;
    use nix as _;
    use rmpv_common::host::MsgHost as _;
    use rmpv_common::msg::{
        self, MP_GLOBAL_LOG, MP_LOG_BUFFER_MSGL_LOGFILE, MSGL_DEBUG, MSGL_INFO, MpLogOwner,
        MsgOpts, WakeupCb,
    };
    use rmpv_common::real::logger::{LogHost, Outside};
    use rmpv_misc as _;

    /// Runs `f` under loom's exploration with at most `preemptions` in a
    /// schedule, and prints how many schedules it ran.
    #[expect(
        clippy::print_stdout,
        reason = "the test harness captures the report line and shows it with --show-output"
    )]
    fn explore(name: &str, preemptions: usize, f: impl Fn() + Sync + Send + 'static) {
        let mut builder = loom::model::Builder::new();
        builder.preemption_bound = Some(preemptions);
        // A plain atomic: loom does not see it, and each test has its own.
        let runs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = Arc::clone(&runs);
        builder.check(move || {
            counter.fetch_add(1, Ordering::SeqCst);
            f();
        });
        let runs = runs.load(Ordering::SeqCst);
        println!("loom {name}: {runs} schedules explored, all pass");
    }

    /// A logger after `mp_msg_init`.
    fn logger() -> (LogHost, MpLogOwner) {
        let mut h = LogHost::new(Outside::default());
        let mut owner = msg::new_owner();
        msg::mp_msg_init(&mut h, &mut owner);
        (h, owner)
    }

    /// Opens the log file `name` and starts its thread, with a buffer of
    /// `size` messages.
    fn start_log_file(h: &mut LogHost, owner: &mut MpLogOwner, name: &str, size: i32) -> PathBuf {
        let path = std::env::temp_dir().join(format!("rmpv-loom-{}-{name}", std::process::id()));
        let file = h.fopen(path.as_os_str().as_encoded_bytes(), b"wb");
        assert!(file.id != 0);
        h.set_log_file(file);
        let level = MP_LOG_BUFFER_MSGL_LOGFILE;
        let buffer = msg::mp_msg_log_buffer_new(h, size, level, WakeupCb::LogFile);
        owner.log_file_buffer = Some(buffer);
        h.set_log_file_thread_active(true);
        assert_eq!(h.log_file_thread_create(buffer, file), 0);
        path
    }

    /// The messages in the log file, without the time.
    fn lines(path: &PathBuf) -> Vec<String> {
        let text = std::fs::read_to_string(path).unwrap();
        std::fs::remove_file(path).unwrap();
        let line = |l: &str| l.split_once("[global] ").unwrap().1.to_owned();
        text.lines().map(line).collect()
    }

    fn log(h: &mut LogHost, text: &[u8]) {
        msg::mp_msg(h, MP_GLOBAL_LOG, MSGL_INFO, text, &[]);
    }

    /// A message for a full buffer waits for the thread, which wakes the
    /// writer. None is dropped, and those in the file are the first ones.
    #[test]
    fn full_buffer() {
        explore("full_buffer", 3, || {
            let (mut h, mut owner) = logger();
            let path = start_log_file(&mut h, &mut owner, "full", 1);
            log(&mut h, b"1\n");
            log(&mut h, b"2\n");
            log(&mut h, b"3\n");
            msg::mp_msg_uninit(&mut h, &mut owner);
            let lines = lines(&path);
            assert!(
                lines.len() >= 2
                    && ["1", "2", "3"]
                        .starts_with(&lines.iter().map(String::as_str).collect::<Vec<_>>()),
                "{lines:?}"
            );
        });
    }

    /// The end of the thread meets a writer that may wait for room: neither
    /// hangs, whoever is first.
    #[test]
    fn terminate_and_write() {
        explore("terminate_and_write", 3, || {
            let (mut h, mut owner) = logger();
            let path = start_log_file(&mut h, &mut owner, "terminate", 1);
            log(&mut h, b"1\n");
            let mut h2 = h.clone();
            let writer = thread::spawn(move || log(&mut h2, b"2\n"));
            msg::terminate_log_file_thread(&mut h, &mut owner);
            writer.join().unwrap();
            assert!(!msg::mp_msg_has_log_file(&mut h));
            msg::mp_msg_uninit(&mut h, &mut owner);
            assert!(lines(&path).len() <= 2);
        });
    }

    /// Two writers and the thread of the log file share one place in the
    /// buffer: a broadcast that wakes the wrong one does no harm.
    #[test]
    fn two_writers() {
        explore("two_writers", 2, || {
            let (mut h, mut owner) = logger();
            let path = start_log_file(&mut h, &mut owner, "writers", 1);
            // The level is up to date before the second thread starts; see
            // `stale_level`.
            assert!(msg::mp_msg_test(&mut h, MP_GLOBAL_LOG, MSGL_INFO));
            let mut h2 = h.clone();
            let writer = thread::spawn(move || {
                log(&mut h2, b"a1\n");
                log(&mut h2, b"a2\n");
            });
            log(&mut h, b"b1\n");
            log(&mut h, b"b2\n");
            writer.join().unwrap();
            msg::mp_msg_uninit(&mut h, &mut owner);
            let lines = lines(&path);
            assert!(lines.len() >= 3, "{lines:?}");
            for (first, second) in [("a1", "a2"), ("b1", "b2")] {
                let at = |s: &str| lines.iter().position(|l| l == s);
                assert!(at(first).is_some());
                assert!(at(second).is_none() || at(first) < at(second));
            }
        });
    }

    /// A client that waits for its callback and then reads until the buffer
    /// is empty gets every message, in order.
    #[test]
    fn client_reads() {
        explore("client_reads", 3, || {
            let (mut h, mut owner) = logger();
            let calls = Arc::new(AtomicUsize::new(0));
            let calls2 = Arc::clone(&calls);
            let cb = h.client_callback(move || {
                calls2.fetch_add(1, Ordering::SeqCst);
            });
            let buffer = msg::mp_msg_log_buffer_new(&mut h, 2, MSGL_DEBUG, cb);
            let mut h2 = h.clone();
            let writer = thread::spawn(move || {
                log(&mut h2, b"1\n");
                log(&mut h2, b"2\n");
            });
            let mut got = Vec::new();
            while got.len() < 2 {
                let seen = calls.load(Ordering::SeqCst);
                let before = got.len();
                while let Some(e) = msg::mp_msg_log_buffer_read(&mut h, buffer) {
                    got.push(e.text);
                }
                assert!(got.len() >= seen, "a callback without its message");
                if got.len() == before {
                    thread::yield_now();
                }
            }
            writer.join().unwrap();
            assert_eq!(got, [b"1\n", b"2\n"]);
            assert_eq!(calls.load(Ordering::SeqCst), 2);
            msg::mp_msg_log_buffer_destroy(&mut h, Some(buffer));
            msg::mp_msg_uninit(&mut h, &mut owner);
        });
    }

    /// New options meet a message. Each message goes by the old level or the
    /// new one, and a message after both threads goes by the new one.
    #[test]
    fn new_level() {
        explore("new_level", 3, || {
            let (mut h, mut owner) = logger();
            let buffer = msg::mp_msg_log_buffer_new(&mut h, 9, MSGL_INFO, WakeupCb::Unset);
            let mut h2 = h.clone();
            let debug = |h: &mut LogHost| msg::mp_msg(h, MP_GLOBAL_LOG, MSGL_DEBUG, b"d\n", &[]);
            let writer = thread::spawn(move || debug(&mut h2));
            let all = msg::mp_msg_log_buffer_new(&mut h, 9, MSGL_DEBUG, WakeupCb::Unset);
            writer.join().unwrap();
            assert!(msg::mp_msg_test(&mut h, MP_GLOBAL_LOG, MSGL_DEBUG));
            debug(&mut h);
            assert!(msg::mp_msg_log_buffer_read(&mut h, buffer).is_none());
            assert!(msg::mp_msg_log_buffer_read(&mut h, all).is_some());
            msg::mp_msg_log_buffer_destroy(&mut h, Some(all));
            msg::mp_msg_log_buffer_destroy(&mut h, Some(buffer));
            msg::mp_msg_uninit(&mut h, &mut owner);
        });
    }

    /// `mp_msg_level` reads the counter and then the level with relaxed
    /// loads, as the C does. So a thread can see the counter that another
    /// thread just stored with the level from before it, and lose a message.
    /// The model fails if no schedule shows that, which is what a stronger
    /// load of the counter would do.
    #[test]
    fn stale_level() {
        let lost = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = Arc::clone(&lost);
        explore("stale_level", 3, move || {
            let (mut h, mut owner) = logger();
            let mut h2 = h.clone();
            let reader = thread::spawn(move || msg::mp_msg_test(&mut h2, MP_GLOBAL_LOG, MSGL_INFO));
            assert!(msg::mp_msg_test(&mut h, MP_GLOBAL_LOG, MSGL_INFO));
            if !reader.join().unwrap() {
                count.fetch_add(1, Ordering::SeqCst);
            }
            msg::mp_msg_uninit(&mut h, &mut owner);
        });
        assert!(lost.load(Ordering::SeqCst) > 0);
    }

    /// The log file that `mp_msg_update_msglevels` opens and closes, against
    /// a writer on another thread.
    #[test]
    fn change_log_file() {
        explore("change_log_file", 2, || {
            let (mut h, mut owner) = logger();
            let mut opts = MsgOpts {
                verbose: 0,
                msg_really_quiet: false,
                msg_module: false,
                use_terminal: false,
                msg_time: false,
                msg_color: false,
                msg_levels: Vec::new(),
                log_file: Some(b"/dev/null".to_vec()),
                dump_stats: None,
            };
            let mut h2 = h.clone();
            let writer = thread::spawn(move || log(&mut h2, b"1\n"));
            msg::mp_msg_update_msglevels(&mut h, &mut owner, &opts);
            assert!(msg::mp_msg_has_log_file(&mut h));
            opts.log_file = None;
            msg::mp_msg_update_msglevels(&mut h, &mut owner, &opts);
            assert!(!msg::mp_msg_has_log_file(&mut h));
            writer.join().unwrap();
            msg::mp_msg_uninit(&mut h, &mut owner);
        });
    }
}
